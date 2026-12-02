//! One Node.js worker process.

use crate::{Binding, Reply, Shared};
use anyhow::{Context, Result, anyhow, bail};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// How long one request may take (bundling and data loading included).
const TIMEOUT: Duration = Duration::from_secs(300);

type Pending = Arc<Mutex<HashMap<u64, mpsc::Sender<Reply>>>>;

pub(crate) struct Worker {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    pending: Pending,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
    /// Keys of the bindings this worker already knows.
    bound: Mutex<HashSet<String>>,
    /// Serializes the first bind of a key.
    binding: Mutex<()>,
    ready: Mutex<Option<mpsc::Receiver<Result<(), String>>>>,
}

fn node_bin() -> String {
    std::env::var("DMOTION_NODE").unwrap_or_else(|_| "node".into())
}

/// Windows "verbatim" paths (`\\?\C:\...`, what `canonicalize` returns) as ordinary
/// paths. Node.js before version 24 cannot load a script given in the verbatim form.
fn plain(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path.to_path_buf(),
    }
}

impl Worker {
    pub fn spawn(server: &Path, entry: &Path, watch: bool, shared: Arc<Shared>) -> Result<Worker> {
        let mut cmd = Command::new(node_bin());
        cmd.arg("--enable-source-maps")
            .arg(plain(server))
            .arg("--entry")
            .arg(plain(entry));
        if watch {
            cmd.arg("--watch");
        }
        // Console output of the project goes straight to the terminal.
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = cmd.spawn().with_context(|| {
            format!(
                "cannot start Node.js ({}). Install Node.js 18 or newer, or point \
                 DMOTION_NODE at the executable.",
                node_bin()
            )
        })?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let pending: Pending = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let (ready_tx, ready_rx) = mpsc::channel();

        {
            let (pending, alive) = (pending.clone(), alive.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::with_capacity(1 << 16, stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    if line.trim().is_empty() {
                        continue;
                    }
                    let reply: Reply = match serde_json::from_str(&line) {
                        Ok(r) => r,
                        Err(e) => {
                            // A scene the renderer cannot read: fail the request it
                            // answers instead of leaving it waiting.
                            let id = serde_json::from_str::<Value>(&line)
                                .ok()
                                .and_then(|v| v["id"].as_u64());
                            Reply {
                                id,
                                ok: Some(false),
                                error: Some(format!("invalid scene: {e}")),
                                ..Default::default()
                            }
                        }
                    };
                    match (reply.id, reply.kind.as_deref()) {
                        (Some(id), _) => {
                            if let Some(tx) = pending.lock().remove(&id) {
                                let _ = tx.send(reply);
                            }
                        }
                        (None, Some("ready")) => {
                            let _ = ready_tx.send(Ok(()));
                        }
                        (None, Some("fatal")) => {
                            let _ = ready_tx.send(Err(reply.error.unwrap_or_default()));
                        }
                        (None, Some("reload")) => {
                            *shared.build_error.lock() = None;
                            shared.generation.fetch_add(1, Ordering::SeqCst);
                        }
                        (None, Some("buildError")) => {
                            *shared.build_error.lock() =
                                Some(reply.error.unwrap_or_else(|| "build failed".into()));
                        }
                        _ => {}
                    }
                }
                alive.store(false, Ordering::SeqCst);
                // Wake everyone still waiting for an answer.
                pending.lock().clear();
            });
        }

        Ok(Worker {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            pending,
            next_id: AtomicU64::new(0),
            alive,
            bound: Mutex::default(),
            binding: Mutex::new(()),
            ready: Mutex::new(Some(ready_rx)),
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Block until the worker has bundled and loaded the project.
    pub fn wait_ready(&self) -> Result<()> {
        let Some(rx) = self.ready.lock().take() else {
            return Ok(());
        };
        match rx.recv_timeout(TIMEOUT) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => bail!("{e}"),
            Err(mpsc::RecvTimeoutError::Timeout) => bail!("the project took too long to build"),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("the JavaScript worker exited while starting (see the messages above)")
            }
        }
    }

    fn send(&self, id: u64, body: &str) -> Result<mpsc::Receiver<Reply>> {
        let (tx, rx) = mpsc::channel();
        self.pending.lock().insert(id, tx);
        // Splice the id into the object: `{"id":7,` + rest of the request.
        let mut line = String::with_capacity(body.len() + 24);
        line.push_str("{\"id\":");
        line.push_str(&id.to_string());
        line.push(',');
        line.push_str(&body[1..]);
        line.push('\n');
        let mut stdin = self.stdin.lock();
        let written = stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.flush());
        if written.is_err() {
            self.pending.lock().remove(&id);
            bail!("the JavaScript worker exited");
        }
        Ok(rx)
    }

    fn request_text(&self, body: &str) -> Result<Reply> {
        if !self.is_alive() {
            bail!("the JavaScript worker exited");
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let rx = self.send(id, body)?;
        let reply = match rx.recv_timeout(TIMEOUT) {
            Ok(r) => r,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.pending.lock().remove(&id);
                bail!("the JavaScript worker did not answer within {TIMEOUT:?}")
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("the JavaScript worker exited"),
        };
        if reply.ok == Some(false) {
            return Err(anyhow!(reply.error.unwrap_or_else(|| {
                "unknown error in the JavaScript worker".into()
            })));
        }
        Ok(reply)
    }

    /// Send a request object (without `id`) and wait for its reply.
    pub fn request(&self, body: Value) -> Result<Reply> {
        debug_assert!(body.is_object());
        self.request_text(&body.to_string())
    }

    /// Make sure this worker knows `binding` before frames refer to it.
    pub fn ensure_bound(&self, binding: &Binding) -> Result<()> {
        if self.bound.lock().contains(&binding.key) {
            return Ok(());
        }
        let _one_at_a_time = self.binding.lock();
        if self.bound.lock().contains(&binding.key) {
            return Ok(());
        }
        self.request_text(&binding.request)?;
        self.bound.lock().insert(binding.key.clone());
        Ok(())
    }

    /// After a rebuild the worker starts from scratch.
    pub fn forget_bindings(&self) {
        self.bound.lock().clear();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let mut child = self.child.lock();
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_paths_become_plain() {
        assert_eq!(
            plain(Path::new(r"\\?\D:\a\server.js")),
            Path::new(r"D:\a\server.js")
        );
        assert_eq!(
            plain(Path::new(r"\\?\UNC\host\share\x.js")),
            Path::new(r"\\host\share\x.js")
        );
        assert_eq!(plain(Path::new("/home/a/x.js")), Path::new("/home/a/x.js"));
        assert_eq!(plain(Path::new(r"C:\a\x.js")), Path::new(r"C:\a\x.js"));
    }
}
