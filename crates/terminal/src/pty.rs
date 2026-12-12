//! Terminal PTY - real PTY connection using portable_pty.

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Strip basic ANSI escape codes from PTY output.
fn strip_ansi(text: &str) -> String {
    let mut result = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.next() {
                // CSI: ESC [ <params> <final letter>
                Some('[') => {
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() || c == '~' {
                            break;
                        }
                    }
                }
                // OSC (e.g. window title): ESC ] ... terminated by BEL or ESC \
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else {
            result.push(ch);
        }
    }
    result
}

/// PTY manager for terminal processes
pub struct Pty {
    /// Unique identifier for this PTY session
    id: u64,
    /// Current working directory
    cwd: Option<String>,
    /// Master side writer (interior-mutable for &self write)
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
    /// Child process handle (behind a mutex so `is_running(&self)` can poll it)
    process: Mutex<Option<Box<dyn portable_pty::Child + Send>>>,
    /// Master side; must outlive the child, or ConPTY closes and no output arrives
    master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    /// Running state (set false by background thread on EOF/error, or by kill())
    is_running: Arc<Mutex<bool>>,
    /// Buffered output from the PTY (ANSI-stripped)
    output_buffer: Arc<Mutex<Vec<u8>>>,
}

impl Pty {
    /// Create a new PTY instance
    pub fn new() -> Self {
        Self {
            id: 0,
            cwd: None,
            writer: None,
            process: Mutex::new(None),
            master: None,
            is_running: Arc::new(Mutex::new(false)),
            output_buffer: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Launch a shell command in the PTY
    pub fn spawn(&mut self, command: &str, cwd: Option<&str>) -> Result<(), String> {
        let pty_system = native_pty_system();

        let pair = pty_system
            .openpty(PtySize::default())
            .map_err(|e| format!("Failed to open PTY: {}", e))?;

        // Determine shell based on OS
        let shell = if cfg!(windows) {
            "powershell.exe".to_string()
        } else {
            std::env::var("SHELL").unwrap_or_else(|_| "sh".to_string())
        };

        let mut cmd = portable_pty::CommandBuilder::new(shell.as_str());
        if cfg!(windows) {
            cmd.arg("-NoProfile");
            cmd.arg("-Command");
            cmd.arg(command);
        } else {
            cmd.arg("-c");
            cmd.arg(command);
        }

        if let Some(dir) = cwd {
            cmd.cwd(dir);
            self.cwd = Some(dir.to_string());
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn command: {}", e))?;
        // The child owns its end now; keeping ours open would stall EOF on exit.
        drop(pair.slave);

        // Get reader (cloneable) and writer (one-shot) from master
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to clone reader: {}", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to take writer: {}", e))?;

        let writer = Arc::new(Mutex::new(writer));
        self.writer = Some(Arc::clone(&writer));
        *self.process.lock().unwrap() = Some(child);
        self.master = Some(pair.master);
        self.id = self.id.wrapping_add(1);
        *self.is_running.lock().unwrap() = true;

        // Background thread: read from master, strip ANSI, buffer output
        let output_buffer = Arc::clone(&self.output_buffer);
        let is_running = Arc::clone(&self.is_running);

        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 4096];
            // Bytes of a multi-byte UTF-8 char split across reads, carried to the next read.
            let mut pending: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        *is_running.lock().unwrap() = false;
                        break;
                    }
                    Ok(n) => {
                        // ConPTY asks for the cursor position (DSR) and blocks until answered.
                        if buf[..n].windows(4).any(|w| w == b"\x1b[6n") {
                            let _ = writer.lock().unwrap().write_all(b"\x1b[1;1R");
                        }
                        pending.extend_from_slice(&buf[..n]);
                        let complete = utf8_complete_prefix(&pending);
                        let raw = String::from_utf8_lossy(&pending[..complete]).into_owned();
                        pending.drain(..complete);
                        let clean = strip_ansi(&raw);
                        let mut buffer = output_buffer.lock().unwrap();
                        buffer.extend_from_slice(clean.as_bytes());
                    }
                    Err(_) => {
                        *is_running.lock().unwrap() = false;
                        break;
                    }
                }
            }
            // Give the main thread a moment to drain remaining buffer
            thread::sleep(Duration::from_millis(50));
            *is_running.lock().unwrap() = false;
        });

        Ok(())
    }

    /// Read output from the PTY (non-blocking, returns available bytes)
    pub fn read(&self, buf: &mut [u8]) -> Result<usize, String> {
        let mut buffer = self.output_buffer.lock().unwrap();
        let len = buffer.len().min(buf.len());
        buf[..len].copy_from_slice(&buffer[..len]);
        buffer.drain(..len);
        Ok(len)
    }

    /// Write input to the PTY
    pub fn write(&self, data: &[u8]) -> Result<usize, String> {
        let writer = self
            .writer
            .as_ref()
            .ok_or("Writer not available - call spawn first")?;
        let mut w = writer.lock().unwrap();
        w.write(data).map_err(|e| format!("Failed to write to PTY: {}", e))
    }

    /// Check if the PTY process is still running
    pub fn is_running(&self) -> bool {
        // ConPTY keeps the reader open after the child exits, so ask the child itself.
        let mut process = self.process.lock().unwrap();
        let exited = match process.as_mut() {
            Some(child) => !matches!(child.try_wait(), Ok(None)),
            None => true,
        };
        if exited {
            *self.is_running.lock().unwrap() = false;
        }
        !exited && *self.is_running.lock().unwrap()
    }

    /// Get the current working directory
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Get the PTY session ID
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Kill the PTY process
    pub fn kill(&mut self) -> Result<(), String> {
        if let Some(mut process) = self.process.lock().unwrap().take() {
            process
                .kill()
                .map_err(|e| format!("Failed to kill process: {}", e))?;
        }
        *self.is_running.lock().unwrap() = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_csi_and_osc() {
        let raw = "\x1b]0;C:\\pwsh.exe\x07\x1b[?25lhello\x1b[2;1H\x1b]0;t\x1b\\ world\x1b[0m";
        assert_eq!(strip_ansi(raw), "hello world");
    }
    use std::thread;
    use std::time::Duration;

    #[test]
    fn test_pty_lifecycle() {
        let mut pty = Pty::new();
        assert_eq!(pty.id(), 0);
        assert!(!pty.is_running());

        // Spawn a simple command
        let result = pty.spawn("echo hello", None);
        assert!(result.is_ok(), "spawn should succeed: {:?}", result);
        assert!(pty.is_running(), "pty should be running after spawn");
        assert_eq!(pty.id(), 1);

        // Write input to the PTY
        let write_result = pty.write(b"\n");
        assert!(write_result.is_ok(), "write should succeed: {:?}", write_result);

        // Try reading output (may be empty on some platforms)
        let mut buf = [0u8; 1024];
        let _n = pty.read(&mut buf).unwrap_or(0);

        // Kill the process
        pty.kill().unwrap();
        assert!(!pty.is_running(), "pty should not be running after kill");
    }

    #[test]
    fn test_pty_read_before_spawn() {
        let pty = Pty::new();
        let mut buf = [0u8; 16];
        let n = pty.read(&mut buf).unwrap();
        assert_eq!(n, 0, "read before spawn should return 0 bytes");
    }

    #[test]
    fn test_pty_write_before_spawn() {
        let pty = Pty::new();
        let result = pty.write(b"hello\n");
        assert!(result.is_err(), "write before spawn should fail");
    }

    #[test]
    fn test_pty_cwd() {
        let mut pty = Pty::new();
        assert!(pty.cwd().is_none());
        let _ = pty.spawn("echo hello", Some("/tmp"));
        // On Windows cwd may differ; just check it was stored
        #[cfg(unix)]
        assert_eq!(pty.cwd(), Some("/tmp"));
    }
}

/// Length of the prefix of `bytes` that does not end in an incomplete UTF-8 sequence.
/// Invalid bytes are included (they become U+FFFD); only a truncated tail is held back.
fn utf8_complete_prefix(bytes: &[u8]) -> usize {
    match std::str::from_utf8(bytes) {
        Ok(_) => bytes.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => bytes.len(),
    }
}

#[cfg(test)]
mod utf8_tests {
    #[test]
    fn holds_back_split_multibyte_char() {
        let bytes = "việt".as_bytes();
        // "ệ" is 3 bytes starting at index 2; cut inside it.
        assert_eq!(super::utf8_complete_prefix(&bytes[..3]), 2);
        assert_eq!(super::utf8_complete_prefix(bytes), bytes.len());
        assert_eq!(super::utf8_complete_prefix(&[0xff, b'a']), 2);
    }
}
