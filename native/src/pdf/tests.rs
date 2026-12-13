use super::*;
use lopdf::{Document, Object, Stream, dictionary};
use std::{fs, io::Read};
use tempfile::tempdir;

fn sample(path: &Path, labels: &[&str]) {
    let mut doc = Document::with_version("1.5");
    let root = doc.new_object_id();
    let font =
        doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let mut kids = vec![];
    for label in labels {
        let text = format!("BT /F1 18 Tf 20 180 Td ({label}) Tj ET");
        let stream = doc.add_object(Stream::new(dictionary! {}, text.into_bytes()));
        let page = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>root,"Contents"=>stream});
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        root,
        dictionary! {
            "Type"=>"Pages","Count"=>kids.len() as i64,"Kids"=>kids,
            "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},
            "MediaBox"=>vec![0.into(),0.into(),300.into(),400.into()],"Rotate"=>90
        }
        .into(),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>root});
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn plan(tool: Tool, paths: &[&Path]) -> Plan {
    let mut plan = Plan::new(tool);
    for path in paths {
        plan.files.push(document::inspect(tool, path).unwrap());
    }
    plan
}

#[test]
fn merge_preserves_content_and_inherited_resources() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("one.pdf");
    let b = dir.path().join("two.pdf");
    let result = dir.path().join("output.pdf");
    sample(&a, &["A", "B"]);
    sample(&b, &["C"]);
    let merge = plan(Tool::Merge, &[&b, &a]);
    document::process(&merge, &result, |_| {}).unwrap();
    let out = Document::load(result).unwrap();
    assert_eq!(out.page_iter().count(), 3);
    for (i, letter) in ["C", "A", "B"].iter().enumerate() {
        assert_eq!(out.extract_text(&[i as u32 + 1]).unwrap().trim(), *letter);
    }
    for src in merge.files {
        assert_eq!(
            document::inspect(Tool::Merge, &src.path).unwrap().digest,
            src.digest
        );
    }
}

#[test]
fn extract_pages_leaves_out_hidden_destinations_and_rotates_in_order() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("original.pdf");
    sample(&src, &["A", "omitted", "C"]);
    let mut doc = Document::load(&src).unwrap();
    let ids = doc.get_pages();
    doc.get_dictionary_mut(ids[&1])
        .unwrap()
        .set("Dest", vec![Object::Reference(ids[&2]), "Fit".into()]);
    doc.save(&src).unwrap();
    for tool in [Tool::Organize, Tool::Split] {
        let mut plan = plan(tool, &[&src]);
        plan.pages = vec![
            Page {
                selected: false,
                ..Page::new(2)
            },
            Page {
                rotation: 90,
                ..Page::new(3)
            },
            Page::new(1),
        ];
        let path = dir.path().join(format!("{tool:?}.pdf"));
        document::process(&plan, &path, |_| {}).unwrap();
        let result = Document::load(path).unwrap();
        assert_eq!(result.extract_text(&[1]).unwrap().trim(), "C");
        assert_eq!(result.extract_text(&[2]).unwrap().trim(), "A");
        let first = result.page_iter().next().unwrap();
        assert_eq!(
            result
                .get_dictionary(first)
                .unwrap()
                .get(b"Rotate")
                .unwrap()
                .as_i64()
                .unwrap(),
            180
        );
        assert_eq!(
            result
                .objects
                .values()
                .filter(|o| o.as_dict().is_ok_and(|dict| dict.has_type(b"Page")))
                .count(),
            2
        );
    }
}

#[test]
fn rebuilt_catalog_preserves_layers_and_links_after_renumbering() {
    let dir = tempdir().unwrap();
    let plain = dir.path().join("plain.pdf");
    let layered = dir.path().join("layered.pdf");
    sample(&plain, &["Cover"]);
    let mut cover = Document::load(&plain).unwrap();
    let null = cover.add_object(Object::Null);
    let catalog = cover.catalog_mut().unwrap();
    catalog.set("Names", Object::Null);
    catalog.set("Dests", null);
    catalog.set("OCProperties", Object::Null);
    cover.save(&plain).unwrap();
    sample(&layered, &["First", "Target"]);
    let mut doc = Document::load(&layered).unwrap();
    let target = doc.get_pages()[&2];
    let layer =
        doc.add_object(dictionary! {"Type"=>"OCG", "Name"=>Object::string_literal("Draft")});
    let dest = vec![Object::Reference(target), "Fit".into()];
    let tree = doc.add_object(dictionary! {
        "Names" => vec![Object::string_literal("Target"), Object::Array(dest.clone())]
    });
    let names = doc.add_object(dictionary! {"Dests"=>tree});
    let catalog = doc.catalog_mut().unwrap();
    catalog.set("Names", names);
    catalog.set("Dests", dictionary! {"Legacy"=>dest});
    catalog.set(
        "OCProperties",
        dictionary! {
            "OCGs"=>vec![Object::Reference(layer)],
            "D"=>dictionary! {"OFF"=>vec![Object::Reference(layer)]}
        },
    );
    doc.save(&layered).unwrap();

    for tool in [Tool::Merge, Tool::Split, Tool::Organize] {
        let mut work = if tool == Tool::Merge {
            plan(tool, &[&plain, &layered])
        } else {
            plan(tool, &[&layered])
        };
        work.pages = vec![Page::new(2)];
        let path = dir.path().join(format!("{tool:?}.pdf"));
        document::process(&work, &path, |_| {}).unwrap();
        let out = Document::load(path).unwrap();
        let page = out.page_iter().last().unwrap();
        let catalog = out.catalog().unwrap();
        let layers = catalog.get(b"OCProperties").unwrap().as_dict().unwrap();
        let off = layers
            .get(b"D")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"OFF")
            .unwrap();
        let hidden = off.as_array().unwrap()[0].as_reference().unwrap();
        assert!(out.get_dictionary(hidden).unwrap().has_type(b"OCG"));
        let legacy = catalog
            .get(b"Dests")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Legacy")
            .unwrap();
        let names = catalog.get(b"Names").unwrap().as_dict().unwrap();
        let tree = names.get_deref(b"Dests", &out).unwrap().as_dict().unwrap();
        let named = &tree.get(b"Names").unwrap().as_array().unwrap()[1];
        for dest in [legacy, named] {
            assert_eq!(dest.as_array().unwrap()[0].as_reference().unwrap(), page);
        }
    }
    let conflict = plan(Tool::Merge, &[&layered, &layered]);
    let output = dir.path().join("conflict.pdf");
    assert_eq!(
        document::process(&conflict, &output, |_| {}).err(),
        Some(Error::CatalogConflict)
    );
}

#[test]
fn missing_destination_cannot_become_a_stream_during_merge() {
    let dir = tempdir().unwrap();
    let cover = dir.path().join("cover.pdf");
    let body = dir.path().join("body.pdf");
    sample(&cover, &["Cover"]);
    sample(&body, &["Text"]);
    let mut doc = Document::load(&body).unwrap();
    // The second document's content stream will occupy this previously unused ID.
    let missing = (doc.max_id + 4, 0);
    doc.catalog_mut().unwrap().set("Dests", missing);
    doc.save(&body).unwrap();
    let output = dir.path().join("merged.pdf");
    let work = plan(Tool::Merge, &[&cover, &body]);
    document::process(&work, &output, |_| {}).unwrap();
    let merged = Document::load(&output).unwrap();
    assert!(!merged.catalog().unwrap().has(b"Dests"));
    assert_eq!(merged.extract_text(&[2]).unwrap().trim(), "Text");
}

#[test]
fn merge_rejects_cross_document_destination_shadowing_in_both_orders() {
    let dir = tempdir().unwrap();
    let legacy = dir.path().join("legacy.pdf");
    let modern = dir.path().join("modern.pdf");
    for path in [&legacy, &modern] {
        sample(path, &["Chapter"]);
        let mut doc = Document::load(path).unwrap();
        let target = Object::Array(vec![doc.page_iter().next().unwrap().into(), "Fit".into()]);
        let catalog = doc.catalog_mut().unwrap();
        if path == &legacy {
            catalog.set("Dests", dictionary! {"Intro"=>target});
        } else {
            let names = vec![Object::string_literal("Intro"), target];
            catalog.set("Names", dictionary! {"Dests"=>dictionary! {"Names"=>names}});
        }
        doc.save(path).unwrap();
    }
    for paths in [[&legacy, &modern], [&modern, &legacy]] {
        let work = plan(Tool::Merge, &[paths[0], paths[1]]);
        let output = paths[0].with_extension("out.pdf");
        assert_eq!(
            document::process(&work, &output, |_| {}).err(),
            Some(Error::CatalogConflict)
        );
    }
}

#[test]
fn word_preserves_literal_text_and_page_breaks() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("sample.pdf");
    sample(&src, &["**Title** & text", "Second"]);
    let path = dir.path().join("copy.docx");
    let plan = plan(Tool::Word, &[&src]);
    document::process(&plan, &path, |_| {}).unwrap();
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("**Title** &amp; text"));
    assert!(xml.contains("Second"));
    assert_eq!(xml.matches("w:type=\"page\"").count(), 1);
}

#[test]
fn reject_changed_corrupt_and_interactive_documents() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("sample.pdf");
    sample(&src, &["One"]);
    let plan = plan(Tool::Compress, &[&src]);
    let mut doc = Document::load(&src).unwrap();
    doc.catalog_mut().unwrap().set("AcroForm", dictionary! {});
    doc.save(&src).unwrap();
    assert_eq!(
        document::inspect(Tool::Merge, &src).err(),
        Some(Error::Unsupported)
    );
    assert_eq!(
        document::process(&plan, &dir.path().join("result.pdf"), |_| {}).err(),
        Some(Error::Changed)
    );
    doc.trailer
        .set("Encrypt", dictionary! {"Filter"=>"Standard"});
    doc.save(&src).unwrap();
    assert_eq!(
        document::inspect(Tool::Merge, &src).err(),
        Some(Error::Locked)
    );
    fs::write(&src, b"invalid").unwrap();
    assert_eq!(
        document::inspect(Tool::Word, &src).err(),
        Some(Error::Invalid)
    );
}

#[test]
fn concurrent_save_never_replaces_destination() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let target = dir.path().join("result");
    fs::write(&source, b"original").unwrap();
    assert!(save_copy(&source, &source).is_err());
    std::thread::scope(|scope| {
        let first = scope.spawn(|| save_copy(&source, &target));
        let second = save_copy(&source, &target);
        assert_ne!(first.join().unwrap().is_ok(), second.is_ok());
    });
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn images_make_a4_pages_and_scans_require_ocr() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("photo.png");
    image::RgbImage::new(40, 50).save(&src).unwrap();
    let output = dir.path().join("photo.pdf");
    document::process(&plan(Tool::Images, &[&src]), &output, |_| {}).unwrap();
    let mut word = plan(Tool::Word, &[&output]);
    assert_eq!(word.files[0].scanned, vec![1]);
    assert!(!word.ready());
    word.ocr = true;
    assert!(word.ready());
    #[cfg(windows)]
    {
        let image = render::preview(&output, 1, 840).unwrap();
        assert_eq!(image.height(), 840);
        assert!(image.width() < image.height());
        // A machine without an installed recognition language can still render PDFs.
        assert!(matches!(
            render::recognize(&output, 1),
            Ok(_) | Err(Error::Ocr)
        ));
    }
}

#[test]
fn compression_joins_text_streams_and_never_increases_file_size() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("text.pdf");
    sample(&src, &["First", "Last"]);
    let mut doc = Document::load(&src).unwrap();
    let first = doc.get_pages()[&1];
    let parts: Vec<Object> = (0..36)
        .map(|i| {
            let text = format!("BT /F1 8 Tf 20 {} Td (Text line {i}) Tj ET\n", i * 10);
            let mut stream = Stream::new(dictionary! {}, text.into_bytes());
            stream.compress().unwrap();
            doc.add_object(stream).into()
        })
        .collect();
    doc.get_dictionary_mut(first)
        .unwrap()
        .set("Contents", parts);
    doc.save(&src).unwrap();
    let original = fs::read(&src).unwrap();
    let output = dir.path().join("compact.pdf");
    let report = document::process(&plan(Tool::Compress, &[&src]), &output, |_| {}).unwrap();
    assert!(report.bytes < original.len() as u64);
    assert_eq!(fs::read(&src).unwrap(), original);
    let compact = Document::load(&output).unwrap();
    assert_eq!(
        compact.extract_text(&[1, 2]).unwrap(),
        doc.extract_text(&[1, 2]).unwrap()
    );
    let redo = dir.path().join("again.pdf");
    let second = document::process(&plan(Tool::Compress, &[&output]), &redo, |_| {}).unwrap();
    assert!(second.bytes <= report.bytes);
}

#[test]
fn compression_skips_masks_and_preserves_lossless_images() {
    let mut doc = Document::new();
    let image = Stream::new(
        dictionary! {
            "Subtype"=>"Image", "BitsPerComponent"=>8, "Width"=>240,"Height"=>240,
            "ColorSpace"=>"DeviceRGB"
        },
        vec![155; 240 * 240 * 3],
    );
    let id = doc.add_object(image.clone());
    let mut masked = image.clone();
    masked.dict.set("SMask", id);
    let mask_id = doc.add_object(masked);
    images::compress(&mut doc, Quality::Lossless);
    assert_eq!(
        doc.get_object(id).unwrap().as_stream().unwrap().content,
        image.content
    );
    images::compress(&mut doc, Quality::Balanced);
    assert!(
        doc.get_object(id)
            .unwrap()
            .as_stream()
            .unwrap()
            .content
            .len()
            < image.content.len()
    );
    assert_eq!(
        doc.get_object(mask_id)
            .unwrap()
            .as_stream()
            .unwrap()
            .content,
        image.content
    );
}
