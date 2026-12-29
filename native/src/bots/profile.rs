//! How a bot looks and which model it asks. A model is stored as a reference; keys and
//! accounts stay where Settings keeps them.

use super::{Fleet, err};
use crate::i18n::t;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Animal {
    #[default]
    Fox,
    Bear,
    Cat,
    Rabbit,
    Deer,
    Dog,
}

impl Animal {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Fox, "fox"),
        (Self::Bear, "bear"),
        (Self::Cat, "cat"),
        (Self::Rabbit, "rabbit"),
        (Self::Deer, "deer"),
        (Self::Dog, "dog"),
    ];

    /// Vestra is the fox; other bots take turns until the user picks.
    pub(crate) fn default_for(id: i64) -> Self {
        match id {
            0 => Self::Fox,
            _ => Self::ALL[1 + (id - 1).rem_euclid(5) as usize].0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    #[default]
    Blink,
    Ears,
    Tilt,
    Still,
}

impl Motion {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Blink, "blink"),
        (Self::Ears, "ears"),
        (Self::Tilt, "tilt"),
        (Self::Still, "still"),
    ];
}

/// What a bot can do without a learned skill. Each one can be turned off in its profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Builtin {
    Reports,
    Schedules,
    Calendar,
    Workspace,
    Web,
}

impl Builtin {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Reports, "reports"),
        (Self::Schedules, "schedules"),
        (Self::Calendar, "calendar"),
        (Self::Workspace, "workspace"),
        (Self::Web, "web"),
    ];
}

/// Reads which built-ins are off. Names this version does not know are ignored.
pub(super) fn off(raw: Option<String>) -> Vec<Builtin> {
    raw.unwrap_or_default()
        .split(',')
        .filter_map(|id| known(&Builtin::ALL, id))
        .collect()
}

fn known<T: Copy>(all: &[(T, &str)], id: &str) -> Option<T> {
    all.iter().find(|(_, name)| *name == id).map(|(v, _)| *v)
}

fn id_of<T: PartialEq>(all: &[(T, &'static str)], value: &T) -> &'static str {
    all.iter()
        .find(|(v, _)| v == value)
        .map_or("", |(_, name)| *name)
}

/// The provider card, how it signs in and the model. `base` pins a custom provider to the
/// address it was chosen at, so a changed address never receives this bot's work unasked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider: String,
    pub via: String,
    pub model: String,
    #[serde(default)]
    pub base: Option<String>,
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    for column in ["model", "animal", "motion", "builtins_off", "color"] {
        let present: bool = db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info('bots') WHERE name=?)",
                [column],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !present {
            db.execute_batch(&format!("ALTER TABLE bots ADD COLUMN {column} TEXT"))
                .map_err(err)?;
        }
    }
    Ok(())
}

pub(super) fn look(id: i64, animal: Option<String>, motion: Option<String>) -> (Animal, Motion) {
    (
        animal
            .and_then(|a| known(&Animal::ALL, &a))
            .unwrap_or_else(|| Animal::default_for(id)),
        motion
            .and_then(|m| known(&Motion::ALL, &m))
            .unwrap_or_default(),
    )
}

/// An unreadable reference counts as no choice, which asks the user instead of guessing.
pub(super) fn model(raw: Option<String>) -> Option<ModelRef> {
    raw.and_then(|raw| serde_json::from_str(&raw).ok())
}

impl Fleet {
    /// `None` gives the choice back to the default from Settings.
    pub fn set_model(
        &mut self,
        db: &mut Connection,
        id: i64,
        model: Option<&ModelRef>,
    ) -> Result<(), String> {
        let raw = model.map(serde_json::to_string).transpose().map_err(err)?;
        self.change_bot(
            db,
            "UPDATE bots SET model=?2 WHERE id=?1 AND archived=0",
            params![id, raw],
        )
    }

    pub fn set_look(
        &mut self,
        db: &mut Connection,
        id: i64,
        animal: Animal,
        motion: Motion,
    ) -> Result<(), String> {
        self.change_bot(
            db,
            "UPDATE bots SET animal=?2,motion=?3 WHERE id=?1 AND archived=0",
            params![
                id,
                id_of(&Animal::ALL, &animal),
                id_of(&Motion::ALL, &motion)
            ],
        )
    }

    /// `None` gives the bot back its animal's colour.
    pub fn set_color(
        &mut self,
        db: &mut Connection,
        id: i64,
        color: Option<[u8; 3]>,
    ) -> Result<(), String> {
        let raw = color.map(super::color::to_hex);
        self.change_bot(
            db,
            "UPDATE bots SET color=?2 WHERE id=?1 AND archived=0",
            params![id, raw],
        )
    }

    pub fn set_builtins(
        &mut self,
        db: &mut Connection,
        id: i64,
        off: &[Builtin],
    ) -> Result<(), String> {
        let ids: Vec<_> = off.iter().map(|each| id_of(&Builtin::ALL, each)).collect();
        self.change_bot(
            db,
            "UPDATE bots SET builtins_off=?2 WHERE id=?1 AND archived=0",
            params![id, ids.join(",")],
        )
    }

    fn change_bot(
        &mut self,
        db: &mut Connection,
        sql: &str,
        values: &[&dyn rusqlite::ToSql],
    ) -> Result<(), String> {
        if db.execute(sql, values).map_err(err)? == 0 {
            return Err(t("Bot not found").into());
        }
        self.refresh(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(model: &str) -> ModelRef {
        ModelRef {
            provider: "custom".into(),
            via: "custom".into(),
            model: model.into(),
            base: Some("https://one.example/v1".into()),
        }
    }

    fn models(fleet: &Fleet) -> Vec<Option<String>> {
        fleet
            .bots
            .iter()
            .map(|b| b.model.as_ref().map(|m| m.model.clone()))
            .collect()
    }

    #[test]
    fn a_choice_belongs_to_one_bot_and_can_be_given_back() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        for name in ["One", "Two"] {
            fleet.add(&mut db, name.into(), String::new()).unwrap();
        }
        fleet.set_model(&mut db, 1, Some(&choice("own"))).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert_eq!(models(&fleet), [None, Some("own".into()), None]);
        fleet.set_model(&mut db, 1, None).unwrap();
        assert_eq!(models(&Fleet::load(&db).unwrap()), [None, None, None]);
    }

    #[test]
    fn looks_survive_a_reload_and_vestra_stays_a_fox_by_default() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        let bot = fleet.add(&mut db, "One".into(), String::new()).unwrap();
        assert_eq!(fleet.bots[0].animal, Animal::Fox);
        assert_eq!(fleet.bots[1].animal, Animal::Bear);
        fleet
            .set_look(&mut db, bot, Animal::Deer, Motion::Still)
            .unwrap();
        db.execute("UPDATE bots SET animal='unknown' WHERE id=0", [])
            .unwrap();
        let fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.bots[0].animal, Animal::Fox);
        assert_eq!(
            (fleet.bots[1].animal, fleet.bots[1].motion),
            (Animal::Deer, Motion::Still)
        );
    }

    #[test]
    fn vestra_accepts_instructions_but_keeps_its_name() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert!(
            fleet
                .edit_bot(&mut db, 0, "Other".into(), "Be brief".into())
                .is_err()
        );
        fleet
            .edit_bot(&mut db, 0, "Vestra".into(), "Be brief".into())
            .unwrap();
        let fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.bots[0].name, "Vestra");
        assert_eq!(fleet.bots[0].instructions, "Be brief");
    }
}
