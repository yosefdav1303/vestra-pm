//! Durable identity of the *actual* local workspace connection, not a copied
//! setting or a raw path. Moving/copying/replacing a database cannot inherit
//! an old source link or an unconsumed creation authority.
use rusqlite::Connection;
use std::path::{Path,PathBuf};
use serde::Serialize;
use sha2::{Digest,Sha256};

pub(super) fn unavailable()->String{crate::i18n::t("Group workspace identity could not be verified. No creation or source link.").into()}
pub(super) fn hash<T:Serialize>(value:&T)->Option<String>{serde_json::to_vec(value).ok().map(|bytes|format!("{:x}",Sha256::digest(bytes)))}

#[cfg(windows)]
fn path_bytes(path:&Path)->Vec<u8>{
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()
}
#[cfg(unix)]
fn path_bytes(path:&Path)->Vec<u8>{
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}
#[cfg(not(any(unix,windows)))]
fn path_bytes(_path:&Path)->Vec<u8>{Vec::new()}

#[cfg(windows)]
fn physical(path:&Path,dir:bool)->Result<(u64,u64),String>{
    use std::os::windows::{fs::OpenOptionsExt,io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle,BY_HANDLE_FILE_INFORMATION,FILE_FLAG_BACKUP_SEMANTICS,
        FILE_SHARE_READ,FILE_SHARE_WRITE,FILE_SHARE_DELETE};
    let file=std::fs::OpenOptions::new().read(true)
        .share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE)
        .custom_flags(if dir{FILE_FLAG_BACKUP_SEMANTICS}else{0})
        .open(path).map_err(|_|unavailable())?;
    let mut data:BY_HANDLE_FILE_INFORMATION=unsafe{std::mem::zeroed()};
    if unsafe{GetFileInformationByHandle(file.as_raw_handle() as _,&mut data)}==0{return Err(unavailable())}
    let index=(u64::from(data.nFileIndexHigh)<<32)|u64::from(data.nFileIndexLow);
    if index==0{return Err(unavailable())}
    Ok((u64::from(data.dwVolumeSerialNumber),index))
}
#[cfg(unix)]
fn physical(path:&Path,_dir:bool)->Result<(u64,u64),String>{
    use std::os::unix::fs::MetadataExt;
    let meta=std::fs::metadata(path).map_err(|_|unavailable())?;
    if meta.ino()==0{return Err(unavailable())}
    Ok((meta.dev(),meta.ino()))
}
#[cfg(not(any(unix,windows)))]
fn physical(_path:&Path,_dir:bool)->Result<(u64,u64),String>{Err(unavailable())}

fn canonical(path:&Path)->Result<PathBuf,String>{std::fs::canonicalize(path).map_err(|_|unavailable())}
/// Bind canonical root and the exact SQLite file selected by the real store.
/// The expected DB path must not resolve through an alternate location.
pub(super) fn current(db:&Connection,root:&Path)->Result<String,String>{
    let root=canonical(root)?;
    if !root.is_dir(){return Err(unavailable())}
    let expected=vestra_core::database_path(&root);
    let actual=canonical(Path::new(db.path().ok_or_else(unavailable)?))?;
    if actual!=expected||canonical(&expected)?!=expected||!actual.is_file(){return Err(unavailable())}
    let root_path=path_bytes(&root);let db_path=path_bytes(&actual);
    if root_path.is_empty()||db_path.is_empty(){return Err(unavailable())}
    hash(&("vestra-group-root-v1",std::env::consts::OS,root_path,db_path,physical(&root,true)?,physical(&actual,false)?)).ok_or_else(unavailable)
}
pub(super) fn room_identity(root:&str,room:&super::model::Room)->Result<String,String>{
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|unavailable())?.as_nanos().to_string();
    hash(&("vestra-group-room-v1",root,&room.members,room.leader,room.next,std::process::id(),now)).ok_or_else(unavailable)
}
