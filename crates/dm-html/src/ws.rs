//! A minimal WebSocket client, just enough to talk to the DevTools endpoint of a local
//! browser (no TLS, text messages only).

use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// How long a single read may block before the browser is considered stuck.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) struct WebSocket {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    mask: u32,
}

impl WebSocket {
    /// Connect to `ws://127.0.0.1:{port}{path}`.
    pub fn connect(port: u16, path: &str) -> Result<WebSocket> {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .with_context(|| format!("cannot connect to the browser on port {port}"))?;
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        let mut writer = stream.try_clone()?;
        // No Origin header: the browser only accepts DevTools connections without one.
        write!(
            writer,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: ZG1vdGlvbi1odG1sLWtleQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        )?;
        let mut reader = BufReader::with_capacity(1 << 16, stream);
        let mut status = String::new();
        reader.read_line(&mut status)?;
        if !status.contains(" 101 ") {
            bail!("browser refused the DevTools connection: {}", status.trim());
        }
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
        }
        Ok(WebSocket {
            reader,
            writer,
            mask: 0x9e37_79b9,
        })
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<()> {
        // Client frames must be masked; the key only needs to vary.
        self.mask = self
            .mask
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let key = self.mask.to_be_bytes();
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | opcode);
        match payload.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n <= 0xffff => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                frame.push(0x80 | 127);
                frame.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        frame.extend_from_slice(&key);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
        self.writer.write_all(&frame)?;
        Ok(())
    }

    pub fn send(&mut self, text: &str) -> Result<()> {
        self.write_frame(0x1, text.as_bytes())
            .context("lost the connection to the browser")
    }

    /// Read the next complete text message.
    pub fn recv(&mut self) -> Result<Vec<u8>> {
        let mut message = Vec::new();
        loop {
            let mut head = [0u8; 2];
            self.reader
                .read_exact(&mut head)
                .context("the browser stopped responding")?;
            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0f;
            let masked = head[1] & 0x80 != 0;
            let len = match head[1] & 0x7f {
                126 => {
                    let mut b = [0u8; 2];
                    self.reader.read_exact(&mut b)?;
                    u16::from_be_bytes(b) as usize
                }
                127 => {
                    let mut b = [0u8; 8];
                    self.reader.read_exact(&mut b)?;
                    u64::from_be_bytes(b) as usize
                }
                n => n as usize,
            };
            if len > 1 << 30 {
                bail!("oversized DevTools message ({len} bytes)");
            }
            let mut key = [0u8; 4];
            if masked {
                self.reader.read_exact(&mut key)?;
            }
            let start = message.len();
            message.resize(start + len, 0);
            self.reader
                .read_exact(&mut message[start..])
                .context("the browser stopped responding")?;
            if masked {
                for (i, b) in message[start..].iter_mut().enumerate() {
                    *b ^= key[i % 4];
                }
            }
            match opcode {
                // Continuation, text, binary.
                0x0..=0x2 => {
                    if fin {
                        return Ok(message);
                    }
                }
                0x8 => bail!("the browser closed the DevTools connection"),
                0x9 => {
                    let ping = message.split_off(start);
                    self.write_frame(0xA, &ping)?;
                }
                _ => message.truncate(start),
            }
        }
    }
}

/// Decode standard base64 (padding optional, whitespace ignored).
pub(crate) fn base64_decode(input: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in input {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            other => bail!("invalid base64 byte {other:#x}"),
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode(b"").unwrap(), b"");
        assert_eq!(base64_decode(b"Zg==").unwrap(), b"f");
        assert_eq!(base64_decode(b"Zm8=").unwrap(), b"fo");
        assert_eq!(base64_decode(b"Zm9v").unwrap(), b"foo");
        assert_eq!(base64_decode(b"Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(base64_decode(b"Zm9v\nYmE").unwrap(), b"fooba");
        assert_eq!(base64_decode(b"/+8=").unwrap(), [0xff, 0xef]);
        assert!(base64_decode(b"Zm9v!").is_err());
    }
}
