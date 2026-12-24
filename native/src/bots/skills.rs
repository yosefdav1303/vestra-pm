//! Procedures a bot learned from its user: one owner, one scope, numbered versions and at
//! most one version in force. Nothing here runs a step or calls a model.

use super::{Fleet, err};
use crate::i18n::t;
use chrono::Local;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

const MAX_ITEMS: usize = 12;
const MAX_CHARS: usize = 400;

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
    pub stops: Vec<String>,
}

impl Procedure {
    /// Trims every field and refuses a procedure that is incomplete or oversized.
    pub fn checked(mut self) -> Result<Self, String> {
        for list in [
            &mut self.triggers,
            &mut self.steps,
            &mut self.limits,
            &mut self.stops,
        ] {
            for item in list.iter_mut() {
                *item = item.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            list.retain(|item| !item.is_empty());
        }
        for line in [&mut self.name, &mut self.purpose] {
            *line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        let lists = [&self.triggers, &self.steps, &self.limits, &self.stops];
        let complete = !self.name.is_empty()
            && !self.triggers.is_empty()
            && !self.steps.is_empty()
            && !self.stops.is_empty();
        let fits = self.name.chars().count() <= 80
            && self.purpose.chars().count() <= MAX_CHARS
            && lists.iter().all(|list| {
                list.len() <= MAX_ITEMS && list.iter().all(|i| i.chars().count() <= MAX_CHARS)
            });
        if complete && fits {
            Ok(self)
        } else {
            Err(t("This skill needs a name, a trigger, steps and a stop condition.").into())
        }
    }

    /// Equal for procedures that differ only in letter case.
    fn fingerprint(&self) -> Result<String, String> {
        Ok(serde_json::to_string(self).map_err(err)?.to_lowercase())
    }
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

    /// The versions waiting for the user's decision.
    pub fn waiting(&self) -> impl Iterator<Item = &Version> {
        self.versions.iter().filter(|v| !v.approved)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Proposed {
    /// This version waits for approval.
    Waiting { skill: i64, version: i64 },
    /// The bot already works this way.
    Known { skill: i64 },
    /// The user turned down this exact procedure before.
    Rejected,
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

fn expired() -> String {
    t("This proposal changed. Review the latest version.").into()
}

/// Adds a candidate to a skill, next to any still waiting. Numbers are never reused, so an
/// approval meant for a replaced candidate cannot land on its successor.
fn put(
    db: &Connection,
    skill: i64,
    base: Option<i64>,
    body: &Procedure,
    origin: &Origin,
) -> Result<i64, String> {
    let number: i64 = db
        .query_row(
            "UPDATE bot_skills SET next=next+1 WHERE id=? RETURNING next-1",
            [skill],
            |r| r.get(0),
        )
        .map_err(err)?;
    db.execute(
        "INSERT INTO bot_skill_versions(skill,version,body,origin,base,at) VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            skill,
            number,
            serde_json::to_string(body).map_err(err)?,
            serde_json::to_string(origin).map_err(err)?,
            base,
            Local::now().timestamp()
        ],
    )
    .map_err(err)?;
    Ok(number)
}

fn remove(db: &Connection, skill: i64, version: i64) -> Result<(), String> {
    db.execute(
        "DELETE FROM bot_skill_versions WHERE skill=?1 AND version=?2 AND approved=0",
        params![skill, version],
    )
    .map(|_| ())
    .map_err(err)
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

    /// Stores a proposal for review. It changes nothing the bot does until it is approved.
    pub fn propose_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        project: Option<i64>,
        body: Procedure,
        origin: Origin,
    ) -> Result<Proposed, String> {
        let body = body.checked()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let limit = live(&tx, bot)?;
        if limit.is_some() && limit != project {
            return Err(t("This bot works in one project only.").into());
        }
        if let Some(id) = project
            && !tx
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM projects WHERE id=?)",
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(err)?
        {
            return Err(t("This source is no longer available.").into());
        }
        let print = body.fingerprint()?;
        if origin.manual {
            // Writing it by hand takes an earlier rejection back.
            tx.execute(
                "DELETE FROM bot_skill_rejections WHERE bot=?1 AND project=?2 AND body=?3",
                params![bot, project.unwrap_or(0), print],
            )
            .map_err(err)?;
        }
        let turned_down: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM bot_skill_rejections WHERE bot=?1 AND project=?2 AND body=?3)",
                params![bot, project.unwrap_or(0), print],
                |r| r.get(0),
            )
            .map_err(err)?;
        if turned_down {
            return Ok(Proposed::Rejected);
        }
        let held = read(&tx, bot)?;
        let mut same = None;
        for skill in held.iter().filter(|s| s.project == project) {
            for version in &skill.versions {
                let equal = version.body.fingerprint()? == print;
                if equal && !version.approved {
                    return Ok(Proposed::Waiting {
                        skill: skill.id,
                        version: version.number,
                    });
                }
                if equal && skill.active == Some(version.number) {
                    return Ok(Proposed::Known { skill: skill.id });
                }
                if version.body.name.to_lowercase() == body.name.to_lowercase() {
                    same = Some((skill.id, skill.active));
                }
            }
        }
        let (skill, base) = match same {
            Some(found) => found,
            None => {
                tx.execute(
                    "INSERT INTO bot_skills(bot,project) VALUES(?1,?2)",
                    params![bot, project],
                )
                .map_err(err)?;
                (tx.last_insert_rowid(), None)
            }
        };
        let version = put(&tx, skill, base, &body, &origin)?;
        tx.commit().map_err(err)?;
        Ok(Proposed::Waiting { skill, version })
    }

    /// Drafts the next version from an edit of version `from`. A waiting version is replaced by
    /// its edit; an approved one stays, and stays in force until the draft is approved.
    pub fn edit_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        from: i64,
        body: Procedure,
    ) -> Result<i64, String> {
        let body = body.checked()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let skill = owned(&tx, bot, id)?;
        let edited = skill.version(from).ok_or_else(expired)?;
        let origin = Origin {
            manual: true,
            ..edited.origin.clone()
        };
        remove(&tx, id, from)?;
        let number = put(&tx, id, skill.active, &body, &origin)?;
        tx.commit().map_err(err)?;
        Ok(number)
    }

    /// Approving the version already in force again is not an error, so a double click is safe.
    /// Other waiting versions were written against the one it replaces, so they go.
    pub fn approve_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        version: i64,
    ) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let skill = owned(&tx, bot, id)?;
        if skill.active == Some(version) {
            return Ok(());
        }
        let base: Option<Option<i64>> = tx
            .query_row(
                "SELECT base FROM bot_skill_versions WHERE skill=?1 AND version=?2 AND approved=0",
                params![id, version],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if base != Some(skill.active) {
            return Err(expired());
        }
        tx.execute(
            "UPDATE bot_skill_versions SET approved=1 WHERE skill=?1 AND version=?2",
            params![id, version],
        )
        .map_err(err)?;
        for other in skill.waiting().filter(|v| v.number != version) {
            remove(&tx, id, other.number)?;
        }
        tx.execute(
            "UPDATE bot_skills SET active=?2,paused=0 WHERE id=?1",
            params![id, version],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    }

    /// Drops one waiting version. `remember` keeps the same procedure from being proposed again.
    pub fn drop_candidate(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        version: i64,
        remember: bool,
    ) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let skill = owned(&tx, bot, id)?;
        let Some(candidate) = skill.waiting().find(|v| v.number == version) else {
            return Err(expired());
        };
        if remember {
            tx.execute(
                "INSERT OR IGNORE INTO bot_skill_rejections(bot,project,body) VALUES(?1,?2,?3)",
                params![
                    bot,
                    skill.project.unwrap_or(0),
                    candidate.body.fingerprint()?
                ],
            )
            .map_err(err)?;
        }
        remove(&tx, id, version)?;
        if skill.versions.len() == 1 {
            tx.execute("DELETE FROM bot_skills WHERE id=?", [id])
                .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    pub fn pause_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        paused: bool,
    ) -> Result<(), String> {
        owned(db, bot, id)?;
        db.execute(
            "UPDATE bot_skills SET paused=?2 WHERE id=?1",
            params![id, paused],
        )
        .map(|_| ())
        .map_err(err)
    }

    /// Puts an earlier approved version back in force and keeps the others as history.
    pub fn restore_skill(
        &mut self,
        db: &mut Connection,
        bot: i64,
        id: i64,
        version: i64,
    ) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let skill = owned(&tx, bot, id)?;
        if !skill.version(version).is_some_and(|v| v.approved) {
            return Err(expired());
        }
        tx.execute(
            "UPDATE bot_skills SET active=?2,paused=0 WHERE id=?1",
            params![id, version],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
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
mod tests {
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

    fn summary(step: &str) -> Procedure {
        Procedure {
            name: "Meeting summary".into(),
            purpose: "Keep summaries consistent".into(),
            triggers: vec!["summarize a meeting".into()],
            steps: vec![step.into()],
            limits: Vec::new(),
            stops: vec!["The notes are empty".into()],
        }
    }

    fn waiting(proposed: Proposed) -> (i64, i64) {
        match proposed {
            Proposed::Waiting { skill, version } => (skill, version),
            other => panic!("{other:?}"),
        }
    }

    fn propose(
        db: &mut Connection,
        fleet: &mut Fleet,
        bot: i64,
        project: Option<i64>,
        step: &str,
    ) -> Proposed {
        fleet
            .propose_skill(db, bot, project, summary(step), Origin::default())
            .unwrap()
    }

    #[test]
    fn a_version_is_used_only_while_it_is_approved_and_in_force() {
        let (mut db, mut fleet, bot) = start();
        let (id, v1) = waiting(propose(&mut db, &mut fleet, bot, None, "Decisions first"));
        let used = |fleet: &Fleet, db: &Connection| -> Vec<i64> {
            fleet
                .usable_skills(db, bot, None)
                .unwrap()
                .iter()
                .map(|s| s.in_force().unwrap().number)
                .collect()
        };
        assert!(used(&fleet, &db).is_empty());
        fleet.approve_skill(&mut db, bot, id, v1).unwrap();
        fleet.approve_skill(&mut db, bot, id, v1).unwrap();
        assert_eq!(used(&fleet, &db), [v1]);
        assert_eq!(fleet.skills(&db, bot).unwrap()[0].versions.len(), 1);

        let dropped = fleet
            .edit_skill(&mut db, bot, id, v1, summary("Risks first"))
            .unwrap();
        fleet
            .drop_candidate(&mut db, bot, id, dropped, false)
            .unwrap();
        assert_eq!(used(&fleet, &db), [v1]);
        let v2 = fleet
            .edit_skill(&mut db, bot, id, v1, summary("Tasks first"))
            .unwrap();
        assert_ne!(v2, dropped);
        assert!(fleet.approve_skill(&mut db, bot, id, dropped).is_err());
        assert_eq!(used(&fleet, &db), [v1]);
        fleet.approve_skill(&mut db, bot, id, v2).unwrap();
        assert_eq!(used(&fleet, &db), [v2]);

        fleet.pause_skill(&mut db, bot, id, true).unwrap();
        assert!(used(&fleet, &db).is_empty());
        fleet.pause_skill(&mut db, bot, id, false).unwrap();
        fleet.restore_skill(&mut db, bot, id, v1).unwrap();
        assert_eq!(used(&fleet, &db), [v1]);
        assert_eq!(fleet.skills(&db, bot).unwrap()[0].versions.len(), 2);

        fleet.delete_skill(&mut db, bot, id).unwrap();
        let fleet = Fleet::load(&db).unwrap();
        assert!(fleet.skills(&db, bot).unwrap().is_empty());
        let left: i64 = db
            .query_row("SELECT COUNT(*) FROM bot_skill_versions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn an_approval_drafted_against_an_older_version_is_refused() {
        let (mut db, mut fleet, bot) = start();
        let (id, v1) = waiting(propose(&mut db, &mut fleet, bot, None, "Decisions first"));
        fleet.approve_skill(&mut db, bot, id, v1).unwrap();
        let v2 = fleet
            .edit_skill(&mut db, bot, id, v1, summary("Tasks first"))
            .unwrap();
        fleet.approve_skill(&mut db, bot, id, v2).unwrap();
        let v3 = fleet
            .edit_skill(&mut db, bot, id, v2, summary("Risks first"))
            .unwrap();
        fleet.restore_skill(&mut db, bot, id, v1).unwrap();
        assert!(fleet.approve_skill(&mut db, bot, id, v3).is_err());
        assert_eq!(fleet.skills(&db, bot).unwrap()[0].active, Some(v1));
    }

    #[test]
    fn a_waiting_draft_stays_until_the_user_decides() {
        let (mut db, mut fleet, bot) = start();
        let (id, v1) = waiting(propose(&mut db, &mut fleet, bot, None, "Decisions first"));
        let (_, other) = waiting(propose(&mut db, &mut fleet, bot, None, "Tasks first"));
        let drafts = |fleet: &Fleet, db: &Connection| -> Vec<i64> {
            let skills = fleet.skills(db, bot).unwrap();
            skills.iter().flat_map(Skill::waiting).map(|v| v.number).collect()
        };
        assert_eq!(drafts(&fleet, &db), [v1, other]);
        // An edit replaces only the draft that was edited.
        let edited = fleet
            .edit_skill(&mut db, bot, id, v1, summary("Risks first"))
            .unwrap();
        assert_eq!(drafts(&fleet, &db), [other, edited]);
        assert!(fleet.edit_skill(&mut db, bot, id, v1, summary("Late")).is_err());
        fleet.drop_candidate(&mut db, bot, id, other, false).unwrap();
        assert_eq!(drafts(&fleet, &db), [edited]);

        // Approving one settles the others, which were written against the older version.
        let (_, late) = waiting(propose(&mut db, &mut fleet, bot, None, "Dates first"));
        fleet.approve_skill(&mut db, bot, id, edited).unwrap();
        assert!(drafts(&fleet, &db).is_empty());
        assert!(fleet.approve_skill(&mut db, bot, id, late).is_err());
        let (_, next) = waiting(propose(&mut db, &mut fleet, bot, None, "Dates first"));
        let skill = &fleet.skills(&db, bot).unwrap()[0];
        assert_eq!((skill.active, skill.version(next).unwrap().base), (Some(edited), Some(edited)));
    }

    #[test]
    fn writing_a_rejected_skill_by_hand_takes_the_rejection_back() {
        let (mut db, mut fleet, bot) = start();
        let (id, v1) = waiting(propose(&mut db, &mut fleet, bot, None, "Decisions first"));
        fleet.drop_candidate(&mut db, bot, id, v1, true).unwrap();
        assert!(fleet.skills(&db, bot).unwrap().is_empty());
        let manual = Origin {
            manual: true,
            ..Origin::default()
        };
        waiting(
            fleet
                .propose_skill(&mut db, bot, None, summary("Decisions first"), manual)
                .unwrap(),
        );
    }

    #[test]
    fn repeats_do_not_add_skills_and_rejections_stay_rejected() {
        let (mut db, mut fleet, bot) = start();
        let first = propose(&mut db, &mut fleet, bot, None, "Decisions first");
        assert_eq!(
            propose(&mut db, &mut fleet, bot, None, " decisions  FIRST "),
            first
        );
        let (id, v1) = waiting(first);
        fleet.approve_skill(&mut db, bot, id, v1).unwrap();
        assert_eq!(
            propose(&mut db, &mut fleet, bot, None, "Decisions first"),
            Proposed::Known { skill: id }
        );
        let (same, v2) = waiting(propose(&mut db, &mut fleet, bot, None, "Tasks first"));
        assert_eq!(same, id);
        fleet.drop_candidate(&mut db, bot, id, v2, true).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert_eq!(
            propose(&mut db, &mut fleet, bot, None, "Tasks first"),
            Proposed::Rejected
        );
        assert_eq!(fleet.skills(&db, bot).unwrap()[0].active, Some(v1));
        // Another bot has not turned it down.
        waiting(propose(&mut db, &mut fleet, 0, None, "Tasks first"));
    }

    #[test]
    fn skills_stay_with_their_bot_and_project() {
        let (mut db, mut fleet, bot) = start();
        let limited = fleet
            .add_scoped(&mut db, "Limited".into(), String::new(), Some(1))
            .unwrap();
        for project in [None, Some(1), Some(2)] {
            let (id, v) = waiting(propose(
                &mut db,
                &mut fleet,
                bot,
                project,
                "Decisions first",
            ));
            assert!(fleet.approve_skill(&mut db, limited, id, v).is_err());
            assert!(fleet.delete_skill(&mut db, limited, id).is_err());
            fleet.approve_skill(&mut db, bot, id, v).unwrap();
        }
        let scopes = |fleet: &Fleet, db: &Connection, bot, project| -> Vec<Option<i64>> {
            let skills = fleet.usable_skills(db, bot, project).unwrap();
            skills.iter().map(|s| s.project).collect()
        };
        assert_eq!(scopes(&fleet, &db, bot, None), [None]);
        assert_eq!(scopes(&fleet, &db, bot, Some(1)), [None, Some(1)]);
        assert!(scopes(&fleet, &db, 0, Some(1)).is_empty());
        assert!(scopes(&fleet, &db, limited, Some(1)).is_empty());
        for project in [None, Some(2)] {
            let outside = fleet.propose_skill(
                &mut db,
                limited,
                project,
                summary("Decisions first"),
                Origin::default(),
            );
            assert!(outside.is_err());
        }
        fleet.archive_bot(&mut db, bot).unwrap();
        assert!(fleet.usable_skills(&db, bot, None).is_err());
    }

    #[test]
    fn incomplete_procedures_and_failed_writes_leave_nothing() {
        let (mut db, mut fleet, bot) = start();
        let mut open_ended = summary("Decisions first");
        open_ended.stops = vec!["  ".into()];
        assert!(
            fleet
                .propose_skill(&mut db, bot, None, open_ended, Origin::default())
                .is_err()
        );
        db.execute_batch("CREATE TRIGGER block BEFORE INSERT ON bot_skill_versions BEGIN SELECT RAISE(ABORT,'read only'); END;").unwrap();
        assert!(
            fleet
                .propose_skill(
                    &mut db,
                    bot,
                    None,
                    summary("Decisions first"),
                    Origin::default()
                )
                .is_err()
        );
        assert!(fleet.skills(&db, bot).unwrap().is_empty());
    }
}
