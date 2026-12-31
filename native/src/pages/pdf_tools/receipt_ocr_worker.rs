//! Private, bounded, local-only worker. The only executable is the build-pinned app bundle.
use super::receipt_ocr_parse::Preview;
#[cfg(windows)]
use super::receipt_ocr_parse::{MAX_OUTPUT, parse};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Failure {
    Unavailable,
    Image,
    Stopped,
    Invalid,
}
pub(super) struct ResultData {
    pub source_sha: String,
    pub preview: Preview,
}
pub(super) struct Job {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<ResultData, Failure>>>,
}
impl Job {
    pub fn start(path: PathBuf) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        Self {
            stop,
            thread: Some(std::thread::spawn(move || run(path, flag))),
        }
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }
    pub fn poll(&mut self) -> Option<Result<ResultData, Failure>> {
        if !self.thread.as_ref()?.is_finished() {
            return None;
        }
        Some(self.thread.take()?.join().unwrap_or(Err(Failure::Invalid)))
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
#[cfg(not(windows))]
fn run(_path: PathBuf, _stop: Arc<AtomicBool>) -> Result<ResultData, Failure> {
    Err(Failure::Unavailable)
}

#[cfg(windows)]
fn run(path: PathBuf, stop: Arc<AtomicBool>) -> Result<ResultData, Failure> {
    win::run(path, stop)
}

#[cfg(windows)]
mod win {
    use super::*;
    use serde::Deserialize;
    use sha2::{Digest, Sha256};
    use std::{
        collections::HashSet,
        fs::{self, File, OpenOptions},
        io::{Cursor, Read, Write},
        os::windows::{
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
            process::CommandExt,
        },
        path::{Component, Path, Prefix},
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
    };

    const NAMES: &[&str] = &[
        "tesseract.exe",
        "tessdata/ind.traineddata",
        "tessdata/eng.traineddata",
        "licenses/zlib.txt",
        "licenses/libpng.txt",
        "licenses/libpng-MIT.txt",
        "licenses/libpng-MIT-0.txt",
        "licenses/leptonica.txt",
        "licenses/tesseract.txt",
        "licenses/tessdata-fast.txt",
        "source.json",
    ];
    const MAX_IMAGE: usize = 512 * 1024;
    const MAX_DIM: u32 = 1024;
    const MAX_BUNDLE: u64 = 30 * 1024 * 1024;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Manifest {
        schema: u32,
        files: Vec<Entry>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry {
        path: String,
        bytes: u64,
        sha256: String,
    }
    fn hash(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    fn local(path: &Path) -> bool {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let drive = match prefix.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => d,
            _ => return false,
        };
        // Reject mapped network drives too; only a fixed or removable local drive.
        let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
        matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3)
    }
    fn exact_dir(path: &Path, expected: &[&str]) -> bool {
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        let mut seen = HashSet::new();
        for entry in entries {
            let Ok(entry) = entry else {
                return false;
            };
            let Ok(name) = entry.file_name().into_string() else {
                return false;
            };
            if !expected.contains(&name.as_str()) || !plain(&entry.path()) || !seen.insert(name) {
                return false;
            }
        }
        seen.len() == expected.len()
    }
    fn plain(path: &Path) -> bool {
        // Do not follow links, junctions or cloud placeholders into unrelated storage.
        fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & 0x400 == 0)
    }
    fn open(path: &Path) -> std::io::Result<File> {
        if !plain(path) {
            return Err(std::io::Error::other("not a regular local file"));
        }
        let file = OpenOptions::new().read(true).share_mode(1).open(path)?;
        if !file.metadata()?.is_file() || file.metadata()?.file_attributes() & 0x400 != 0 {
            return Err(std::io::Error::other("not regular"));
        }
        Ok(file)
    }
    fn read_bound(file: &File, max: usize) -> std::io::Result<Vec<u8>> {
        if file.metadata()?.len() > max as u64 {
            return Err(std::io::Error::other("oversized"));
        }
        let mut bytes = Vec::new();
        file.take(max as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > max {
            return Err(std::io::Error::other("oversized"));
        }
        Ok(bytes)
    }
    struct Bundle {
        root: PathBuf,
        _locks: Vec<File>,
    }
    impl Bundle {
        fn verified() -> Option<Self> {
            let expected = option_env!("VESTRA_OCR_MANIFEST_SHA256")?;
            let root = std::env::current_exe().ok()?.parent()?.join("receipt-ocr");
            if !local(&root)
                || !plain(&root)
                || !plain(&root.join("tessdata"))
                || !plain(&root.join("licenses"))
                || !exact_dir(
                    &root,
                    &[
                        "manifest.json",
                        "source.json",
                        "tesseract.exe",
                        "tessdata",
                        "licenses",
                    ],
                )
                || !exact_dir(
                    &root.join("tessdata"),
                    &["ind.traineddata", "eng.traineddata"],
                )
                || !exact_dir(
                    &root.join("licenses"),
                    &[
                        "zlib.txt",
                        "libpng.txt",
                        "libpng-MIT.txt",
                        "libpng-MIT-0.txt",
                        "leptonica.txt",
                        "tesseract.txt",
                        "tessdata-fast.txt",
                    ],
                )
            {
                return None;
            }
            let file = open(&root.join("manifest.json")).ok()?;
            let bytes = read_bound(&file, 64 * 1024).ok()?;
            if hash(&bytes) != expected {
                return None;
            }
            let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
            if manifest.schema != 1 || manifest.files.len() != NAMES.len() {
                return None;
            }
            let mut files = vec![file];
            let mut seen = HashSet::new();
            let mut size = 0u64;
            for entry in manifest.files {
                if !NAMES.contains(&entry.path.as_str())
                    || !seen.insert(entry.path.clone())
                    || entry.bytes == 0
                {
                    return None;
                }
                size = size.checked_add(entry.bytes)?;
                if size > MAX_BUNDLE {
                    return None;
                }
                let file = open(&root.join(&entry.path)).ok()?;
                let data = read_bound(&file, entry.bytes as usize).ok()?;
                if data.len() as u64 != entry.bytes || hash(&data) != entry.sha256 {
                    return None;
                }
                files.push(file);
            }
            Some(Self {
                root,
                _locks: files,
            })
        }
    }
    struct Guard(HANDLE);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    impl Guard {
        fn assign(child: &Child) -> Option<Self> {
            unsafe {
                let guard = Self(CreateJobObjectW(None, None).ok()?);
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                    | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                limits.BasicLimitInformation.ActiveProcessLimit = 1;
                limits.ProcessMemoryLimit = 256 * 1024 * 1024;
                SetInformationJobObject(
                    guard.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
                .ok()?;
                AssignProcessToJobObject(guard.0, HANDLE(child.as_raw_handle().cast())).ok()?;
                Some(guard)
            }
        }
    }
    fn collect(mut pipe: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        (&mut pipe).take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            return Err(std::io::Error::other("oversized worker output"));
        }
        Ok(bytes)
    }
    fn execute(bundle: &Bundle, png: Vec<u8>, stop: &AtomicBool) -> Result<Vec<u8>, Failure> {
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        let mut cmd = Command::new(bundle.root.join("tesseract.exe"));
        cmd.current_dir(&bundle.root)
            .args(["stdin", "stdout", "--tessdata-dir"])
            .arg(bundle.root.join("tessdata"))
            .args([
                "-l",
                "ind+eng",
                "--oem",
                "1",
                "--psm",
                "6",
                "-c",
                "tessedit_create_tsv=1",
            ])
            .env_clear()
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for k in ["SystemRoot", "WINDIR"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let mut child = cmd.spawn().map_err(|_| Failure::Unavailable)?;
        // No image bytes enter the verified process until the strict per-worker job is assigned.
        let guard = match Guard::assign(&child) {
            Some(g) => g,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Unavailable);
            }
        };
        let mut input = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let writer = std::thread::spawn(move || input.write_all(&png));
        let reader = std::thread::spawn(move || collect(out, MAX_OUTPUT));
        let errors = std::thread::spawn(move || collect(err, 8 * 1024));
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break Err(Failure::Stopped);
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    break if status.success() {
                        Ok(())
                    } else {
                        Err(Failure::Invalid)
                    };
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(Failure::Invalid);
                }
            }
        };
        drop(guard);
        let written = writer.join().ok().and_then(Result::ok);
        let data = reader.join().ok().and_then(Result::ok);
        let stderr = errors.join().ok().and_then(Result::ok);
        status?;
        if written.is_none() || stderr.is_none() || stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        data.ok_or(Failure::Invalid)
    }
    static RUNNING: AtomicBool = AtomicBool::new(false);
    struct One;
    impl Drop for One {
        fn drop(&mut self) {
            RUNNING.store(false, Ordering::Release);
        }
    }
    pub(super) fn run(path: PathBuf, stop: Arc<AtomicBool>) -> Result<ResultData, Failure> {
        if RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(Failure::Stopped);
        }
        let _one = One;
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        let bundle = Bundle::verified().ok_or(Failure::Unavailable)?;
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        if !local(&path)
            || path
                .ancestors()
                .any(|p| !p.as_os_str().is_empty() && !plain(p))
        {
            return Err(Failure::Image);
        }
        let file = open(&path).map_err(|_| Failure::Image)?;
        let data = read_bound(&file, MAX_IMAGE).map_err(|_| Failure::Image)?;
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Stopped);
        }
        let source_sha = hash(&data);
        let mut reader = image::ImageReader::new(Cursor::new(&data))
            .with_guessed_format()
            .map_err(|_| Failure::Image)?;
        if !matches!(
            reader.format(),
            Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        ) {
            return Err(Failure::Image);
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_DIM);
        limits.max_image_height = Some(MAX_DIM);
        limits.max_alloc = Some(16 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(|_| Failure::Image)?.into_rgba8();
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
            return Err(Failure::Image);
        }
        // Composite alpha onto white before OCR; transparent hidden pixels are not text.
        let mut gray = image::GrayImage::new(w, h);
        for (x, y, pixel) in image.enumerate_pixels() {
            let [r, g, b, a] = pixel.0.map(u32::from);
            let lum = (299 * r + 587 * g + 114 * b + 500) / 1000;
            let visible = ((lum * a + 255 * (255 - a) + 127) / 255) as u8;
            gray.put_pixel(x, y, image::Luma([visible]));
        }
        let mut normalized = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(super::super::receipt_ocr_image::deskew(gray))
            .write_to(&mut normalized, image::ImageFormat::Png)
            .map_err(|_| Failure::Image)?;
        let png = normalized.into_inner();
        if png.len() > 2 * 1024 * 1024 {
            return Err(Failure::Image);
        }
        let output = execute(&bundle, png, &stop)?;
        let preview = parse(&output, w, h).map_err(|_| Failure::Invalid)?;
        Ok(ResultData {
            source_sha,
            preview,
        })
    }
}
