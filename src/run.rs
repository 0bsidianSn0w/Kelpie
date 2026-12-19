//! Running things, and catching what they print as they print it.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often new output goes to the screen. Every refresh of e-ink shows, so lines are gathered.
pub const EVERY: Duration = Duration::from_millis(400);
/// How long output may keep coming after the command itself has ended. Something it started in
/// the background can hold on to its output for ever.
const AFTER: Duration = Duration::from_secs(1);
/// The jailbreak's way to become root, for when Kelpie isn't.
const SU: &str = "/var/local/mkk/su";

/// A command for the shell, and where to run it.
#[derive(Clone, Debug, PartialEq)]
pub struct What {
    pub command: String,
    pub cwd: PathBuf,
}

/// Puts a string in single quotes for the shell.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

impl What {
    /// A scriptlet, run as the library runs it.
    pub fn scriptlet(path: &Path, hooks: bool) -> What {
        let p = quote(&path.to_string_lossy());
        let command = if hooks {
            format!("sh -l -c {}", quote(&format!(". {p}; on_run")))
        } else {
            format!("sh -l {p}")
        };
        What { command, cwd: path.parent().unwrap_or(Path::new("/")).to_path_buf() }
    }

    fn command(&self) -> Command {
        // SAFETY: geteuid can't fail.
        let root = unsafe { libc::geteuid() } == 0;
        let mut c = if !root && Path::new(SU).exists() {
            let mut c = Command::new(SU);
            c.args(["-s", "/bin/sh", "-c", &self.command]);
            c
        } else {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", &self.command]);
            c
        };
        let cwd = if self.cwd.is_dir() { self.cwd.as_path() } else { Path::new("/") };
        // Its own group, so that stopping it stops whatever it started too.
        c.current_dir(cwd).stdin(Stdio::null()).process_group(0);
        c
    }
}

/// News of a running command.
#[derive(Debug, PartialEq)]
pub enum Out {
    /// Lines that are finished, and the one being written, which a carriage return can rewrite.
    Lines(Vec<String>, String),
    /// It ended, with this code, or by a signal if there's none.
    Ended(Option<i32>),
}

/// One that is running.
pub struct Job {
    group: i32,
}

impl Job {
    /// Stops it and everything it started: politely, then not.
    pub fn stop(&self) {
        let group = self.group;
        // SAFETY: signalling a process group we made.
        unsafe { libc::kill(-group, libc::SIGTERM) };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            // SAFETY: as above; if it has gone this does nothing.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        });
    }
}

#[derive(Default)]
struct Buffer {
    done: Vec<String>,
    line: String,
    changed: bool,
    /// Back at the start of the line: what comes next writes over it, but until then it stays.
    back: bool,
    /// Output has stopped coming.
    closed: bool,
}

impl Buffer {
    fn add(&mut self, text: &str) {
        for c in text.chars() {
            // Colours and other terminal codes would only show as rubbish.
            let c = if c == '\x1b' { '\u{fffd}' } else { c };
            match c {
                '\n' => {
                    self.done.push(std::mem::take(&mut self.line));
                    self.back = false;
                }
                // Progress bars go back to the start of the line and write over it.
                '\r' => self.back = true,
                c if c.is_control() && c != '\t' => {}
                c => {
                    if std::mem::take(&mut self.back) {
                        self.line.clear();
                    }
                    self.line.push(c);
                }
            }
        }
        self.changed = true;
    }
}

/// Starts a command. `tell` hears its output in batches, and then that it ended.
pub fn start(what: &What, tell: impl Fn(Out) + Send + 'static) -> Result<Job, String> {
    let (mut reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let mut c = what.command();
    c.stdout(writer.try_clone().map_err(|e| e.to_string())?).stderr(writer);
    let mut child: Child = c.spawn().map_err(|e| format!("It couldn't be started: {e}"))?;
    // The pipe's writing end now belongs to the child alone, so reading ends when it does.
    drop(c);
    let group = child.id() as i32;
    let buf = Arc::new(Mutex::new(Buffer::default()));
    let b = buf.clone();
    std::thread::spawn(move || {
        let mut bytes = [0u8; 4096];
        let mut carry = vec![];
        loop {
            match reader.read(&mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    carry.extend_from_slice(&bytes[..n]);
                    // Keep any half of a character for next time.
                    let cut = match std::str::from_utf8(&carry) {
                        Ok(_) => carry.len(),
                        Err(e) if e.error_len().is_none() => e.valid_up_to(),
                        Err(_) => carry.len(),
                    };
                    let text = String::from_utf8_lossy(&carry[..cut]).into_owned();
                    carry.drain(..cut);
                    b.lock().unwrap().add(&text);
                }
            }
        }
        b.lock().unwrap().closed = true;
    });
    std::thread::spawn(move || {
        let mut ended: Option<(Instant, Option<i32>)> = None;
        loop {
            std::thread::sleep(EVERY.min(Duration::from_millis(100)));
            if ended.is_none()
                && let Ok(Some(status)) = child.try_wait()
            {
                ended = Some((Instant::now(), status.code()));
            }
            let (send, closed) = {
                let mut b = buf.lock().unwrap();
                let send = b.changed.then(|| {
                    b.changed = false;
                    (std::mem::take(&mut b.done), b.line.clone())
                });
                (send, b.closed)
            };
            if let Some((done, line)) = send {
                tell(Out::Lines(done, line));
                // Gather the next lot for a while.
                std::thread::sleep(EVERY);
            }
            if let Some((at, code)) = ended
                && (closed || at.elapsed() > AFTER)
            {
                let rest = {
                    let mut b = buf.lock().unwrap();
                    b.changed.then(|| (std::mem::take(&mut b.done), b.line.clone()))
                };
                if let Some((done, line)) = rest {
                    tell(Out::Lines(done, line));
                }
                tell(Out::Ended(code));
                return;
            }
        }
    });
    Ok(Job { group })
}

/// Runs a command that takes over the screen, and waits for it to finish.
pub fn hand_over(what: &What) -> Result<(), String> {
    let mut c = what.command();
    c.stdout(Stdio::null()).stderr(Stdio::null());
    c.status().map(|_| ()).map_err(|e| format!("It couldn't be started: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn gather(what: &What) -> (Vec<String>, String, Option<i32>, usize) {
        let (tx, rx) = channel();
        start(what, move |o| tx.send(o).unwrap()).unwrap();
        let (mut lines, mut last, mut batches) = (vec![], String::new(), 0);
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                Out::Lines(done, line) => {
                    lines.extend(done);
                    last = line;
                    batches += 1;
                }
                Out::Ended(code) => return (lines, last, code, batches),
            }
        }
    }

    #[test]
    fn catches_output_as_it_comes() {
        let w = What {
            command: "echo one; echo two >&2; printf '10%%\\r50%%\\r'; printf 'end'; exit 3".into(),
            cwd: "/".into(),
        };
        let (lines, last, code, _) = gather(&w);
        assert_eq!(lines, ["one", "two"]);
        assert_eq!(last, "end");
        assert_eq!(code, Some(3));
    }

    #[test]
    fn progress_stays_until_written_over() {
        let mut b = Buffer::default();
        b.add("progress 10%\rprogress 20%\r");
        assert_eq!(b.line, "progress 20%");
        b.add("\ndone\r\n");
        assert_eq!(b.done, ["progress 20%", "done"]);
        assert_eq!(b.line, "");
    }

    #[test]
    fn sends_in_batches() {
        let w = What {
            command: "for i in 1 2 3 4 5 6 7 8 9 10; do echo $i; sleep 0.1; done".into(),
            cwd: "/".into(),
        };
        let (lines, _, code, batches) = gather(&w);
        assert_eq!(lines.len(), 10);
        assert_eq!(code, Some(0));
        assert!((2..=6).contains(&batches), "{batches} batches");
    }

    #[test]
    fn ends_though_something_it_started_keeps_the_output() {
        let w = What { command: "sleep 30 & echo started".into(), cwd: "/".into() };
        let t = Instant::now();
        let (lines, _, code, _) = gather(&w);
        assert_eq!((lines, code), (vec!["started".to_string()], Some(0)));
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn stops() {
        let (tx, rx) = channel();
        let job = start(&What { command: "echo hi; sleep 30".into(), cwd: "/".into() }, move |o| {
            tx.send(o).unwrap()
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        job.stop();
        let ended = rx.iter().find_map(|o| match o {
            Out::Ended(c) => Some(c),
            _ => None,
        });
        assert_eq!(ended, Some(None));
    }

    #[test]
    fn scriptlets_as_the_library_runs_them() {
        let t = tempfile::tempdir().unwrap();
        let s = t.path().join("it's.sh");
        std::fs::write(&s, "# UseHooks\non_run() { echo hooked; }\necho body\n").unwrap();
        let (lines, ..) = gather(&What::scriptlet(&s, true));
        assert_eq!(lines, ["body", "hooked"]);
        let (lines, ..) = gather(&What::scriptlet(&s, false));
        assert_eq!(lines, ["body"]);
    }
}
