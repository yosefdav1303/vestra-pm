//! Opens documents in a helper process. A broken PDF can bring down the program that reads it,
//! and that must not be Vestra.

use crate::i18n::t;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Larger files take too long to read for one answer.
pub(super) const LARGEST: u64 = 12 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);

/// Answers one path a line with its text as JSON, until the input ends.
pub fn run_worker() {
    for path in std::io::stdin().lock().lines() {
        let Ok(path) = path else { return };
        let read = here(Path::new(&path));
        let line = serde_json::to_string(&read).unwrap_or_else(|_| "{\"Err\":\"\"}".to_owned());
        if writeln!(std::io::stdout(), "{line}").is_err() {
            return;
        }
    }
}

fn here(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err(t("Documents larger than 12 MB are not supported.").to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let text = crate::pages::document_text(&name, bytes)?;
    if text.contains('\0') { Err(t("This file is not a document with text.").to_owned()) } else { Ok(text) }
}

struct Helper {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl Helper {
    fn start() -> Option<Self> {
        let mut command = Command::new(std::env::current_exe().ok()?);
        crate::acp::quiet(&mut command);
        command.arg("--read-worker").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().ok()?;
        crate::acp::adopt(&child);
        let (input, output) = (child.stdin.take()?, child.stdout.take()?);
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        Some(Self { child, input, lines })
    }
}

/// Reads documents one after the other. A file that stops the helper only loses its own text.
#[derive(Default)]
pub(super) struct Reader(Option<Helper>);

impl Reader {
    pub fn text(&mut self, path: &Path) -> Result<String, String> {
        // The tests run in a program that does not know the helper's argument.
        if cfg!(test) {
            return here(path);
        }
        let broken = || t("This file could not be read.").to_owned();
        if self.0.is_none() {
            self.0 = Helper::start();
        }
        let helper = self.0.as_mut().ok_or_else(broken)?;
        let line = writeln!(helper.input, "{}", path.display())
            .ok()
            .and_then(|()| helper.lines.recv_timeout(PATIENCE).ok());
        match line.and_then(|line| serde_json::from_str::<Result<String, String>>(&line).ok()) {
            Some(read) => read,
            None => {
                self.0 = None;
                Err(broken())
            }
        }
    }
}

/// The text of one document.
pub fn open(path: &Path) -> Result<String, String> {
    Reader::default().text(path)
}
