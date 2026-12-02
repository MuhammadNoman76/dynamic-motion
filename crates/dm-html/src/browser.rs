//! Finding, launching and talking to a headless browser.

use crate::ws::WebSocket;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Locate Chrome, Chromium or Edge. `DMOTION_CHROME` overrides the search.
pub fn find_browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DMOTION_CHROME").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"];
        let apps = [
            r"Google\Chrome\Application\chrome.exe",
            r"Chromium\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
        ];
        for app in apps {
            for root in roots {
                if let Some(r) = std::env::var_os(root) {
                    candidates.push(PathBuf::from(r).join(app));
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        for app in [
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Chromium.app/Contents/MacOS/Chromium",
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ] {
            candidates.push(Path::new("/Applications").join(app));
            if let Some(home) = std::env::var_os("HOME") {
                candidates.push(PathBuf::from(home).join("Applications").join(app));
            }
        }
    }
    if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
        return Some(found);
    }
    let names: &[&str] = if cfg!(windows) {
        &["chrome.exe", "msedge.exe", "chromium.exe"]
    } else {
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "chrome",
        ]
    };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|c| c.is_file())
}

/// A running headless browser. Killed (with its whole process tree) when dropped, and on
/// Windows and Linux also when this process dies for any reason.
pub(crate) struct Browser {
    child: Child,
    pub port: u16,
    /// Browser-level DevTools connection, used to open tabs.
    control: parking_lot::Mutex<Page>,
    profile: PathBuf,
    /// Keeps the thread that started the browser alive; see `launch`.
    _keeper: std::sync::mpsc::Sender<()>,
    #[cfg(windows)]
    _job: job::Job,
}

impl Browser {
    pub fn launch() -> Result<Browser> {
        let exe = find_browser().ok_or_else(|| {
            anyhow!(
                "HTML layers need Chrome, Chromium or Edge, and none was found. Install one \
                 or point DMOTION_CHROME at the executable."
            )
        })?;
        let profile = std::env::temp_dir().join(format!(
            "dmotion-browser-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&profile)?;
        let mut cmd = Command::new(&exe);
        cmd.arg("--headless=new")
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-component-update",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-default-apps",
                "--disable-background-timer-throttling",
                "--disable-renderer-backgrounding",
                "--disable-backgrounding-occluded-windows",
                "--disable-features=Translate,MediaRouter,OptimizationHints",
                "--hide-scrollbars",
                "--mute-audio",
                "--force-color-profile=srgb",
                "--font-render-hinting=none",
                "--allow-file-access-from-files",
                "--autoplay-policy=no-user-gesture-required",
                "--enable-unsafe-swiftshader",
                // Keep animations on the main thread and finish every compositor stage
                // before a frame is shown, so a screenshot always matches the page state.
                "--disable-threaded-animation",
                "--disable-threaded-scrolling",
                "--disable-checker-imaging",
                "--run-all-compositor-stages-before-draw",
            ]);
        if std::env::var_os("DMOTION_CHROME_NO_SANDBOX").is_some_and(|v| !v.is_empty() && v != "0")
        {
            cmd.arg("--no-sandbox");
        }
        if let Some(extra) = std::env::var_os("DMOTION_CHROME_ARGS") {
            cmd.args(extra.to_string_lossy().split_whitespace());
        }
        cmd.arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if cfg!(target_os = "linux") {
            // Containers often have a tiny /dev/shm; without this the browser can crash
            // on large pages.
            cmd.arg("--disable-dev-shm-usage");
        }
        die_with_parent(&mut cmd);
        // Linux delivers the "parent died" signal when the *thread* that started the
        // process ends, not the whole program. Render threads come and go, so the browser
        // is started from a thread of its own that stays for as long as the browser does.
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (keeper, release) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("dmotion-browser".into())
            .spawn(move || {
                let _ = started_tx.send(cmd.spawn());
                // Returns when the `Browser` (and with it the sender) is dropped.
                let _ = release.recv();
            })
            .context("cannot start a thread for the browser")?;
        let mut child = started_rx
            .recv()
            .context("the browser thread ended unexpectedly")?
            .with_context(|| format!("cannot start {}", exe.display()))?;
        #[cfg(windows)]
        let _job = job::Job::adopt(&child);

        // The browser writes the port it picked into its profile directory.
        let port_file = profile.join("DevToolsActivePort");
        let deadline = Instant::now() + Duration::from_secs(30);
        let (port, endpoint) = loop {
            // Two lines: the port, then the path of the browser's own DevTools endpoint.
            let found = std::fs::read_to_string(&port_file).ok().and_then(|s| {
                let mut lines = s.lines();
                let port = lines.next()?.trim().parse::<u16>().ok()?;
                let path = lines.next()?.trim().to_string();
                path.starts_with('/').then_some((port, path))
            });
            if let Some(found) = found {
                break found;
            }
            if let Some(status) = child.try_wait()? {
                let _ = std::fs::remove_dir_all(&profile);
                bail!(
                    "{} exited during startup ({status}). On Linux inside containers set \
                     DMOTION_CHROME_NO_SANDBOX=1.",
                    exe.display()
                );
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&profile);
                bail!("{} did not open a DevTools port in time", exe.display());
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let control = match WebSocket::connect(port, &endpoint) {
            Ok(ws) => Page { ws, next_id: 0 },
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&profile);
                return Err(e);
            }
        };
        Ok(Browser {
            child,
            port,
            control: parking_lot::Mutex::new(control),
            profile,
            _keeper: keeper,
            #[cfg(windows)]
            _job,
        })
    }

    /// Open a tab in a window of its own. Tabs sharing a window take turns being visible,
    /// and a hidden tab never paints, so captures from it would wait forever.
    pub fn new_page(&self) -> Result<Page> {
        let created = self.control.lock().call(
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true, "background": false }),
        )?;
        let id = created["targetId"]
            .as_str()
            .context("DevTools did not return a page id")?
            .to_string();
        let ws = WebSocket::connect(self.port, &format!("/devtools/page/{id}"))?;
        let mut page = Page { ws, next_id: 0 };
        // Behave like the focused, visible tab regardless of what else is open.
        page.call(
            "Emulation.setFocusEmulationEnabled",
            json!({ "enabled": true }),
        )?;
        Ok(page)
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The profile can stay locked for a moment while helper processes exit.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// One browser tab with its own DevTools connection, used by one thread at a time.
pub(crate) struct Page {
    ws: WebSocket,
    next_id: u64,
}

impl Page {
    /// Send a DevTools command and wait for its result. Events are skipped.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.ws
            .send(&json!({ "id": id, "method": method, "params": params }).to_string())?;
        loop {
            let raw = self.ws.recv()?;
            // Skip events without parsing them; replies start with their id.
            let mut msg: Value =
                serde_json::from_slice(&raw).context("malformed DevTools message")?;
            if msg["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(err) = msg.get("error") {
                bail!(
                    "{method} failed: {}",
                    err["message"].as_str().unwrap_or("unknown DevTools error")
                );
            }
            return Ok(msg["result"].take());
        }
    }

    /// Evaluate an expression, awaiting promises, and return its JSON value.
    pub fn eval(&mut self, expression: &str) -> Result<Value> {
        let mut r = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "awaitPromise": true, "returnByValue": true }),
        )?;
        if let Some(ex) = r.get("exceptionDetails") {
            let text = ex["exception"]["description"]
                .as_str()
                .or_else(|| ex["text"].as_str())
                .unwrap_or("script error");
            bail!("{}", text.lines().next().unwrap_or(text));
        }
        Ok(r["result"]["value"].take())
    }
}

/// Make sure the browser does not outlive this process on Linux.
#[cfg(target_os = "linux")]
fn die_with_parent(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
    }
    const PR_SET_PDEATHSIG: i32 = 1;
    const SIGKILL: usize = 9;
    // SAFETY: `prctl` is async-signal-safe and only touches the child's own state.
    unsafe {
        cmd.pre_exec(|| {
            prctl(PR_SET_PDEATHSIG, SIGKILL, 0, 0, 0);
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn die_with_parent(_cmd: &mut Command) {}

/// A Windows job object that kills the browser's process tree when this process exits,
/// however it exits.
#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_info: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *const c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    const EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;

    pub(crate) struct Job(*mut c_void);

    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        /// Put `child` into a kill-on-close job. Failure is not fatal: the browser is
        /// still killed on drop.
        pub(crate) fn adopt(child: &Child) -> Job {
            // SAFETY: plain Win32 calls with valid arguments; the handle is owned by `Job`.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if !job.is_null() {
                    let mut info = ExtendedLimits::default();
                    info.basic.limit_flags = KILL_ON_JOB_CLOSE;
                    SetInformationJobObject(
                        job,
                        EXTENDED_LIMIT_INFORMATION,
                        (&raw const info).cast(),
                        size_of::<ExtendedLimits>() as u32,
                    );
                    AssignProcessToJobObject(job, child.as_raw_handle().cast());
                }
                Job(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the handle came from `CreateJobObjectW` and is closed once.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}
