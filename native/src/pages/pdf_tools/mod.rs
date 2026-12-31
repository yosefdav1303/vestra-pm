//! Files → PDF tools. Disk inputs are read directly. Only an explicit import
//! after saving goes through the workspace's copy-and-register path.
mod receipt_ocr;
mod receipt_ocr_image;
mod receipt_ocr_parse;
mod receipt_ocr_worker;
mod view;

use crate::{
    App,
    i18n::t,
    pdf::{self, Error, Job, Page, Plan, Report, Request, Tool},
};
use rune::{FileDialogOptions, Pixels, Tx};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    thread::JoinHandle,
    time::Duration,
};
use tempfile::TempDir;
pub use view::draw;

struct Output {
    dir: Arc<TempDir>,
    path: PathBuf,
    report: Report,
}

#[derive(Default)]
pub struct View {
    pub open: bool,
    receipt_ocr: receipt_ocr::View,
    picked: Option<PathBuf>,
    plan: Option<Plan>,
    library: bool,
    job: Option<Job>,
    progress: u32,
    error: Option<String>,
    pixels: Option<Pixels>,
    thumbs: Vec<Option<Pixels>>,
    show_original: bool,
    page: u32,
    file: usize,
    drag_target: Option<usize>,
    output: Option<Output>,
    synced: Option<PathBuf>,
    saving: Option<JoinHandle<io::Result<PathBuf>>>,
    saved: Option<PathBuf>,
}

fn message(error: Error) -> &'static str {
    match error {
        Error::Read => t("Could not open this file. Check its location and permissions."),
        Error::Locked => t("This PDF is protected. Choose an unprotected copy."),
        Error::Unsupported => {
            t("To preserve forms and signatures, choose a PDF without these features.")
        }
        Error::CatalogConflict => t(
            "These PDFs have conflicting layers or internal links. Choose a different combination.",
        ),
        Error::Invalid => t("This PDF is empty or unreadable. Choose another PDF."),
        Error::Image => t("This image could not be read. Choose a JPG or PNG."),
        Error::Changed => t("The source changed. Select it again before continuing."),
        Error::Ocr => t("Local OCR is unavailable. Check the installed OCR languages."),
        Error::NoText => t("No readable text found. Try a clearer scan."),
        Error::Write => t("Could not create the copy. Check available disk space."),
        Error::Failed => t("Processing stopped. Try another file."),
        Error::Preview => t("Preview unavailable"),
    }
}

impl View {
    pub fn show(&mut self, picked: Option<PathBuf>) {
        *self = Self {
            open: true,
            picked,
            ..Default::default()
        };
        if let Some(path) = self.picked.clone() {
            self.start(Request::Preview(path, 1, 0));
        }
    }

    fn back(&mut self) {
        self.error = None;
        if matches!(
            self.job.as_ref().map(|j| &j.request),
            Some(Request::Preview(..))
        ) {
            self.job = None;
        }
        if self.job.take().is_some() {
            return;
        }
        if self.library || self.synced.is_some() {
            self.library = false;
            self.synced = None;
        } else if self.saved.is_some() {
            self.show(None);
        } else if self.output.take().is_some() {
            self.show_original = false;
            self.page = 1;
            self.file = 0;
            self.refresh();
        } else if self.plan.is_some() {
            let picked = self.picked.take();
            self.show(picked);
        } else {
            *self = Self::default();
        }
    }

    fn start(&mut self, request: Request) {
        if matches!(
            self.job.as_ref().map(|j| &j.request),
            Some(Request::Preview(..))
        ) {
            self.job = None;
        }
        if self.job.is_some() || self.saving.is_some() {
            return;
        }
        if matches!(request, Request::Preview(..)) {
            self.pixels = None;
        }
        self.error = None;
        self.progress = 0;
        match Job::start(request) {
            Ok(job) => self.job = Some(job),
            Err(_) => self.error = Some(message(Error::Failed).to_owned()),
        }
    }

    fn select(&mut self, tool: Tool) {
        self.job = None;
        self.error = None;
        self.pixels = None;
        self.plan = Some(Plan::new(tool));
        self.thumbs.clear();
        if let Some(path) = self.picked.clone().filter(|p| tool.accepts(p)) {
            self.add(&[path]);
        }
    }

    fn add(&mut self, paths: &[PathBuf]) {
        if self.saved.is_some() || self.output.is_some() || paths.is_empty() {
            return;
        }
        self.library = false;
        if self.plan.is_none() {
            if paths.iter().all(|p| Tool::Images.accepts(p)) {
                self.select(Tool::Images);
            } else if paths.iter().all(|p| Tool::Merge.accepts(p)) {
                if paths.len() == 1 {
                    self.show(Some(paths[0].clone()));
                    return;
                }
                self.select(Tool::Merge);
            } else {
                self.error = Some(t("Choose PDFs or images separately.").into());
                return;
            }
        }
        let Some(plan) = &self.plan else { return };
        if !plan.tool.multiple() && paths.len() != 1 {
            self.error = Some(t("Select one PDF for this tool.").into());
        } else if paths.iter().any(|p| !plan.tool.accepts(p)) {
            self.error = Some(
                if plan.tool == Tool::Images {
                    t("Select JPG or PNG images.")
                } else {
                    t("Select PDF files only.")
                }
                .into(),
            );
        } else {
            self.start(Request::Inspect(plan.tool, paths.to_vec()));
        }
    }

    fn refresh(&mut self) {
        let Some(plan) = &self.plan else { return };
        let path = if let Some(output) = self.output.as_ref().filter(|_| !self.show_original) {
            output.path.clone()
        } else if let Some(file) = plan.files.get(self.file) {
            file.path.clone()
        } else {
            self.pixels = None;
            return;
        };
        let rotation = if self.output.is_none() {
            plan.pages
                .iter()
                .find(|p| p.number == self.page)
                .map_or(0, |p| p.rotation)
        } else {
            0
        };
        self.start(Request::Preview(path, self.page, rotation));
    }

    fn complete(&mut self, job: Job, report: Report) {
        let pixels = job.preview("preview");
        let Some(plan) = self.plan.as_mut() else {
            self.pixels = pixels;
            return;
        };
        match &job.request {
            Request::Inspect(..) => {
                if !plan.tool.multiple() {
                    *plan = Plan::new(plan.tool);
                    self.thumbs.clear();
                }
                if plan.tool.multiple() {
                    for index in 0..report.files.len() {
                        let thumb = (self.thumbs.len() < pdf::THUMBNAILS)
                            .then(|| job.preview(&format!("thumb-{index}")))
                            .flatten();
                        self.thumbs.push(thumb);
                    }
                }
                self.file = plan.files.len();
                plan.files.extend(report.files);
                if matches!(plan.tool, Tool::Split | Tool::Organize) {
                    self.thumbs = (0..pdf::THUMBNAILS.min(plan.files[0].pages as usize))
                        .map(|i| job.preview(&format!("thumb-{i}")))
                        .collect();
                    plan.pages = (1..=plan.files[0].pages)
                        .map(|number| Page {
                            selected: plan.tool == Tool::Organize || number == 1,
                            ..Page::new(number)
                        })
                        .collect();
                }
                self.page = 1;
            }
            Request::Process(_) => {
                self.show_original = false;
                self.file = 0;
                self.page = 1;
                let path = job
                    .dir
                    .path()
                    .join(format!("result.{}", plan.tool.extension()));
                self.output = Some(Output {
                    dir: job.dir.clone(),
                    path,
                    report,
                });
            }
            Request::Preview(..) => {}
        }
        self.pixels = pixels;
    }

    fn reorder(&mut self, from: usize, to: usize) {
        let Some(plan) = &mut self.plan else { return };
        let len = if plan.tool.multiple() {
            plan.files.len()
        } else {
            plan.pages.len()
        };
        if from >= len || to >= len || from == to {
            return;
        }
        if plan.tool.multiple() {
            let selected = plan.files.remove(from);
            plan.files.insert(to, selected);
            let thumb = self.thumbs.remove(from);
            self.thumbs.insert(to, thumb);
            self.file = to;
            self.page = 1;
            self.refresh();
        } else {
            let page = plan.pages.remove(from);
            plan.pages.insert(to, page);
            if self.page != page.number {
                self.page = page.number;
                self.refresh();
            }
        }
    }

    fn save(&mut self, path: PathBuf) {
        let Some(output) = &self.output else { return };
        // Finish any outstanding preview before the result directory is released.
        self.job = None;
        self.synced = None;
        self.error = None;
        let dir = output.dir.clone();
        let source = output.path.clone();
        match std::thread::Builder::new()
            .name("pdf-save".into())
            .spawn(move || {
                let _keep_alive = dir;
                pdf::save_copy(&source, &path)?;
                Ok(path)
            }) {
            Ok(thread) => self.saving = Some(thread),
            Err(_) => self.error = Some(message(Error::Write).into()),
        }
    }
}

pub fn tick(s: &mut App, tx: &mut Tx) -> bool {
    if s.fv.pdf.receipt_ocr.open {
        return receipt_ocr::tick(s, tx);
    }
    let v = &mut s.fv.pdf;
    if let Some(job) = v.job.as_mut() {
        if let Some(result) = job.poll() {
            let job = v.job.take().unwrap();
            match result {
                Ok(report) => v.complete(job, report),
                Err(error) => v.error = Some(message(error).into()),
            }
            return true;
        }
        tx.wake_after(Duration::from_millis(90));
        let progress = job.progress().unwrap_or(v.progress);
        return std::mem::replace(&mut v.progress, progress) != progress;
    }
    if let Some(task) = &v.saving {
        if !task.is_finished() {
            tx.wake_after(Duration::from_millis(90));
            return false;
        }
        match v.saving.take().unwrap().join() {
            Ok(Ok(path)) => {
                v.saved = Some(path);
                v.thumbs.clear();
                v.output = None;
                v.pixels = None;
            }
            Ok(Err(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                v.error = Some(t("That name is already in use. Save with a different name.").into())
            }
            _ => {
                v.error = Some(
                    t("Could not save here. Choose a writable folder with enough space.").into(),
                )
            }
        }
        return true;
    }
    false
}

fn browse(s: &mut App, tx: &mut Tx) {
    let tool = s.fv.pdf.plan.as_ref().map(|p| p.tool);
    let options = FileDialogOptions::new().add_to_recent(false);
    let options = match tool {
        None => options.filter(t("PDF and images"), &["pdf", "jpg", "jpeg", "png"]),
        Some(Tool::Images) => options.filter(t("Images"), &["jpg", "jpeg", "png"]),
        _ => options.filter("PDF", &["pdf"]),
    };
    if tool.is_none_or(Tool::multiple) {
        tx.open_files(options, |s: &mut App, picked, _| match picked {
            Ok(Some(paths)) => s.fv.pdf.add(&paths),
            Err(_) => s.fv.pdf.error = Some(message(Error::Read).into()),
            _ => {}
        });
    } else {
        tx.open_file(options, |s: &mut App, picked, _| match picked {
            Ok(Some(path)) => s.fv.pdf.add(&[path]),
            Err(_) => s.fv.pdf.error = Some(message(Error::Read).into()),
            _ => {}
        });
    }
}

fn in_sync_folder(path: &Path) -> bool {
    path.ancestors().skip(1).any(|dir| {
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        matches!(
            name.as_str(),
            "onedrive" | "google drive" | "dropbox" | "icloud drive"
        ) || name.starts_with("onedrive - ")
    }) || ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|dir| path.starts_with(dir))
}

fn save_as(s: &mut App, tx: &mut Tx) {
    let v = &mut s.fv.pdf;
    let Some(plan) = &v.plan else { return };
    v.synced = None;
    let ext = plan.tool.extension();
    let stem = plan.files[0]
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let mut options = FileDialogOptions::new()
        .add_to_recent(false)
        .filter(ext.to_uppercase(), &[ext]);
    options.file_name = Some(format!(
        "{} - {}.{ext}",
        vestra_core::file_name(&stem),
        view::name(plan.tool)
    ));
    tx.save_file(options, move |s: &mut App, picked, _| {
        let v = &mut s.fv.pdf;
        match picked {
            Ok(Some(mut path)) => {
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
                {
                    path.as_mut_os_string().push(format!(".{ext}"));
                }
                if path.exists() {
                    v.error =
                        Some(t("That name is already in use. Save with a different name.").into());
                } else if in_sync_folder(&path) {
                    v.synced = Some(path);
                } else {
                    v.save(path);
                }
            }
            Err(_) => v.error = Some(message(Error::Write).into()),
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "receipt_ocr_tests.rs"]
mod receipt_ocr_tests;
