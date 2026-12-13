use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Write, path::Path};

use super::{Error, Page, Plan, Report, Result, Source, Tool, images, render};

// A PDF dictionary entry with a null value is equivalent to an absent key.
fn entry<'a>(doc: &'a Document, dict: &'a Dictionary, key: &[u8]) -> Result<Option<&'a Object>> {
    match dict.get_deref(key, doc) {
        Ok(Object::Null) | Err(lopdf::Error::DictKey(_) | lopdf::Error::ObjectNotFound(_)) => {
            Ok(None)
        }
        Ok(value) => Ok(Some(value)),
        Err(_) => Err(Error::Invalid),
    }
}

fn load(bytes: &[u8], tool: Tool) -> Result<Document> {
    let doc = Document::load_mem(bytes).map_err(|_| Error::Invalid)?;
    if doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some() {
        return Err(Error::Locked);
    }
    let catalog = doc.catalog().map_err(|_| Error::Invalid)?;
    if tool != Tool::Word
        && (entry(&doc, catalog, b"AcroForm")?.is_some()
            || entry(&doc, catalog, b"Perms")?.is_some())
    {
        return Err(Error::Unsupported);
    }
    if doc.page_iter().next().is_none() {
        return Err(Error::Invalid);
    }
    Ok(doc)
}

fn page_text(doc: &Document, number: u32) -> Result<String> {
    let mut text = String::new();
    let mut output = pdf_extract::PlainTextOutput::new(&mut text);
    pdf_extract::output_doc_page(doc, &mut output, number).map_err(|_| Error::Invalid)?;
    Ok(text.trim().to_owned())
}

pub fn inspect(tool: Tool, path: &Path) -> Result<Source> {
    if !tool.accepts(path) || !path.is_file() {
        return Err(Error::Read);
    }
    let bytes = fs::read(path).map_err(|_| Error::Read)?;
    let mut scanned = vec![];
    let pages = if tool == Tool::Images {
        images::read(&bytes)?;
        1
    } else {
        let doc = load(&bytes, tool)?;
        let count = doc.page_iter().count() as u32;
        if tool == Tool::Word {
            for number in 1..=count {
                if page_text(&doc, number)?.is_empty() {
                    scanned.push(number);
                }
            }
        }
        count
    };
    Ok(Source {
        path: path.to_owned(),
        bytes: bytes.len() as u64,
        pages,
        scanned,
        digest: Sha256::digest(&bytes).into(),
    })
}

fn source_bytes(source: &Source) -> Result<Vec<u8>> {
    let data = fs::read(&source.path).map_err(|_| Error::Read)?;
    if <[u8; 32]>::from(Sha256::digest(&data)) != source.digest {
        return Err(Error::Changed);
    }
    Ok(data)
}

// Moving pages under a new /Pages node would otherwise lose inherited resources,
// paper dimensions and rotations. Only these four attributes are inheritable.
fn detach(doc: &mut Document, id: ObjectId, root: ObjectId, turns: i64) -> Result<()> {
    let mut page = doc.get_dictionary(id).map_err(|_| Error::Invalid)?.clone();
    let mut parent = page.get(b"Parent").and_then(Object::as_reference).ok();
    let mut visited = HashSet::new();
    while let Some(ancestor) = parent {
        if !visited.insert(ancestor) {
            return Err(Error::Invalid);
        }
        let node = doc.get_dictionary(ancestor).map_err(|_| Error::Invalid)?;
        for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if !page.has(key.as_bytes())
                && let Ok(value) = node.get(key.as_bytes())
            {
                page.set(key, value.clone());
            }
        }
        parent = node.get(b"Parent").and_then(Object::as_reference).ok();
    }
    if !page.has(b"MediaBox") {
        return Err(Error::Invalid);
    }
    if turns != 0 {
        let angle = page
            .get_deref(b"Rotate", doc)
            .and_then(Object::as_i64)
            .unwrap_or(0);
        page.set("Rotate", (angle.rem_euclid(360) + turns).rem_euclid(360));
    }
    page.set("Parent", root);
    doc.objects.insert(id, page.into());
    Ok(())
}

fn copy_page_settings(doc: &Document, catalog: &mut Dictionary) -> Result<()> {
    let source = doc.catalog().map_err(|_| Error::Invalid)?;
    let layers = entry(doc, source, b"OCProperties")?;
    let legacy = entry(doc, source, b"Dests")?;
    let tree = match entry(doc, source, b"Names")? {
        Some(names) => entry(doc, names.as_dict().map_err(|_| Error::Invalid)?, b"Dests")?,
        None => None,
    };
    for value in [layers, legacy, tree].into_iter().flatten() {
        value.as_dict().map_err(|_| Error::Invalid)?;
    }
    // Readers can resolve the same link through either destination format.
    // Only allow both formats together when they came from the same file.
    if (layers.is_some() && catalog.has(b"OCProperties"))
        || ((legacy.is_some() || tree.is_some())
            && (catalog.has(b"Dests") || catalog.has(b"Names")))
    {
        return Err(Error::CatalogConflict);
    }
    if let Some(layers) = layers {
        catalog.set("OCProperties", layers.clone());
    }
    if let Some(legacy) = legacy {
        catalog.set("Dests", legacy.clone());
    }
    if let Some(tree) = tree {
        catalog.set("Names", dictionary! { "Dests" => tree.clone() });
    }
    Ok(())
}

fn clear_missing_references(doc: &mut Document) {
    // Renumbering can assign a dangling reference's ID to an unrelated object.
    let existing: HashSet<_> = doc.objects.keys().copied().collect();
    doc.traverse_objects(|object| {
        if matches!(object, Object::Reference(id) if !existing.contains(id)) {
            *object = Object::Null;
        }
    });
}

fn assemble(plan: &Plan, progress: &mut impl FnMut(u32)) -> Result<Document> {
    let mut out = Document::with_version("1.7");
    let root = out.new_object_id();
    let mut catalog = dictionary! {"Type"=>"Catalog", "Pages"=>root};
    let mut kids = Vec::new();
    for (index, source) in plan.files.iter().enumerate() {
        progress(index as u32 + 1);
        let bytes = source_bytes(source)?;
        if plan.tool == Tool::Images {
            kids.push(Object::Reference(images::add(&mut out, root, &bytes)?));
            continue;
        }
        let mut doc = load(&bytes, plan.tool)?;
        drop(bytes);
        clear_missing_references(&mut doc);
        doc.renumber_objects_with(out.max_id + 1);
        let ids = doc.get_pages();
        let mut add = |page: Page| -> Result<()> {
            let id = *ids.get(&page.number).ok_or(Error::Invalid)?;
            detach(&mut doc, id, root, page.rotation)?;
            kids.push(Object::Reference(id));
            Ok(())
        };
        if plan.tool == Tool::Merge {
            for number in 1..=source.pages {
                add(Page::new(number))?;
            }
        } else {
            for page in &plan.pages {
                if page.selected {
                    add(*page)?;
                }
            }
        }
        // A link on a retained page may still point at a discarded page.
        // Sever those references before pruning the old page tree and streams.
        if matches!(plan.tool, Tool::Split | Tool::Organize) {
            let mut omitted: HashSet<_> = ids.values().copied().collect();
            for page in plan.pages.iter().filter(|p| p.selected) {
                omitted.remove(&ids[&page.number]);
            }
            if !omitted.is_empty() {
                doc.traverse_objects(|object| {
                    if matches!(object,Object::Reference(id) if omitted.contains(id)) {
                        *object = Object::Null;
                    }
                });
            }
        }
        copy_page_settings(&doc, &mut catalog)?;
        out.max_id = doc.max_id;
        out.objects.append(&mut doc.objects);
    }
    out.objects.insert(
        root,
        dictionary! {
            "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids
        }
        .into(),
    );
    let catalog = out.add_object(catalog);
    out.trailer.set("Root", catalog);
    out.prune_objects();
    Ok(out)
}

fn word(plan: &Plan, file: &mut fs::File, progress: &mut impl FnMut(u32)) -> Result<Report> {
    let source = &plan.files[0];
    let bytes = source_bytes(source)?;
    let doc = load(&bytes, plan.tool)?;
    // OCR reopens the file for each page. Use the digest-checked bytes even
    // if an editor replaces the source while the conversion is running.
    let snapshot = if plan.ocr {
        let mut temp = tempfile::Builder::new()
            .suffix(".pdf")
            .tempfile_in(std::env::current_dir().map_err(|_| Error::Write)?)
            .map_err(|_| Error::Write)?;
        temp.write_all(&bytes).map_err(|_| Error::Write)?;
        Some(temp.into_temp_path())
    } else {
        None
    };
    drop(bytes);
    let mut pages = vec![];
    let mut report = Report::default();
    for number in 1..=source.pages {
        progress(number);
        let mut text = page_text(&doc, number)?;
        if text.is_empty()
            && let Some(snapshot) = &snapshot
        {
            text = render::recognize(snapshot, number)?;
        }
        if text.trim().is_empty() {
            report.blank.push(number);
        } else if report.text.is_empty() {
            report.text_page = number;
            report.text = text.chars().take(1500).collect();
        }
        pages.push(text);
    }
    if report.text.is_empty() {
        return Err(Error::NoText);
    }
    let docx = vestra_core::docx_text_pages(&pages).map_err(|_| Error::Write)?;
    file.write_all(&docx).map_err(|_| Error::Write)?;
    Ok(report)
}

pub fn process(plan: &Plan, path: &Path, mut progress: impl FnMut(u32)) -> Result<Report> {
    if !plan.ready() {
        return Err(Error::Invalid);
    }
    let mut file = fs::File::create_new(path).map_err(|_| Error::Write)?;
    let mut report = if plan.tool == Tool::Word {
        word(plan, &mut file, &mut progress)?
    } else {
        let mut doc = if plan.tool == Tool::Compress {
            let mut doc = load(&source_bytes(&plan.files[0])?, plan.tool)?;
            doc.prune_objects();
            images::compress(&mut doc, plan.quality);
            doc
        } else {
            assemble(plan, &mut progress)?
        };
        doc.compress();
        doc.save_to(&mut file).map_err(|_| Error::Write)?;
        drop(doc);
        let saved = Document::load(path).map_err(|_| Error::Write)?;
        if saved.page_iter().count() != plan.count() as usize {
            return Err(Error::Write);
        }
        Report::default()
    };
    report.bytes = file.metadata().map_err(|_| Error::Write)?.len();
    Ok(report)
}
