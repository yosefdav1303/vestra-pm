use super::{Error, Report, Request, Result, Tool, document, render};
use std::{
    fs::{self, File},
    io::{self, Seek, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::Arc,
};
use tempfile::{NamedTempFile, TempDir};

// Limit thumbnail work independently of document length.
pub const THUMBNAILS: usize = 8;
fn write_preview(path: &Path, number: u32, rotation: i64, name: &str, limit: u32) {
    let Ok(image) = render::preview(path, number, limit) else {
        return;
    };
    let rgba = match rotation {
        90 => image.rotate90(),
        180 => image.rotate180(),
        270 => image.rotate270(),
        _ => image,
    }
    .into_rgba8();
    if let Ok(mut file) = File::create_new(name) {
        let _ = file
            .write_all(&rgba.width().to_le_bytes())
            .and_then(|_| file.write_all(&rgba.height().to_le_bytes()))
            .and_then(|_| file.write_all(rgba.as_raw()));
    }
}

fn execute(request: Request) -> Result<Report> {
    let mut counter = File::create_new("progress").map_err(|_| Error::Write)?;
    let mut progress = |number: u32| {
        let _ = counter
            .rewind()
            .and_then(|_| counter.write_all(&number.to_le_bytes()));
    };
    match request {
        Request::Inspect(tool, paths) => {
            let mut report = Report::default();
            for (index, path) in paths.iter().enumerate() {
                progress(index as u32 + 1);
                report.files.push(document::inspect(tool, path)?);
            }
            let path = paths.first().ok_or(Error::Read)?;
            write_preview(path, 1, 0, "preview", 840);
            if tool.multiple() {
                for (i, path) in paths.iter().take(THUMBNAILS).enumerate() {
                    write_preview(path, 1, 0, &format!("thumb-{i}"), 100);
                }
            } else if matches!(tool, Tool::Organize | Tool::Split) {
                for i in 0..THUMBNAILS.min(report.files[0].pages as usize) {
                    write_preview(path, i as u32 + 1, 0, &format!("thumb-{i}"), 100);
                }
            }
            Ok(report)
        }
        Request::Process(plan) => {
            let path = std::env::current_dir()
                .map_err(|_| Error::Write)?
                .join(format!("result.{}", plan.tool.extension()));
            let report = document::process(&plan, &path, progress)?;
            if plan.tool == Tool::Word {
                write_preview(&plan.files[0].path, report.text_page, 0, "preview", 840);
            } else {
                write_preview(&path, 1, 0, "preview", 840);
            }
            Ok(report)
        }
        Request::Preview(path, number, rotation) => {
            write_preview(&path, number, rotation, "preview", 840);
            Ok(Report::default())
        }
    }
}

pub fn run_worker() {
    let result = serde_json::from_reader(io::stdin().lock())
        .map_err(|_| Error::Read)
        .and_then(execute);
    if serde_json::to_writer(io::stdout().lock(), &result).is_err() {
        std::process::exit(1);
    }
}

pub struct Job {
    pub request: Request,
    child: Child,
    reply: File,
    pub dir: Arc<TempDir>,
}

impl Job {
    pub fn start(request: Request) -> io::Result<Self> {
        let dir = Arc::new(tempfile::Builder::new().prefix("vestra-pdf-").tempdir()?);
        let reply = tempfile::tempfile_in(dir.path())?;
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let child = command
            .arg("--pdf-worker")
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(reply.try_clone()?)
            .stderr(Stdio::null())
            .spawn()?;
        let mut job = Self {
            request,
            dir,
            child,
            reply,
        };
        let mut input = job.child.stdin.take().unwrap();
        let mut buffered = io::BufWriter::new(&mut input);
        serde_json::to_writer(&mut buffered, &job.request)?;
        buffered.flush()?;
        Ok(job)
    }

    pub fn progress(&self) -> Option<u32> {
        let data = fs::read(self.dir.path().join("progress")).ok()?;
        Some(u32::from_le_bytes(data.try_into().ok()?))
    }

    pub fn poll(&mut self) -> Option<Result<Report>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) if status.success() => {
                if self.reply.rewind().is_err() {
                    return Some(Err(Error::Read));
                }
                Some(serde_json::from_reader(&self.reply).unwrap_or(Err(Error::Failed)))
            }
            _ => Some(Err(Error::Failed)),
        }
    }

    pub fn preview(&self, name: &str) -> Option<rune::Pixels> {
        let data = fs::read(self.dir.path().join(name)).ok()?;
        let w = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
        let h = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
        if w == 0 || h == 0 || w > 840 || h > 840 || data.len() != (8 + w * h * 4) as usize {
            return None;
        }
        Some(rune::Pixels::from_rgba(w, h, data[8..].to_vec()))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// A same-directory temporary keeps partial writes invisible at the destination.
// persist_noclobber also handles a competing save after the dialog was accepted.
pub fn save_copy(source: &Path, destination: &Path) -> io::Result<()> {
    let mut original = File::open(source)?;
    let mut tmp = NamedTempFile::new_in(destination.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    io::copy(&mut original, &mut tmp)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}
