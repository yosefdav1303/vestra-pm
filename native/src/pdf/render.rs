//! Only rasterize the requested page. Never send documents to the Assistant.
use super::{Error, Result, images};
use std::path::Path;

pub fn preview(path: &Path, number: u32, limit: u32) -> Result<image::DynamicImage> {
    if super::Tool::Images.accepts(path) {
        let bytes = std::fs::read(path).map_err(|_| Error::Read)?;
        return Ok(images::read(&bytes)?.thumbnail(limit, limit));
    }
    let png = platform::raster(path, number, limit).map_err(|_| Error::Preview)?;
    let image = images::read(&png)?;
    if image.width().max(image.height()) > limit {
        return Ok(image.thumbnail(limit, limit));
    }
    Ok(image)
}

pub fn recognize(path: &Path, number: u32) -> Result<String> {
    platform::ocr(path, number).map_err(|_| Error::Ocr)
}

#[cfg(windows)]
mod platform {
    use std::path::Path;
    use windows::{
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::{
            StorageFile,
            Streams::{Buffer, DataReader, InMemoryRandomAccessStream, InputStreamOptions},
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::{HSTRING, Result},
    };

    fn in_apartment<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
        // This runs on the worker's main thread, before any Rune windows exist.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let result = work();
        unsafe { RoUninitialize() };
        result
    }

    fn render(path: &Path, number: u32, limit: u32) -> Result<InMemoryRandomAccessStream> {
        // Windows returns canonical workspace paths with a verbatim prefix.
        let path = path.to_string_lossy();
        let ordinary = path
            .strip_prefix(r"\\?\")
            .filter(|p| p.as_bytes().get(1) == Some(&b':'))
            .unwrap_or(&path);
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(ordinary))?.get()?;
        let doc = PdfDocument::LoadFromFileAsync(&file)?.get()?;
        let page = doc.GetPage(number - 1)?;
        let size = page.Size()?;
        let scale = limit as f32 / size.Width.max(size.Height);
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((size.Width * scale).round().max(1.) as u32)?;
        options.SetDestinationHeight((size.Height * scale).round().max(1.) as u32)?;
        options.SetIsIgnoringHighContrast(true)?;
        let stream = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?
            .get()?;
        page.Close()?;
        stream.Seek(0)?;
        Ok(stream)
    }

    pub fn raster(path: &Path, number: u32, limit: u32) -> Result<Vec<u8>> {
        in_apartment(|| {
            let stream = render(path, number, limit)?;
            let size = stream.Size()? as u32;
            let buffer = Buffer::Create(size)?;
            let result = stream
                .ReadAsync(&buffer, size, InputStreamOptions::None)?
                .get()?;
            let mut png = vec![0; size as usize];
            DataReader::FromBuffer(&result)?.ReadBytes(&mut png)?;
            Ok(png)
        })
    }

    pub fn ocr(path: &Path, number: u32) -> Result<String> {
        in_apartment(|| {
            let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
            let stream = render(path, number, OcrEngine::MaxImageDimension()?.min(2400))?;
            let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
            let bitmap = decoder.GetSoftwareBitmapAsync()?.get()?;
            let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
            let mut text = String::new();
            for i in 0..lines.Size()? {
                text.push_str(&lines.GetAt(i)?.Text()?.to_string_lossy());
                text.push('\n');
            }
            Ok(text)
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use std::{
        io::{self, Write},
        path::Path,
        process::{Command, Stdio},
    };

    pub fn raster(path: &Path, number: u32, limit: u32) -> io::Result<Vec<u8>> {
        let output = Command::new("pdftoppm")
            .args([
                "-png",
                "-singlefile",
                "-scale-to",
                &limit.to_string(),
                "-f",
                &number.to_string(),
            ])
            .arg(path)
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other("PDF"));
        }
        Ok(output.stdout)
    }

    fn language_pair(list: &str) -> io::Result<String> {
        let mut languages: Vec<_> = list
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|name| !matches!(*name, "" | "osd" | "equ"))
            .collect();
        // Keep at most two recognition models in memory per page.
        languages.sort_by_key(|name| match *name {
            "ind" => 0,
            "eng" => 1,
            _ => 2,
        });
        languages.truncate(2);
        if languages.is_empty() {
            return Err(io::Error::other("No OCR languages installed"));
        }
        Ok(languages.join("+"))
    }

    pub fn ocr(path: &Path, number: u32) -> io::Result<String> {
        let list = Command::new("tesseract").arg("--list-langs").output()?;
        if !list.status.success() {
            return Err(io::Error::other("Cannot list OCR languages"));
        }
        let languages = language_pair(&String::from_utf8_lossy(&list.stdout))?;
        let png = raster(path, number, 2400)?;
        let mut child = Command::new("tesseract")
            .args(["stdin", "stdout", "-l", &languages])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        child.stdin.take().unwrap().write_all(&png)?;
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other("OCR"));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    #[test]
    fn ocr_uses_available_recognition_models() {
        assert_eq!(language_pair("Languages:\nosd\nfra\n").unwrap(), "fra");
        assert_eq!(
            language_pair("Languages:\neng\nfra\nind\n").unwrap(),
            "ind+eng"
        );
        assert!(language_pair("Languages:\nosd\nequ\n").is_err());
    }
}
