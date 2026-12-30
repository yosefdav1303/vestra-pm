//! Exact user-authored declaration consent. No declaration grants any host capability.
//! Only one metadata token on a previously approved procedure can be proposed here.
use super::{err,skill_files};
use rusqlite::{Connection,OptionalExtension,params};

const STALE:&str="This sensitive skill declaration changed. Review the current version again.";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Permission{Send,Command,Delete}
impl Permission{
    pub fn parse(s:&str)->Option<Self>{match s{"send"=>Some(Self::Send),"command"=>Some(Self::Command),"delete"=>Some(Self::Delete),_=>None}}
    pub fn word(self)->&'static str{match self{Self::Send=>"send",Self::Command=>"command",Self::Delete=>"delete"}}
    pub fn label(self)->&'static str{match self{Self::Send=>"Send messages",Self::Command=>"Run commands",Self::Delete=>"Delete files"}}
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Candidate{
    pub id:i64,pub bot:i64,pub skill:i64,pub base:i64,pub base_digest:String,
    pub raw:String,pub digest:String,pub permission:Permission,pub state:String,pub at:i64,
}
pub(super) fn migrate(db:&Connection)->Result<(),String>{
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_skill_permission_candidates(
        id INTEGER PRIMARY KEY AUTOINCREMENT,bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
        skill INTEGER NOT NULL REFERENCES bot_skills(id) ON DELETE CASCADE,
        base INTEGER NOT NULL,base_digest TEXT NOT NULL,raw TEXT NOT NULL,digest TEXT NOT NULL,
        permission TEXT NOT NULL CHECK(permission IN('send','command','delete')),
        state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN('pending','accepted','consumed','rejected','stale')),created INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bot_skill_permission_claims(
        skill INTEGER PRIMARY KEY REFERENCES bot_skills(id) ON DELETE CASCADE,
        candidate INTEGER NOT NULL UNIQUE REFERENCES bot_skill_permission_candidates(id) ON DELETE CASCADE,
        digest TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bot_skill_permission_versions(
        skill INTEGER NOT NULL REFERENCES bot_skills(id) ON DELETE CASCADE,version INTEGER NOT NULL,
        candidate INTEGER NOT NULL UNIQUE REFERENCES bot_skill_permission_candidates(id) ON DELETE CASCADE,
        digest TEXT NOT NULL,permission TEXT NOT NULL,PRIMARY KEY(skill,version)
    );
    CREATE TRIGGER IF NOT EXISTS bot_skill_permission_active_changed AFTER UPDATE OF active,paused ON bot_skills
    WHEN OLD.active IS NOT NEW.active OR OLD.paused IS NOT NEW.paused
    BEGIN UPDATE bot_skill_permission_candidates SET state='stale' WHERE skill=OLD.id AND bot=OLD.bot AND state IN('pending','accepted'); END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_permission_body_changed AFTER UPDATE OF body ON bot_skill_versions
    WHEN OLD.body IS NOT NEW.body
    BEGIN UPDATE bot_skill_permission_candidates SET state='stale' WHERE skill=OLD.skill AND base=OLD.version AND state IN('pending','accepted'); END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_permission_head_changed AFTER UPDATE OF current_digest ON bot_skill_file_heads
    WHEN OLD.current_digest IS NOT NEW.current_digest
    BEGIN UPDATE bot_skill_permission_candidates SET state='stale' WHERE skill=OLD.skill AND bot=OLD.bot AND state IN('pending','accepted'); END;").map_err(err)
}
fn row(r:&rusqlite::Row<'_>)->rusqlite::Result<(i64,i64,i64,i64,String,String,String,String,String,i64)>{
    Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?))
}
fn candidate((id,bot,skill,base,base_digest,raw,digest,word,state,at):(i64,i64,i64,i64,String,String,String,String,String,i64))->Result<Candidate,String>{
    let permission=Permission::parse(&word).ok_or(STALE)?;
    if skill_files::digest(&raw)!=digest||base_digest.len()!=64{return Err(STALE.into())}
    Ok(Candidate{id,bot,skill,base,base_digest,raw,digest,permission,state,at})
}
const FIELDS:&str="id,bot,skill,base,base_digest,raw,digest,permission,state,created";
pub(super) fn get(db:&Connection,bot:i64,id:i64)->Result<Candidate,String>{
    let sql=format!("SELECT {FIELDS} FROM bot_skill_permission_candidates WHERE bot=?1 AND id=?2");
    let raw=db.query_row(&sql,params![bot,id],row).optional().map_err(err)?.ok_or(STALE)?;
    candidate(raw)
}
pub(super) fn stage(db:&Connection,bot:i64,skill:i64,base:i64,base_digest:&str,raw:&str,permission:Permission)->Result<i64,String>{
    let digest=skill_files::digest(raw);
    if let Some(id)=db.query_row("SELECT id FROM bot_skill_permission_candidates WHERE bot=?1 AND skill=?2 AND base=?3 AND base_digest=?4 AND digest=?5 AND state='pending'",params![bot,skill,base,base_digest,digest],|r|r.get::<_,i64>(0)).optional().map_err(err)?{
        return Ok(id)
    }
    db.execute("UPDATE bot_skill_permission_candidates SET state='stale' WHERE bot=?1 AND skill=?2 AND state='pending'",params![bot,skill]).map_err(err)?;
    db.execute("INSERT INTO bot_skill_permission_candidates(bot,skill,base,base_digest,raw,digest,permission,created) VALUES(?1,?2,?3,?4,?5,?6,?7,unixepoch())",
        params![bot,skill,base,base_digest,raw,digest,permission.word()]).map_err(err)?;
    Ok(db.last_insert_rowid())
}
pub(super) fn claim(db:&Connection,c:&Candidate)->Result<(),String>{
    if get(db,c.bot,c.id)?!=*c||c.state!="pending"{return Err(STALE.into())}
    db.execute("INSERT INTO bot_skill_permission_claims(skill,candidate,digest) VALUES(?1,?2,?3)",params![c.skill,c.id,c.digest]).map_err(err)?;
    if db.execute("UPDATE bot_skill_permission_candidates SET state='accepted' WHERE id=?1 AND bot=?2 AND state='pending' AND digest=?3",params![c.id,c.bot,c.digest]).map_err(err)?!=1{return Err(STALE.into())}
    Ok(())
}
pub(super) fn claimed(db:&Connection,bot:i64,skill:i64,digest:&str)->Result<Option<Candidate>,String>{
    let found:Option<(i64,String)>=db.query_row("SELECT candidate,digest FROM bot_skill_permission_claims WHERE skill=?",[skill],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
    let Some((id,expected))=found else{return Ok(None)};
    let c=get(db,bot,id)?;
    if expected!=digest||c.digest!=digest||c.skill!=skill||c.state!="accepted"{return Err(STALE.into())}
    Ok(Some(c))
}
pub(super) fn complete(db:&Connection,c:&Candidate,version:i64)->Result<(),String>{
    if claimed(db,c.bot,c.skill,&c.digest)?.as_ref()!=Some(c){return Err(STALE.into())}
    db.execute("INSERT INTO bot_skill_permission_versions(skill,version,candidate,digest,permission) VALUES(?1,?2,?3,?4,?5)",params![c.skill,version,c.id,c.digest,c.permission.word()]).map_err(err)?;
    if db.execute("UPDATE bot_skill_permission_candidates SET state='consumed' WHERE id=?1 AND state='accepted'",[c.id]).map_err(err)?!=1{return Err(STALE.into())}
    db.execute("DELETE FROM bot_skill_permission_claims WHERE skill=?1 AND candidate=?2",params![c.skill,c.id]).map_err(err)?;
    Ok(())
}
pub(super) fn cancel_claim(db:&Connection,c:&Candidate)->Result<(),String>{
    if claimed(db,c.bot,c.skill,&c.digest)?.as_ref()!=Some(c){return Err(STALE.into())}
    db.execute("DELETE FROM bot_skill_permission_claims WHERE skill=? AND candidate=?",params![c.skill,c.id]).map_err(err)?;
    db.execute("UPDATE bot_skill_permission_candidates SET state='pending' WHERE id=? AND state='accepted'",[c.id]).map_err(err)?;
    Ok(())
}
pub fn accepted(db:&Connection,bot:i64,skill:i64,version:i64,digest:&str)->Result<Option<Permission>,String>{
    let found:Option<(i64,String,String)>=db.query_row("SELECT candidate,digest,permission FROM bot_skill_permission_versions WHERE skill=?1 AND version=?2",params![skill,version],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
    let Some((id,expected,word))=found else{return Ok(None)};
    let c=get(db,bot,id)?;
    if expected!=digest||c.digest!=digest||c.skill!=skill||c.state!="consumed"||c.permission.word()!=word{return Err(STALE.into())}
    Ok(Some(c.permission))
}
pub fn reject(db:&Connection,bot:i64,id:i64,digest:&str)->Result<bool,String>{
    let c=get(db,bot,id)?;
    if c.digest!=digest||c.state!="pending"{return Ok(false)}
    let changed=db.execute("UPDATE bot_skill_permission_candidates SET state='rejected' WHERE id=?1 AND bot=?2 AND digest=?3 AND state='pending'",params![id,bot,digest]).map_err(err)?;
    Ok(changed==1)
}
pub struct Notice{pub candidate:Candidate,pub name:String}
pub fn waiting(db:&Connection)->Result<Vec<Notice>,String>{
    let sql=format!("SELECT c.{fields},b.name FROM bot_skill_permission_candidates c JOIN bot_skills s ON s.id=c.skill AND s.bot=c.bot AND s.active=c.base JOIN bot_skill_file_heads h ON h.skill=c.skill AND h.bot=c.bot AND h.current_digest=c.base_digest JOIN bots b ON b.id=c.bot WHERE c.state='pending' AND b.archived=0 ORDER BY c.created DESC,c.id DESC",fields=FIELDS.replace(',',",c."));
    let mut stmt=db.prepare(&sql).map_err(err)?;
    let rows=stmt.query_map([],|r|Ok((row(r)?,r.get::<_,String>(10)?))).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    rows.into_iter().map(|(c,name)|Ok(Notice{candidate:candidate(c)?,name})).collect()
}
