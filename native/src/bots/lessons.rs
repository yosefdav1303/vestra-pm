//! What the user corrected in chat, kept per bot until the same kind of work comes back often
//! enough to become a way of working, and the questions that were asked about it.

use super::learn::{self, Said};
use super::{Fleet, err};
use rusqlite::{Connection, OptionalExtension, params};

/// A correction older than this no longer counts.
const FRESH: i64 = 60 * 86_400;
/// Most corrections kept for one bot.
const KEPT: i64 = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Correction {
    pub id: i64,
    pub said: Said,
}

/// Where a question stands.
const ASKED: i64 = 0;
const LEARNED: i64 = 1;
/// The user does not want it, so nothing like it is asked again.
const REFUSED: i64 = 2;

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_corrections (
            id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
            project INTEGER, request TEXT NOT NULL, words TEXT NOT NULL, lesson INTEGER,
            at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS bot_correction_owner ON bot_corrections(bot,lesson);
         CREATE TABLE IF NOT EXISTS bot_lessons (
            id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
            question TEXT NOT NULL, state INTEGER NOT NULL, skill INTEGER, at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS bot_lesson_owner ON bot_lessons(bot);
         CREATE TABLE IF NOT EXISTS bot_skill_review_evidence (
            correction INTEGER PRIMARY KEY REFERENCES bot_corrections(id) ON DELETE CASCADE,
            bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
            project INTEGER, chat INTEGER NOT NULL, turn INTEGER NOT NULL,
            result_digest TEXT NOT NULL, UNIQUE(bot,chat,turn)
         );
         CREATE TRIGGER IF NOT EXISTS bot_skill_review_evidence_deleted AFTER DELETE ON bot_corrections
         BEGIN
            UPDATE bot_skill_review_candidates SET state='stale'
                WHERE bot=OLD.bot AND state='pending' AND OLD.id IN (SELECT value FROM json_each(correction_ids));
            DELETE FROM bot_skill_review_evidence WHERE correction=OLD.id;
         END;
         CREATE TRIGGER IF NOT EXISTS bot_skill_review_evidence_decided AFTER UPDATE OF lesson ON bot_corrections
         WHEN OLD.lesson IS NOT NEW.lesson
         BEGIN
            UPDATE bot_skill_review_candidates SET state='stale'
                WHERE bot=OLD.bot AND state='pending' AND OLD.id IN (SELECT value FROM json_each(correction_ids));
         END;",
    )
    .map_err(err)
}

fn rows(db: &Connection, filter: &str, values: &[&dyn rusqlite::ToSql]) -> Result<Vec<Correction>, String> {
    let sql = format!("SELECT id,request,words FROM bot_corrections WHERE {filter} ORDER BY id");
    let mut statement = db.prepare(&sql).map_err(err)?;
    let found = statement
        .query_map(values, |r| Ok(Correction { id: r.get(0)?, said: Said { request: r.get(1)?, words: r.get(2)? } }))
        .map_err(err)?;
    found.collect::<rusqlite::Result<_>>().map_err(err)
}

impl Fleet {
    /// Binds a locally observed correction to the saved response. The digest is not a score,
    /// nor evidence that the response succeeded. No answer text is copied into the ledger.
    pub fn bind_skill_review_evidence(
        &self, db: &Connection, bot: i64, project: Option<i64>, id: i64, chat: i64, turn: usize, digest: &str
    ) -> Result<(), String> {
        let bad = || crate::i18n::t("Skill review candidate could not be saved.").to_owned();
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(bad()); }
        let valid: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM bot_corrections WHERE id=?1 AND bot=?2 AND project IS ?3 AND lesson IS NULL)",
            params![id,bot,project], |r|r.get(0)
        ).map_err(err)?;
        if !valid { return Err(bad()); }
        db.execute(
            "INSERT INTO bot_skill_review_evidence(correction,bot,project,chat,turn,result_digest) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id,bot,project,chat,i64::try_from(turn).map_err(err)?,digest]
        ).map_err(err)?;
        Ok(())
    }

    /// Notes a correction and gives back every open one about the same kind of work, the new
    /// one last. Empty when the user does not want this counted, or when it was noted before.
    pub fn note_correction(
        &self,
        db: &mut Connection,
        bot: i64,
        project: Option<i64>,
        said: &Said,
        now: i64,
    ) -> Result<Vec<Correction>, String> {
        let refused = rows(
            db,
            "bot=?1 AND project IS ?2 AND lesson IN (SELECT id FROM bot_lessons WHERE bot=?1 AND state=?3)",
            &[&bot, &project, &REFUSED],
        )?;
        // One loose likeness must not silence other work the user does in this bot.
        if refused.iter().filter(|held| learn::alike(&held.said, said)).count() > 1 {
            return Ok(Vec::new());
        }
        let open = "bot=?1 AND project IS ?2 AND lesson IS NULL AND at>?3";
        let held = rows(db, open, &[&bot, &project, &(now - FRESH)])?;
        if held.iter().any(|held| held.said == *said) {
            return Ok(Vec::new());
        }
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "INSERT INTO bot_corrections(bot,project,request,words,at) VALUES(?1,?2,?3,?4,?5)",
            params![bot, project, said.request, said.words, now],
        )
        .map_err(err)?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "DELETE FROM bot_corrections WHERE bot=?1 AND lesson IS NULL AND (at<=?2 OR id<=
                (SELECT id FROM bot_corrections WHERE bot=?1 AND lesson IS NULL ORDER BY id DESC LIMIT 1 OFFSET ?3))",
            params![bot, now - FRESH, KEPT],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        let mut alike: Vec<_> = held.into_iter().filter(|held| learn::alike(&held.said, said)).collect();
        alike.push(Correction { id, said: said.clone() });
        Ok(alike)
    }

    /// Whether a question went out since `from`.
    pub fn asked_since(&self, db: &Connection, bot: i64, from: i64) -> Result<bool, String> {
        let sql = "SELECT EXISTS(SELECT 1 FROM bot_lessons WHERE bot=?1 AND at>?2 AND question<>'')";
        db.query_row(sql, [bot, from], |r| r.get(0)).map_err(err)
    }

    /// Puts these corrections together as one lesson. They are not counted a second time.
    pub fn open_lesson(
        &self,
        db: &mut Connection,
        bot: i64,
        corrections: &[Correction],
        question: &str,
        now: i64,
    ) -> Result<i64, String> {
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "INSERT INTO bot_lessons(bot,question,state,at) VALUES(?1,?2,?3,?4)",
            params![bot, question, ASKED, now],
        )
        .map_err(err)?;
        let lesson = tx.last_insert_rowid();
        for held in corrections {
            tx.execute("UPDATE bot_corrections SET lesson=?1 WHERE id=?2 AND bot=?3", [lesson, held.id, bot]).map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(lesson)
    }

    /// The lesson whose question ends this answer, while the user has not decided.
    pub fn asked_lesson(&self, db: &Connection, bot: i64, answer: &str) -> Result<Option<(i64, Vec<Correction>)>, String> {
        let last: Option<(i64, String)> = db
            .query_row(
                "SELECT id,question FROM bot_lessons WHERE bot=?1 AND state=?2 AND question<>'' ORDER BY id DESC LIMIT 1",
                [bot, ASKED],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        match last {
            Some((id, question)) if answer.ends_with(&question) => Ok(Some((id, rows(db, "bot=?1 AND lesson=?2", &[&bot, &id])?))),
            _ => Ok(None),
        }
    }

    pub fn lesson_learned(&self, db: &Connection, lesson: i64, skill: i64) -> Result<(), String> {
        db.execute("UPDATE bot_lessons SET state=?1,skill=?2 WHERE id=?3", [LEARNED, skill, lesson]).map_err(err)?;
        Ok(())
    }

    pub fn refuse_lesson(&self, db: &Connection, lesson: i64) -> Result<(), String> {
        db.execute("UPDATE bot_lessons SET state=?1 WHERE id=?2", [REFUSED, lesson]).map_err(err)?;
        Ok(())
    }

    /// The user took back the way of working itself, so its lessons are not brought up again.
    pub fn refuse_skill(&self, db: &Connection, bot: i64, skill: i64) -> Result<(), String> {
        db.execute("UPDATE bot_lessons SET state=?1 WHERE bot=?2 AND skill=?3", [REFUSED, bot, skill]).map_err(err)?;
        Ok(())
    }

    /// Forgets the corrections that led to nothing yet.
    pub fn clear_corrections(&self, db: &Connection, bot: i64) -> Result<(), String> {
        db.execute("DELETE FROM bot_corrections WHERE bot=?1 AND lesson IS NULL", [bot]).map_err(err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    fn start() -> (Connection, Fleet, i64) {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        db.execute_batch("INSERT INTO projects(id,name,created_at,updated_at) VALUES(1,'One',0,0)").unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        let bot = fleet.add(&mut db, "Queries".into(), String::new()).unwrap();
        (db, fleet, bot)
    }

    fn said(at: usize) -> Said {
        let [request, words] = [
            ["query transaksi terakhir tiap customer", "pakai ROW_NUMBER aja"],
            ["saldo terakhir tiap rekening", "index-nya sekalian dong"],
            ["posisi deal terakhir per counterparty", "alasannya cukup satu baris"],
            ["kurs terakhir per mata uang", "jangan kepanjangan"],
        ][at];
        Said { request: request.into(), words: words.into() }
    }

    #[test]
    fn corrections_add_up_for_one_bot_and_one_project_only() {
        let (mut db, fleet, bot) = start();
        let now = 100 * DAY;
        assert_eq!(fleet.note_correction(&mut db, bot, None, &said(0), now).unwrap().len(), 1);
        assert_eq!(fleet.note_correction(&mut db, bot, None, &said(1), now + 1).unwrap().len(), 2);
        assert!(fleet.note_correction(&mut db, bot, None, &said(1), now + 1).unwrap().is_empty(), "the same one counts once");
        assert_eq!(fleet.note_correction(&mut db, 0, None, &said(2), now + 2).unwrap().len(), 1);
        assert_eq!(fleet.note_correction(&mut db, bot, Some(1), &said(2), now + 2).unwrap().len(), 1);
        let all = fleet.note_correction(&mut db, bot, None, &said(2), now + 2).unwrap();
        assert_eq!(all.iter().map(|held| held.said.clone()).collect::<Vec<_>>(), [said(0), said(1), said(2)]);
        // What the user corrected long ago says little about how they want it now.
        assert_eq!(fleet.note_correction(&mut db, bot, None, &said(3), now + 61 * DAY).unwrap().len(), 1);
    }

    #[test]
    fn a_question_is_found_under_its_answer_and_ends_with_the_decision() {
        let (mut db, fleet, bot) = start();
        for at in 0..2 {
            fleet.note_correction(&mut db, bot, None, &said(at), DAY).unwrap();
        }
        let all = fleet.note_correction(&mut db, bot, None, &said(2), DAY).unwrap();
        let lesson = fleet.open_lesson(&mut db, bot, &all, "Keep it?", DAY).unwrap();
        assert!(fleet.asked_since(&db, bot, 0).unwrap() && !fleet.asked_since(&db, bot, DAY).unwrap());
        assert!(!fleet.asked_since(&db, 0, 0).unwrap());
        let (id, held) = fleet.asked_lesson(&db, bot, "Here it is.\n\nKeep it?").unwrap().unwrap();
        assert_eq!((id, held.len()), (lesson, 3));
        assert!(fleet.asked_lesson(&db, bot, "Something else").unwrap().is_none());
        assert!(fleet.asked_lesson(&db, 0, "Keep it?").unwrap().is_none());

        // After "no" the same kind of correction is not even counted.
        fleet.refuse_lesson(&db, lesson).unwrap();
        assert!(fleet.asked_lesson(&db, bot, "Keep it?").unwrap().is_none());
        assert!(fleet.note_correction(&mut db, bot, None, &said(3), 2 * DAY).unwrap().is_empty());
        let other = Said { request: "ringkas rapat vendor".into(), words: "keputusannya di atas, jangan di bawah".into() };
        assert_eq!(fleet.note_correction(&mut db, bot, None, &other, 2 * DAY).unwrap().len(), 1);
    }

    #[test]
    fn nothing_noted_outlives_its_bot_or_the_switch() {
        let (mut db, mut fleet, bot) = start();
        fleet.note_correction(&mut db, 0, None, &said(0), DAY).unwrap();
        fleet.note_correction(&mut db, bot, None, &said(0), DAY).unwrap();
        let all = fleet.note_correction(&mut db, bot, None, &said(1), DAY).unwrap();
        fleet.open_lesson(&mut db, bot, &all, "Keep it?", DAY).unwrap();
        fleet.clear_corrections(&db, 0).unwrap();
        let count = |db: &Connection, table: &str| -> i64 {
            db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
        };
        assert_eq!((count(&db, "bot_corrections"), count(&db, "bot_lessons")), (2, 1));
        fleet.delete_bot(&mut db, bot).unwrap();
        assert_eq!((count(&db, "bot_corrections"), count(&db, "bot_lessons")), (0, 0));
    }
}
