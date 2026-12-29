//! Ways of working a bot learned from the user: one owner, one scope, numbered versions and at
//! most one version in force.

use super::{Fleet, err};
use crate::i18n::t;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

/// What the user approves. The app adds the owner, scope, origin and version itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Procedure {
    pub name: String,
    pub purpose: String,
    pub triggers: Vec<String>,
    pub steps: Vec<String>,
    #[serde(default)]
    pub limits: Vec<String>,
    #[serde(default)]
    pub stops: Vec<String>,
}

/// Where a version came from, as a reference only; the text of the turn is not copied.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub chat: Option<i64>,
    /// The answer a model proposed it in; `None` when the user wrote it.
    pub turn: Option<usize>,
    /// Written by the user instead of drafted by a model.
    pub manual: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub number: i64,
    pub body: Procedure,
    pub origin: Origin,
    pub approved: bool,
    /// The version in force when this one was written.
    pub base: Option<i64>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub id: i64,
    pub bot: i64,
    /// `None` applies to all of the bot's work.
    pub project: Option<i64>,
    pub paused: bool,
    pub active: Option<i64>,
    pub versions: Vec<Version>,
}

impl Skill {
    pub fn version(&self, number: i64) -> Option<&Version> {
        self.versions.iter().find(|v| v.number == number)
    }

    pub fn in_force(&self) -> Option<&Version> {
        self.active
            .filter(|_| !self.paused)
            .and_then(|number| self.version(number))
    }
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_skills (
            id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
            project INTEGER, active INTEGER, paused INTEGER NOT NULL DEFAULT 0,
            next INTEGER NOT NULL DEFAULT 1
         );
         CREATE INDEX IF NOT EXISTS bot_skill_owner ON bot_skills(bot);
         CREATE TABLE IF NOT EXISTS bot_skill_versions (
            skill INTEGER NOT NULL REFERENCES bot_skills(id), version INTEGER NOT NULL,
            body TEXT NOT NULL, origin TEXT NOT NULL, approved INTEGER NOT NULL DEFAULT 0,
            base INTEGER, at INTEGER NOT NULL, PRIMARY KEY(skill,version)
         );
         CREATE TABLE IF NOT EXISTS bot_skill_rejections (
            bot INTEGER NOT NULL REFERENCES bots(id), project INTEGER NOT NULL,
            body TEXT NOT NULL, PRIMARY KEY(bot,project,body)
         );",
    )
    .map_err(err)
}

fn read(db: &Connection, bot: i64) -> Result<Vec<Skill>, String> {
    let mut skills = db
        .prepare("SELECT id,project,active,paused FROM bot_skills WHERE bot=? ORDER BY id")
        .map_err(err)?
        .query_map([bot], |r| {
            Ok(Skill {
                id: r.get(0)?,
                bot,
                project: r.get(1)?,
                active: r.get(2)?,
                paused: r.get(3)?,
                versions: Vec::new(),
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(err)?;
    let mut statement = db
        .prepare("SELECT version,body,origin,approved,base,at FROM bot_skill_versions WHERE skill=? ORDER BY version")
        .map_err(err)?;
    for skill in &mut skills {
        let rows = statement
            .query_map([skill.id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
        for (number, body, origin, approved, base, at) in rows {
            skill.versions.push(Version {
                number,
                body: serde_json::from_str(&body).map_err(err)?,
                origin: serde_json::from_str(&origin).map_err(err)?,
                approved,
                base,
                at,
            });
        }
    }
    Ok(skills)
}

/// The skill, if this live bot owns it.
fn owned(db: &Connection, bot: i64, id: i64) -> Result<Skill, String> {
    live(db, bot)?;
    read(db, bot)?
        .into_iter()
        .find(|skill| skill.id == id)
        .ok_or_else(|| t("Skill not found").into())
}

/// The project a live bot is limited to.
fn live(db: &Connection, bot: i64) -> Result<Option<i64>, String> {
    db.query_row(
        "SELECT project FROM bots WHERE id=? AND archived=0",
        [bot],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| t("Bot not found").into())
}

fn write_version(
    db: &Connection,
    skill: i64,
    number: i64,
    body: &Procedure,
    origin: &Origin,
    base: Option<i64>,
) -> Result<(), String> {
    db.execute(
        "INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?1,?2,?3,?4,1,?5,unixepoch())",
        params![
            skill,
            number,
            serde_json::to_string(body).map_err(err)?,
            serde_json::to_string(origin).map_err(err)?,
            base
        ],
    )
    .map_err(err)?;
    Ok(())
}

impl Fleet {
    pub fn skills(&self, db: &Connection, bot: i64) -> Result<Vec<Skill>, String> {
        read(db, bot)
    }

    /// Versions in force that may be used for this bot's work in `project`.
    pub fn usable_skills(
        &self,
        db: &Connection,
        bot: i64,
        project: Option<i64>,
    ) -> Result<Vec<Skill>, String> {
        let limit = live(db, bot)?;
        if limit.is_some() && limit != project {
            return Ok(Vec::new());
        }
        let mut skills = read(db, bot)?;
        skills.retain(|skill| {
            skill.in_force().is_some() && (skill.project.is_none() || skill.project == project)
        });
        Ok(skills)
    }

    /// Keeps a way of working, in force from now on.
    pub fn add_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        project: Option<i64>,
        body: &Procedure,
        origin: &Origin,
    ) -> Result<i64, String> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        live(&tx, bot)?;
        tx.execute("INSERT INTO bot_skills(bot,project,active,next) VALUES(?1,?2,1,2)", params![bot, project]).map_err(err)?;
        let id = tx.last_insert_rowid();
        write_version(&tx, id, 1, body, origin, None)?;
        tx.commit().map_err(err)?;
        Ok(id)
    }

    /// Adds a version and puts it in force. The older ones stay to go back to.
    pub fn revise_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        body: &Procedure,
        origin: &Origin,
    ) -> Result<i64, String> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let held = owned(&tx, bot, id)?;
        let number: i64 = tx.query_row("SELECT next FROM bot_skills WHERE id=?", [id], |r| r.get(0)).map_err(err)?;
        write_version(&tx, id, number, body, origin, held.active)?;
        tx.execute("UPDATE bot_skills SET active=?1,next=?1+1 WHERE id=?2", [number, id]).map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(number)
    }

    /// Better words for a version that was just made. `false` when it changed meanwhile.
    pub fn reword_skill(&mut self, db: &mut Connection, id: i64, from: &Procedure, to: &Procedure) -> Result<bool, String> {
        let [from, to] = [from, to].map(|body| serde_json::to_string(body).map_err(err));
        let done = db
            .execute(
                "UPDATE bot_skill_versions SET body=?1 WHERE skill=?2 AND version=1 AND body=?3
                    AND (SELECT active=1 AND next=2 FROM bot_skills WHERE id=?2)",
                params![to?, id, from?],
            )
            .map_err(err)?;
        Ok(done == 1)
    }

    /// Puts an approved version in force, or none, which forgets the way of working.
    pub fn use_version(&mut self, db: &mut Connection, bot: i64, id: i64, number: Option<i64>) -> Result<(), String> {
        let held = owned(db, bot, id)?;
        if number.is_some_and(|number| !held.version(number).is_some_and(|version| version.approved)) {
            return Err(t("Skill not found").into());
        }
        db.execute("UPDATE bot_skills SET active=?1 WHERE id=?2", params![number, id]).map_err(err)?;
        Ok(())
    }

    pub fn pause_skill(&mut self, db: &mut Connection, bot: i64, id: i64, paused: bool) -> Result<(), String> {
        owned(db, bot, id)?;
        db.execute("UPDATE bot_skills SET paused=?1 WHERE id=?2", params![paused, id]).map_err(err)?;
        Ok(())
    }

    pub fn delete_skill(&mut self, db: &mut Connection, bot: i64, id: i64) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        owned(&tx, bot, id)?;
        tx.execute("DELETE FROM bot_skill_versions WHERE skill=?", [id])
            .map_err(err)?;
        tx.execute("DELETE FROM bot_skills WHERE id=?", [id])
            .map_err(err)?;
        tx.commit().map_err(err)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn start() -> (Connection, Fleet, i64) {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        db.execute_batch(
            "INSERT INTO projects(id,name,created_at,updated_at) VALUES(1,'Same',0,0),(2,'Same',0,0)",
        )
        .unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        let bot = fleet.add(&mut db, "Notes".into(), String::new()).unwrap();
        (db, fleet, bot)
    }

    /// Writes a skill as 0.8.41 stored it: a first version and, when `approved`, in force.
    pub fn stored(db: &Connection, bot: i64, project: Option<i64>, step: &str, approved: bool) -> i64 {
        db.execute(
            "INSERT INTO bot_skills(bot,project,active,next) VALUES(?1,?2,?3,2)",
            params![bot, project, approved.then_some(1)],
        )
        .unwrap();
        let id = db.last_insert_rowid();
        let body = serde_json::json!({
            "name": "Meeting summary", "purpose": "Keep summaries consistent",
            "triggers": ["summarize a meeting"], "steps": [step], "limits": [],
            "stops": ["The notes are empty"],
        });
        db.execute(
            "INSERT INTO bot_skill_versions(skill,version,body,origin,approved,base,at) VALUES(?1,1,?2,?3,?4,NULL,0)",
            params![id, body.to_string(), r#"{"chat":4,"turn":1,"manual":false}"#, approved],
        )
        .unwrap();
        id
    }

    #[test]
    fn a_skill_is_used_only_while_it_is_approved_and_not_paused() {
        let (mut db, mut fleet, bot) = start();
        stored(&db, bot, None, "Tasks first", false);
        let id = stored(&db, bot, None, "Decisions first", true);
        let used = |fleet: &Fleet, db: &Connection| -> Vec<i64> {
            fleet.usable_skills(db, bot, None).unwrap().iter().map(|skill| skill.id).collect()
        };
        assert_eq!(used(&fleet, &db), [id]);
        let skill = &fleet.usable_skills(&db, bot, None).unwrap()[0];
        assert_eq!(skill.in_force().unwrap().body.steps, ["Decisions first"]);
        db.execute("UPDATE bot_skills SET paused=1 WHERE id=?", [id]).unwrap();
        assert!(used(&fleet, &db).is_empty());
        assert_eq!(fleet.skills(&db, bot).unwrap().len(), 2);

        fleet.delete_skill(&mut db, bot, id).unwrap();
        let fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.skills(&db, bot).unwrap().len(), 1);
        let left: i64 = db
            .query_row("SELECT COUNT(*) FROM bot_skill_versions WHERE skill=?", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn skills_stay_with_their_bot_and_project() {
        let (mut db, mut fleet, bot) = start();
        let limited = fleet
            .add_scoped(&mut db, "Limited".into(), String::new(), Some(1))
            .unwrap();
        for project in [None, Some(1), Some(2)] {
            let id = stored(&db, bot, project, "Decisions first", true);
            assert!(fleet.delete_skill(&mut db, limited, id).is_err());
        }
        let scopes = |fleet: &Fleet, db: &Connection, bot, project| -> Vec<Option<i64>> {
            let skills = fleet.usable_skills(db, bot, project).unwrap();
            skills.iter().map(|s| s.project).collect()
        };
        assert_eq!(scopes(&fleet, &db, bot, None), [None]);
        assert_eq!(scopes(&fleet, &db, bot, Some(1)), [None, Some(1)]);
        assert!(scopes(&fleet, &db, 0, Some(1)).is_empty());
        assert!(scopes(&fleet, &db, limited, Some(1)).is_empty());
        assert!(scopes(&fleet, &db, limited, None).is_empty());
        fleet.delete_bot(&mut db, bot).unwrap();
        assert!(fleet.usable_skills(&db, bot, None).is_err());
        let left: i64 = db.query_row("SELECT COUNT(*) FROM bot_skill_versions", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn versions_are_added_and_older_ones_can_come_back() {
        let (mut db, mut fleet, bot) = start();
        let body = |step: &str| Procedure {
            name: "Queries".into(),
            triggers: vec!["last balance".into()],
            steps: vec![step.into()],
            ..Procedure::default()
        };
        let mine = Origin { manual: true, ..Origin::default() };
        let id = fleet.add_skill(&mut db, bot, None, &body("One"), &mine).unwrap();
        assert!(fleet.reword_skill(&mut db, id, &body("One"), &body("One line")).unwrap());
        assert!(!fleet.reword_skill(&mut db, id, &body("One"), &body("Late")).unwrap(), "the words are not the ones it knew");
        assert_eq!(fleet.revise_skill(&mut db, bot, id, &body("Two"), &mine).unwrap(), 2);
        assert!(!fleet.reword_skill(&mut db, id, &body("One line"), &body("Late")).unwrap(), "it moved on");
        let step = |fleet: &Fleet, db: &Connection| {
            let skills = fleet.usable_skills(db, bot, None).unwrap();
            skills.first().and_then(|skill| skill.in_force()).map(|version| version.body.steps[0].clone())
        };
        assert_eq!(step(&fleet, &db).as_deref(), Some("Two"));
        fleet.use_version(&mut db, bot, id, Some(1)).unwrap();
        assert_eq!(step(&fleet, &db).as_deref(), Some("One line"));
        assert_eq!(fleet.revise_skill(&mut db, bot, id, &body("Three"), &mine).unwrap(), 3);
        let base = fleet.skills(&db, bot).unwrap()[0].version(3).unwrap().base;
        assert_eq!(base, Some(1));
        assert!(fleet.use_version(&mut db, bot, id, Some(9)).is_err());
        assert!(fleet.use_version(&mut db, 0, id, Some(1)).is_err(), "another bot has no say");
        fleet.pause_skill(&mut db, bot, id, true).unwrap();
        assert_eq!(step(&fleet, &db), None);
        fleet.pause_skill(&mut db, bot, id, false).unwrap();
        fleet.use_version(&mut db, bot, id, None).unwrap();
        assert_eq!(step(&fleet, &db), None);
        // One that was never approved cannot be put in force.
        let waiting = stored(&db, bot, None, "Tasks first", false);
        assert!(fleet.use_version(&mut db, bot, waiting, Some(1)).is_err());
    }
}
