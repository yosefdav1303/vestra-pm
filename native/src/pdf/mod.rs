//! Local document tools. The worker starts before the workspace, updater and Notch.
mod document;
mod images;
mod render;
#[cfg(test)]
mod tests;
mod worker;

pub use worker::{Job, THUMBNAILS, run_worker, save_copy};

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Merge,
    Compress,
    Word,
    Organize,
    Split,
    Images,
}

impl Tool {
    pub fn multiple(self) -> bool {
        matches!(self, Self::Merge | Self::Images)
    }

    pub fn accepts(self, path: &Path) -> bool {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if self == Self::Images {
            matches!(ext.as_str(), "jpg" | "jpeg" | "png")
        } else {
            ext == "pdf"
        }
    }

    pub fn extension(self) -> &'static str {
        if self == Self::Word { "docx" } else { "pdf" }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Quality {
    Lossless,
    #[default]
    Balanced,
    Small,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    pub bytes: u64,
    pub pages: u32,
    pub scanned: Vec<u32>,
    pub digest: [u8; 32],
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Page {
    pub number: u32,
    pub rotation: i64,
    pub selected: bool,
}

impl Page {
    pub fn new(number: u32) -> Self {
        Self {
            number,
            rotation: 0,
            selected: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub tool: Tool,
    pub files: Vec<Source>,
    pub pages: Vec<Page>,
    pub quality: Quality,
    pub ocr: bool,
}

impl Plan {
    pub fn new(tool: Tool) -> Self {
        Self {
            tool,
            files: vec![],
            pages: vec![],
            quality: Quality::default(),
            ocr: false,
        }
    }

    pub fn count(&self) -> u32 {
        match self.tool {
            Tool::Organize | Tool::Split => self.pages.iter().filter(|p| p.selected).count() as u32,
            _ => self.files.iter().map(|f| f.pages).sum(),
        }
    }

    pub fn ready(&self) -> bool {
        self.count() > 0
            && match self.tool {
                Tool::Merge => self.files.len() >= 2,
                Tool::Images => !self.files.is_empty(),
                Tool::Word => {
                    self.files.len() == 1
                        && (self.files[0].scanned.len() < self.files[0].pages as usize || self.ocr)
                }
                _ => self.files.len() == 1,
            }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Request {
    Inspect(Tool, Vec<PathBuf>),
    Preview(PathBuf, u32, i64),
    Process(Plan),
}

#[derive(Default, Serialize, Deserialize)]
pub struct Report {
    pub files: Vec<Source>,
    pub text: String,
    pub text_page: u32,
    pub bytes: u64,
    pub blank: Vec<u32>,
}

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub enum Error {
    Read,
    Locked,
    Unsupported,
    CatalogConflict,
    Invalid,
    Image,
    Changed,
    Ocr,
    NoText,
    Write,
    Failed,
    Preview,
}
type Result<T> = std::result::Result<T, Error>;
