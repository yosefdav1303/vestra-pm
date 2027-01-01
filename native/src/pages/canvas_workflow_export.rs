//! Deterministic, bounded local workflow text exports. No file or external
//! source is read from a model suggestion; names are host-generated.
use super::canvas_workflow::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 2 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSpec {
    pub name: String,
    pub output: Action,
    pub source_sha256: String,
    pub expected_sha256: String,
}
pub(super) fn is_export(output: Action) -> bool {
    matches!(output, Action::Word | Action::Markdown | Action::Pptx | Action::Excel)
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(super) fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn filename(run: i64, node: u32, title: &str, output: Action) -> Result<String, String> {
    if run <= 0 || node == 0 {
        return Err("Invalid workflow output identity.".into());
    }
    let ext = match output {
        Action::Word => "docx",
        Action::Markdown => "md",
        Action::Pptx => "pptx",
        Action::Excel => "xlsx",
        _ => return Err("Unsupported workflow export.".into()),
    };
    // ASCII-only slug prevents reserved device paths, confusing Unicode
    // formatting, separators and trailing-space/dot Windows normalization.
    let slug = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    let slug = slug.chars().take(40).collect::<String>();
    let slug = slug.trim_matches('-');
    Ok(format!(
        "workflow-{run}-{node}-{}.{ext}",
        if slug.is_empty() { "report" } else { slug }
    ))
}
fn bytes(output: Action, title: &str, body: &str) -> Result<Vec<u8>, String> {
    if title.trim().is_empty()
        || title.len() > super::canvas_workflow::MAX_INPUT
        || body.trim().is_empty()
        || body.len() > super::canvas_workflow::MAX_INPUT
        || title.chars().any(char::is_control)
        || body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("Workflow text exceeds the local export limit.".into());
    }
    let bytes = match output {
        Action::Markdown => format!("# {title}\n\n{body}").into_bytes(),
        Action::Word => vestra_core::docx_bytes(title, body)?,
        Action::Pptx => super::bot_pptx::workflow_text_pptx(title, body)?,
        Action::Excel => excel_bytes(body)?,
        _ => return Err("Unsupported workflow export.".into()),
    };
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err("Workflow output exceeds the local export limit.".into());
    }
    Ok(bytes)
}

const TABLE_RULE:&str="Excel exports require a rectangular table with 1–16 unique text headers and 1–100 rows. Use literal text or signed whole integers of at most 15 digits only. No formula-like text, decimals, blank headers, control characters, workbook links, or unknown fields. Nothing created.";
#[derive(Deserialize)]
#[serde(untagged)]
enum TableCell { Text(String), Integer(i64) }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table { headers: Vec<String>, rows: Vec<Vec<TableCell>> }
fn literal(s:&str)->bool{
    s.len()<=2048
        && !s.chars().any(|c|c.is_control()||matches!(c,'\u{fffe}'|'\u{ffff}'|'\u{2028}'|'\u{2029}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !s.trim_start().starts_with(['=','+','-','@'])
        && !s.to_ascii_lowercase().contains("_x")
}
fn table(body:&str)->Result<Table,String>{
    if body.len()>super::canvas_workflow::MAX_INPUT{return Err(TABLE_RULE.into());}
    let t:Table=serde_json::from_str(body).map_err(|_|TABLE_RULE.to_owned())?;
    let mut names=std::collections::BTreeSet::new();
    if t.headers.is_empty()||t.headers.len()>16||t.rows.is_empty()||t.rows.len()>100||
       t.headers.iter().any(|s|s.trim().is_empty()||!literal(s)||!names.insert(s.trim().to_lowercase()))||
       t.rows.iter().any(|row|row.len()!=t.headers.len()||row.iter().any(|c|match c{
           TableCell::Text(s)=>!literal(s),TableCell::Integer(n)=>n.unsigned_abs()>999_999_999_999_999
       }))
    {return Err(TABLE_RULE.into());}
    Ok(t)
}
pub(super) fn excel_preview(body:&str)->Result<String,String>{
    let t=table(body)?;
    let mut out=String::new();
    for (i,h) in t.headers.iter().enumerate(){out.push_str(&format!("Column {}: {}\n",i+1,serde_json::to_string(h).map_err(error)?));}
    for (i,row) in t.rows.iter().enumerate(){
        out.push_str(&format!("Row {}: ",i+1));
        for (j,c) in row.iter().enumerate(){
            if j>0{out.push_str(" | ");}
            match c{TableCell::Text(s)=>out.push_str(&serde_json::to_string(s).map_err(error)?),TableCell::Integer(n)=>out.push_str(&n.to_string())}
        }
        out.push('\n');
    }
    Ok(out)
}
fn xml_literal(s:&str)->String{
    s.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;")
}
fn excel_bytes(body:&str)->Result<Vec<u8>,String>{
    use std::fmt::Write as _;
    let t=table(body)?;
    let mut sheet=String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#);
    fn cell(out:&mut String,col:usize,row:usize,value:&TableCell)->Result<(),String>{
        use std::fmt::Write as _;
        let at=format!("{}{row}",char::from(b'A'+col as u8));
        match value{
          TableCell::Text(s)=>write!(out,r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,xml_literal(s)).map_err(error),
          TableCell::Integer(n)=>write!(out,r#"<c r="{at}" t="n"><v>{n}</v></c>"#).map_err(error),
        }
    }
    sheet.push_str(r#"<row r="1">"#);
    for (i,h) in t.headers.into_iter().enumerate(){cell(&mut sheet,i,1,&TableCell::Text(h))?;}
    sheet.push_str("</row>");
    for (i,row) in t.rows.into_iter().enumerate(){
        let row_number=i+2;
        write!(&mut sheet,r#"<row r="{row_number}">"#).map_err(error)?;
        for(j,c)in row.iter().enumerate(){cell(&mut sheet,j,row_number,c)?;}
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    // A new fixed-shape OOXML worksheet. No source workbook, macros, formula,
    // external relationship, metadata timestamp or data inference.
    let parts=[
        ("[Content_Types].xml",r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#),
        ("_rels/.rels",r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ("xl/workbook.xml",r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Draft (unverified)" sheetId="1" r:id="rId1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels",r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#),
        ("xl/worksheets/sheet1.xml",sheet.as_str()),
    ];
    let mut zip=zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).last_modified_time(zip::DateTime::default());
    for(name,xml)in parts{zip.start_file(name,opts).map_err(error)?;zip.write_all(xml.as_bytes()).map_err(error)?;}
    Ok(zip.finish().map_err(error)?.into_inner())
}

fn linked(m: &fs::Metadata) -> bool {
    if m.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity(u64, u64);
fn identity(f: &File, file: bool) -> Result<Identity, String> {
    let m = f.metadata().map_err(error)?;
    if linked(&m) || if file { !m.is_file() } else { !m.is_dir() } {
        return Err("Workflow output is linked or unavailable.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(f.as_raw_handle().cast(), &mut info) } == 0
            || (file && info.nNumberOfLinks != 1)
        {
            return Err("Workflow output identity unavailable.".into());
        }
        Ok(Identity(
            info.dwVolumeSerialNumber as u64,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        ))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if file && m.nlink() != 1 {
            return Err("Workflow output hardlink denied.".into());
        }
        Ok(Identity(m.dev(), m.ino()))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = f;
        Err("Workflow file publication unavailable on this platform.".into())
    }
}
fn pin(path: &Path, file: bool) -> Result<(File, Identity), String> {
    let m = fs::symlink_metadata(path).map_err(error)?;
    if linked(&m) || if file { !m.is_file() } else { !m.is_dir() } {
        return Err("Workflow output is linked or unavailable.".into());
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Do not allow replacement/rename while verifying the exact directory
        // or output. Directories still allow new local children.
        opts.share_mode(if file { 1 } else { 1 | 2 })
            .custom_flags(0x0020_0000 | if file { 0 } else { 0x0200_0000 });
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | if file { 0 } else { libc::O_DIRECTORY });
    }
    let handle = opts.open(path).map_err(error)?;
    let id = identity(&handle, file)?;
    Ok((handle, id))
}
fn absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("The exact reviewed output name is already occupied; nothing overwritten.".into()),
    }
}
struct Folder {
    root: PathBuf,
    path: PathBuf,
    root_id: Identity,
    folder_id: Identity,
    _root: File,
    dir: File,
}
impl Folder {
    fn new(root: &Path) -> Result<Self, String> {
        let canonical = root.canonicalize().map_err(error)?;
        if canonical != root {
            return Err("Workflow workspace root changed.".into());
        }
        let (root_guard, root_id) = pin(&canonical, false)?;
        let path = canonical.join("Exports");
        if path.canonicalize().map_err(error)? != path {
            return Err("Managed Exports is linked or unavailable.".into());
        }
        #[cfg(target_os = "linux")]
        let io_path = {
            use std::os::fd::AsRawFd;
            PathBuf::from(format!("/proc/self/fd/{}/Exports", root_guard.as_raw_fd()))
        };
        #[cfg(not(target_os = "linux"))]
        let io_path = path.clone();
        let (dir, folder_id) = pin(&io_path, false)?;
        let folder = Self {
            root: canonical,
            path,
            root_id,
            folder_id,
            _root: root_guard,
            dir,
        };
        folder.check()?;
        Ok(folder)
    }
    fn check(&self) -> Result<(), String> {
        if self.root.canonicalize().map_err(error)? != self.root
            || self.path.canonicalize().map_err(error)? != self.path
        {
            return Err("Managed Exports changed.".into());
        }
        if pin(&self.root, false)?.1 != self.root_id || pin(&self.path, false)?.1 != self.folder_id
        {
            return Err("Managed Exports identity changed.".into());
        }
        Ok(())
    }
    fn io_path(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            PathBuf::from(format!("/proc/self/fd/{}", self.dir.as_raw_fd()))
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.path.clone()
        }
    }
}
pub(super) fn prepare(
    root: &Path,
    run: i64,
    node: u32,
    title: &str,
    body: &str,
    output: Action,
) -> Result<FileSpec, String> {
    let folder = Folder::new(root)?;
    let name = filename(run, node, title, output)?;
    absent(&folder.io_path().join(&name))?;
    Ok(FileSpec {
        name,
        output,
        source_sha256: sha(body.as_bytes()),
        expected_sha256: sha(&bytes(output, title, body)?),
    })
}
pub(super) fn validate(
    spec: &FileSpec,
    run: i64,
    node: u32,
    title: &str,
    body: &str,
    output: Action,
) -> Result<Vec<u8>, String> {
    let exact = bytes(output, title, body)?;
    if spec.output != output
        || spec.name != filename(run, node, title, output)?
        || spec.source_sha256 != sha(body.as_bytes())
        || spec.expected_sha256 != sha(&exact)
    {
        return Err("Exact reviewed workflow file changed.".into());
    }
    Ok(exact)
}
fn digest_file(mut f: &File) -> Result<String, String> {
    if f.metadata().map_err(error)?.len() > LIMIT as u64 {
        return Err("Workflow output exceeds the local verification limit.".into());
    }
    let mut data = Vec::new();
    f.take(LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(error)?;
    if data.len() > LIMIT {
        return Err("Workflow output exceeds the local verification limit.".into());
    }
    Ok(sha(&data))
}
pub(super) struct PublishFailure {
    pub may_exist: bool,
    pub message: String,
}
impl PublishFailure {
    fn before(message: impl Into<String>) -> Self {
        Self {
            may_exist: false,
            message: message.into(),
        }
    }
    fn uncertain(message: impl Into<String>) -> Self {
        Self {
            may_exist: true,
            message: message.into(),
        }
    }
}
/// Pins the actual verified file identity through the receipt transaction.
pub(super) struct Published {
    folder: Folder,
    _file: File,
    id: Identity,
    name: String,
    sha256: String,
}
impl Published {
    pub(super) fn verify(&self, root: &Path, spec: &FileSpec) -> Result<(), String> {
        if self.folder.root != root || self.name != spec.name || self.sha256 != spec.expected_sha256
        {
            return Err("Workflow publication identity changed.".into());
        }
        self.folder.check()?;
        let (f, id) = pin(&self.folder.io_path().join(&self.name), true)?;
        if id != self.id || digest_file(&f)? != self.sha256 {
            return Err("Workflow output changed before receipt.".into());
        }
        Ok(())
    }
    pub(super) fn output_sha256(&self) -> &str {
        &self.sha256
    }
}
pub(super) fn publish(
    root: &Path,
    run: i64,
    node: u32,
    title: &str,
    body: &str,
    output: Action,
    spec: &FileSpec,
) -> Result<Published, PublishFailure> {
    let data = validate(spec, run, node, title, body, output).map_err(PublishFailure::before)?;
    let folder = Folder::new(root).map_err(PublishFailure::before)?;
    let path = folder.io_path().join(&spec.name);
    absent(&path).map_err(PublishFailure::before)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder.io_path())
        .map_err(|e| PublishFailure::before(error(e)))?;
    temp.write_all(&data)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| PublishFailure::before(error(e)))?;
    folder.check().map_err(PublishFailure::before)?;
    absent(&path).map_err(PublishFailure::before)?;
    let file = match temp.persist_noclobber(&path) {
        Ok(f) => f,
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(PublishFailure::before(
                "The reviewed destination became occupied.",
            ));
        }
        Err(e) => return Err(PublishFailure::uncertain(error(e.error))),
    };
    let id = identity(&file, true).map_err(PublishFailure::uncertain)?;
    drop(file);
    let (pin_file, pin_id) = pin(&path, true).map_err(PublishFailure::uncertain)?;
    if id != pin_id {
        return Err(PublishFailure::uncertain(
            "Published workflow file identity changed.",
        ));
    }
    let actual = digest_file(&pin_file).map_err(PublishFailure::uncertain)?;
    let result = Published {
        folder,
        _file: pin_file,
        id,
        name: spec.name.clone(),
        sha256: actual,
    };
    result
        .verify(root, spec)
        .map_err(PublishFailure::uncertain)?;
    Ok(result)
}

/// Reopen only the exact managed workflow output, not any arbitrary file from
/// a receipt string. Refuse replaced/linked bytes before returning a preview.
pub(super) fn read_verified(root: &Path, spec: &FileSpec) -> Result<(PathBuf, Vec<u8>), String> {
    let ext = match spec.output {
        Action::Word => "docx",
        Action::Markdown => "md",
        Action::Pptx => "pptx",
        Action::Excel => "xlsx",
        _ => return Err("Unsupported workflow file.".into()),
    };
    if spec.name.is_empty()
        || spec.name.len() > 110
        || !spec.name.starts_with("workflow-")
        || !spec
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        || Path::new(&spec.name).extension().and_then(|x| x.to_str()) != Some(ext)
    {
        return Err("Invalid managed workflow filename.".into());
    }
    let folder = Folder::new(root)?;
    let (mut file, _) = pin(&folder.io_path().join(&spec.name), true)?;
    if file.metadata().map_err(error)?.len() > LIMIT as u64 {
        return Err("Workflow output too large.".into());
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() > LIMIT || sha(&bytes) != spec.expected_sha256 {
        return Err("Workflow output changed since its committed receipt.".into());
    }
    folder.check()?;
    Ok((folder.path.join(&spec.name), bytes))
}
