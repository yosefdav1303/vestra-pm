//! Convert active conversations into a timeline only after preserving their original raw record.
use super::assistant::{SavedChat, read_chats};
use serde_json::{Value, json};

const INDEXED: [&str; 6] = ["slots", "drafts", "outcomes", "deeds", "acts", "helped"];
/// How often the original of a bot is kept beside its timeline.
const TIMES: usize = 20;
const ERROR: &str = "Chat history could not be safely combined. Original history is unchanged.";
pub(super) const BACKUPS_FULL: &str = "Chat migration backup limit reached. Original history and backups are unchanged.";

/// Whether every word of a conversation is there after reading it. Older versions wrote fields that
/// no longer exist, and a newer one may add some. Those do not keep the user out of the chat: this
/// version could not use them anyway, and the original record stays beside the timeline.
fn whole(raw: &Value, row: &SavedChat) -> bool {
    match &raw["turns"] {
        Value::Null => row.turns.is_empty(),
        turns => *turns == json!(row.turns),
    }
}

pub(super) fn combine(saved: &Value) -> Result<Option<(Value, Value)>, String> {
    if saved.is_null() {
        return Ok(None);
    }
    let root = saved.as_object().ok_or(ERROR)?;
    let chats = root.get("chats").and_then(Value::as_array).ok_or(ERROR)?;
    if chats.len() <= 1 {
        return Ok(None);
    }
    if root.get("archived").is_some_and(|v| !v.is_array())
        || root.get("folders").is_some_and(|v| !v.is_array())
    {
        return Err(ERROR.into());
    }
    let mut rows = read_chats(saved);
    if rows.len() != chats.len()
        || chats
            .iter()
            .zip(&rows)
            .any(|(raw, row)| !whole(raw, row))
    {
        return Err(ERROR.into());
    }
    // IDs were assigned monotonically on creation. Use them to keep the sequence even if
    // a restored conversation moved to the head of the list. Never invent message timestamps.
    rows.sort_by_key(|row| row.id);
    let selected = saved["current"]
        .as_i64()
        .and_then(|id| {
            rows.iter()
                .find(|r| r.id == id && r.turns.iter().any(|(mine, _)| *mine))
        })
        .or_else(|| {
            rows.iter()
                .rev()
                .find(|r| r.turns.iter().any(|(mine, _)| *mine))
        })
        .or_else(|| rows.last())
        .ok_or(ERROR)?;
    let mut merged = selected.json();
    // Give the combined timeline a new ID, so historical skill origins with old chat IDs
    // remain unambiguous. The mapping is saved alongside the unchanged original record.
    let max_id = rows
        .iter()
        .map(|r| r.id)
        .chain(
            saved["archived"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["id"].as_i64()),
        )
        .max()
        .ok_or(ERROR)?;
    let new_id = max_id.checked_add(1).ok_or(ERROR)?;
    merged["id"] = json!(new_id);
    let mut origins = serde_json::Map::new();
    let total = rows.iter().map(|r| r.turns.len()).sum::<usize>();
    let mut turns = Vec::new();
    let mut attachments = Vec::new();
    let mut documents = serde_json::Map::new();
    let mut indexed: std::collections::HashMap<&str, Vec<Value>> =
        INDEXED.into_iter().map(|key| (key, Vec::new())).collect();
    let last = rows
        .iter()
        .rposition(|r| r.turns.iter().any(|(mine, _)| *mine))
        .unwrap_or(rows.len() - 1);
    for (i, row) in rows.iter().enumerate() {
        let offset = turns.len();
        let record = row.json();
        let count = row.turns.len();
        let name = match origins.contains_key(&row.id.to_string()) {
            true => format!("{}-{i}", row.id),
            false => row.id.to_string(),
        };
        origins.insert(name, json!({"offset":offset,"count":count}));
        for key in INDEXED {
            for source in record[key].as_array().ok_or(ERROR)? {
                let mut item = source.clone();
                let turn = item["turn"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or(ERROR)?;
                // A record of a message that is gone was never shown, and here it would land on
                // a message of the next conversation. It stays in the original record.
                if turn >= count {
                    continue;
                }
                item["turn"] = json!(offset.checked_add(turn).ok_or(ERROR)?);
                if key == "deeds" {
                    if let Some(canvas) = item
                        .get_mut("kind")
                        .and_then(|kind| kind.get_mut("Canvas"))
                        .and_then(Value::as_array_mut)
                    {
                        let from = canvas
                            .get(1)
                            .and_then(Value::as_u64)
                            .and_then(|v| usize::try_from(v).ok())
                            .filter(|n| *n < count)
                            .ok_or(ERROR)?;
                        canvas[1] = json!(offset.checked_add(from).ok_or(ERROR)?);
                    }
                }
                if key == "outcomes" {
                    if let Some(sources) = item.get_mut("sources").and_then(Value::as_array_mut) {
                        for source in sources {
                            if let Some(attachment) =
                                source.get_mut("Attachment").and_then(Value::as_array_mut)
                            {
                                let from = attachment
                                    .first()
                                    .and_then(Value::as_u64)
                                    .and_then(|v| usize::try_from(v).ok())
                                    .filter(|n| *n < count)
                                    .ok_or(ERROR)?;
                                attachment[0] = json!(offset.checked_add(from).ok_or(ERROR)?);
                            }
                        }
                    }
                }
                indexed.get_mut(key).ok_or(ERROR)?.push(item);
            }
        }
        for (key, value) in record["documents"].as_object().ok_or(ERROR)? {
            let turn = key.parse::<usize>().map_err(|_| ERROR)?;
            if turn >= count {
                continue;
            }
            documents.insert(
                offset.checked_add(turn).ok_or(ERROR)?.to_string(),
                value.clone(),
            );
        }
        attachments.extend(
            record["attachments"]
                .as_array()
                .ok_or(ERROR)?
                .iter()
                .cloned(),
        );
        turns.extend(record["turns"].as_array().ok_or(ERROR)?.iter().cloned());
        if i == last {
            // Only the newest segment contributes existing summary/context. Older messages stay
            // visible and actionable but are not all sent to the model on the next request.
            merged["summary"] = record["summary"].clone();
            merged["folded"] = json!(offset + row.folded.min(count));
            merged["context_used"] = record["context_used"].clone();
            merged["context_size"] = record["context_size"].clone();
        }
    }
    if total != turns.len() {
        return Err(ERROR.into());
    }
    for key in INDEXED {
        merged[key] = json!(indexed.remove(key).ok_or(ERROR)?);
    }
    merged["turns"] = json!(turns);
    merged["documents"] = Value::Object(documents);
    merged["attachments"] = json!(attachments);
    merged["folder"] = json!("");
    let id = merged["id"].clone();
    let mut result = saved.clone();
    result["chats"] = json!([merged]);
    result["current"] = id;
    // Archive entries and folder definitions remain intact for recovery; no folder UI remains.
    Ok(Some((
        result,
        json!({"timeline":new_id, "origins":origins}),
    )))
}

pub(super) fn persist(
    s: &mut crate::App,
    key: &str,
    raw: Option<&str>,
    saved: &Value,
) -> Result<Value, String> {
    let Some((merged, mapping)) = combine(saved)? else {
        return Ok(saved.clone());
    };
    let original = raw.map(str::to_owned).unwrap_or_else(|| saved.to_string());
    let bot = s.bot_ui.active;
    // An older Vestra can make a second conversation again after this ran once. The original of
    // each time stays, so the later ones get a number.
    let places = |time: usize| {
        let named = |name: &str| if time == 1 { name.to_owned() } else { format!("{name}-{time}") };
        let key = |name: &str| super::assistant::bot_key(&named(name), bot);
        (key("native.chats.before-single-timeline"), key("native.chats.single-timeline-map"))
    };
    let data = merged.to_string();
    let mut full = false;
    let wrote = s.store.write(|db| {
        vestra_core::immediate_write(db, |db| {
            // Do not overwrite concurrent changes or replace an earlier original backup.
            if vestra_core::read_setting(db, key)?.as_deref() != raw {
                return Err(ERROR.into());
            }
            // Preserve every original and map, including partially occupied pairs.
            let mut free = None;
            for time in 1..=TIMES {
                let (backup, map) = places(time);
                if vestra_core::read_setting(db, &backup)?.is_none() && vestra_core::read_setting(db, &map)?.is_none() {
                    free = Some((backup, map));
                    break;
                }
            }
            let Some((backup, map)) = free else {
                full = true;
                return Err(BACKUPS_FULL.into());
            };
            vestra_core::write_setting(db, &backup, &original)?;
            vestra_core::write_setting(db, &map, &mapping.to_string())?;
            vestra_core::write_setting(db, key, &data)
        })
    });
    wrote.ok_or_else(|| if full { BACKUPS_FULL.to_owned() } else { ERROR.to_owned() })?;
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{assistant, bot_view};

    fn fixture() -> Value {
        json!({
            "folders":["Personal"],
            "current": 3,
            "archived":[{"id":6,"title":"Archived","turns":[[true,"hidden archive"]],"future_archive_field":true}],
            "chats":[
                {"id":3,"title":"Report","turns":[[false,"report body"]],"outcomes":[{"turn":0,"run":93,"written":true}]},
                {"id":2,"title":"Second","folder":"Personal","turns":[[true,"second question"],[false,"second answer"]],
                 "attachments":[{"name":"sheet.xlsx","path":"docs/sheet.xlsx"}],
                 "documents":{"1":"docs/report.docx"},
                 "outcomes":[{"turn":1,"sources":[{"Attachment":[1,0]}]}],
                 "deeds":[{"turn":1,"title":"Canvas","kind":{"Canvas":[42,1,0]},"state":"Done"}],
                 "summary":"Previous short summary","folded":1},
                {"id":1,"title":"First","turns":[[true,"first question"],[false,"first answer"]],
                 "acts":[{"turn":1,"title":"Note","kind":{"Note":{"project":null,"body":"content"}},"state":{"Noted":8}}]}
            ]
        })
    }

    #[test]
    fn combines_active_history_and_reindexes_nested_references() {
        let source = fixture();
        let (merged, map) = combine(&source).unwrap().unwrap();
        assert_eq!(merged["archived"], source["archived"]);
        assert_eq!(merged["current"], 7);
        assert_eq!(map["origins"]["1"], json!({"offset":0,"count":2}));
        assert_eq!(map["origins"]["2"], json!({"offset":2,"count":2}));
        assert_eq!(map["origins"]["3"], json!({"offset":4,"count":1}));
        let chat = &merged["chats"][0];
        assert_eq!(
            chat["turns"],
            json!([
                [true, "first question"],
                [false, "first answer"],
                [true, "second question"],
                [false, "second answer"],
                [false, "report body"]
            ])
        );
        assert_eq!(chat["outcomes"][0]["turn"], 3);
        assert_eq!(
            chat["outcomes"][0]["sources"][0]["Attachment"],
            json!([3, 0])
        );
        assert_eq!(chat["outcomes"][1]["run"], 93);
        assert_eq!(chat["outcomes"][1]["turn"], 4);
        assert_eq!(chat["deeds"][0]["kind"]["Canvas"], json!([42, 3, 0]));
        assert_eq!(chat["deeds"][0]["state"], "Done");
        assert_eq!(chat["acts"][0]["state"]["Noted"], 8);
        assert_eq!(chat["documents"]["3"], "docs/report.docx");
        assert_eq!(chat["attachments"][0]["name"], "sheet.xlsx");
        assert_eq!(chat["summary"], "Previous short summary");
        assert_eq!(chat["folded"], 3);
        assert!(combine(&merged).unwrap().is_none());
    }

    /// One record left behind by a message that is gone does not shut the user out of the chat.
    #[test]
    fn a_record_without_its_message_does_not_stop_the_rest() {
        let mut source = fixture();
        source["chats"][2]["outcomes"] = json!([{"turn":2,"run":7}]);
        source["chats"][1]["documents"]["5"] = json!("docs/gone.docx");
        source["chats"][1]["helped"] = json!([{"turn":1,"bot":4,"name":"Riset","task":"Cari","state":"Done"}]);
        let (merged, _) = combine(&source).unwrap().unwrap();
        let chat = &merged["chats"][0];
        assert_eq!(chat["turns"].as_array().unwrap().len(), 5);
        assert!(chat["outcomes"].as_array().unwrap().iter().all(|out| out["run"] != 7));
        assert_eq!(chat["documents"], json!({"3":"docs/report.docx"}));
        assert_eq!(chat["helped"][0]["turn"], 3);
    }

    #[test]
    fn native_loading_persists_backup_once_and_isolates_bots() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        let ui = &mut app.bot_ui;
        let other = app
            .store
            .with_bots(|db| ui.fleet.add_scoped(db, "Other".into(), String::new(), None))
            .unwrap()
            .unwrap();
        let key = assistant::bot_key(assistant::CHATS, other);
        let other_raw = json!({"chats":[{"id":2,"turns":[[false,"other answer"]]},{"id":1,"turns":[[true,"other only"]]}]}).to_string();
        let raw = serde_json::to_string_pretty(&fixture()).unwrap();
        app.store
            .write(|db| {
                vestra_core::write_setting(db, assistant::CHATS, &raw)?;
                vestra_core::write_setting(db, &key, &other_raw)?;
                vestra_core::write_setting(db, "native.onboarded", "1")
            })
            .unwrap();
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked, "{:?}", app.chat.error);
        assert_eq!(app.chat.thread.len(), 5);
        assert_eq!(app.chat.chats.len(), 1);
        assert_eq!(
            app.store
                .setting("native.chats.before-single-timeline")
                .as_deref(),
            Some(raw.as_str())
        );
        assert_eq!(app.store.setting(&key).as_deref(), Some(other_raw.as_str()));
        assistant::switch_bot(&mut app, other);
        assert_eq!(
            app.chat.thread,
            [(true, "other only".into()), (false, "other answer".into())]
        );
        let other_backup = assistant::bot_key("native.chats.before-single-timeline", other);
        assert_eq!(
            app.store.setting(&other_backup).as_deref(),
            Some(other_raw.as_str())
        );
        let other_merged = app.store.setting(&key).unwrap();
        assistant::switch_bot(&mut app, 0);
        assert_eq!(app.chat.thread.len(), 5);
        app.chat.thread.push((true, "next question".into()));
        assistant::save_chats(&mut app);
        drop(app);
        let mut app = crate::test_app(root.path());
        assistant::load_chats(&mut app);
        assert_eq!(app.chat.thread.len(), 6);
        assert_eq!(app.chat.archived.len(), 1);
        assert_eq!(
            app.store
                .setting("native.chats.before-single-timeline")
                .as_deref(),
            Some(raw.as_str())
        );
        assert_eq!(
            app.store.setting(&key).as_deref(),
            Some(other_merged.as_str())
        );
        app.page = crate::Page::Assistant;
        let mut rt = rune::Runtime::new(app, crate::view, (1280., 860.), rune::Env::new(true, 1.));
        for _ in 0..8 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("chat-thread-scroll").is_some());
        assert!(rt.find("chat-new").is_none());
        assert!(rt.find("chat-history").is_none());
    }

    #[test]
    fn undo_after_migration_targets_only_the_original_action() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        for title in ["Older task", "Newer task"] {
            app.chat.thread.push((true, format!("Create {title}")));
            app.chat.thread.push((false, "Done".into()));
            let turn = app.chat.thread.len() - 1;
            let (_, orders) = crate::bots::orders::split(&format!(
                "```vestra\n{}\n```",
                json!({"do":"task","title":title})
            ));
            super::super::bot_do::run(&mut app, turn, orders);
            assistant::save_chats(&mut app);
            if title == "Older task" {
                super::super::assistant_view::new_chat(&mut app);
            }
        }
        assert_eq!(
            app.store
                .tasks
                .iter()
                .filter(|task| task.title.ends_with("task"))
                .count(),
            2
        );
        drop(app);
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked, "{:?}", app.chat.error);
        assert_eq!(
            app.chat.deeds.iter().map(|d| d.turn).collect::<Vec<_>>(),
            [1, 3]
        );
        super::super::bot_do::undo(&mut app, 3);
        assert!(
            app.store
                .tasks
                .iter()
                .any(|task| task.title == "Older task")
        );
        assert!(
            !app.store
                .tasks
                .iter()
                .any(|task| task.title == "Newer task")
        );
    }

    /// Going back to an older Vestra and forward again makes a second conversation. It joins too,
    /// and the original of the first time stays as it was.
    #[test]
    fn a_later_time_keeps_the_original_of_the_first() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let raw = fixture().to_string();
        let first = "original backup from a prior migration";
        app.store
            .write(|db| {
                vestra_core::write_setting(db, assistant::CHATS, &raw)?;
                vestra_core::write_setting(db, "native.chats.before-single-timeline", first)
            })
            .unwrap();
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked, "{:?}", app.chat.error);
        assert_eq!((app.chat.thread.len(), app.chat.chats.len()), (5, 1));
        let kept = |key: &str| app.store.setting(key);
        assert_eq!(kept("native.chats.before-single-timeline").as_deref(), Some(first));
        assert_eq!(kept("native.chats.before-single-timeline-2").as_deref(), Some(raw.as_str()));
        assert!(kept("native.chats.single-timeline-map-2").is_some());
    }

    /// Exhaustion must leave the live source and every prior raw/mapping byte untouched.
    #[test]
    fn full_migration_backup_slots_refuse_without_overwriting_originals() {
        for partial in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut app = crate::test_app(root.path());
            let raw = serde_json::to_string_pretty(&fixture()).unwrap();
            let mut held = Vec::<(String, String)>::new();
            for time in 1..=TIMES {
                let named = |name: &str| if time == 1 { name.to_owned() } else { format!("{name}-{time}") };
                if !partial || time % 2 == 0 {
                    held.push((named("native.chats.before-single-timeline"), format!("original-{time}")));
                }
                if !partial || time % 2 == 1 {
                    held.push((named("native.chats.single-timeline-map"), format!("map-{time}")));
                }
            }
            app.store.write(|db| {
                vestra_core::write_setting(db, assistant::CHATS, &raw)?;
                for (key, value) in &held {
                    vestra_core::write_setting(db, key, value)?;
                }
                Ok(())
            }).unwrap();
            assistant::load_chats(&mut app);
            for (key, value) in &held {
                assert_eq!(app.store.setting(key).as_deref(), Some(value.as_str()), "Migration must not replace prior backup or map: {key}");
            }
            assert_eq!(app.store.setting(assistant::CHATS).as_deref(), Some(raw.as_str()), "Full backup set must not replace live source");
            assert!(app.chat.history_locked, "Saturated originals require read-only history");
            assert!(app.chat.error.is_some(), "The user must see why migration was refused");
            assistant::save_chats(&mut app);
            assert_eq!(app.store.setting(assistant::CHATS).as_deref(), Some(raw.as_str()));
            for (key, value) in &held {
                assert_eq!(app.store.setting(key).as_deref(), Some(value.as_str()));
            }
            app.page = crate::Page::Assistant;
            let mut rt = rune::Runtime::new(app, crate::view, (1280., 860.), rune::Env::new(true, 1.));
            for _ in 0..8 { rt.frame(1. / 60.); }
            assert!(rt.find("chat-history-read-only").is_some());
            assert!(rt.find("chat-input").is_none());
            let access = rt.accessibility_json().to_string();
            assert!(access.contains(crate::i18n::t(BACKUPS_FULL)),
                "Read-only recovery must explain the exhausted backup slots, not just generic history error: {access}");
            assert!(!access.contains(crate::i18n::t(ERROR)));
        }
    }

    #[test]
    fn history_recovery_does_not_expose_arbitrary_errors() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let raw = "{unreadable";
        app.store.write(|db| {
            vestra_core::write_setting(db, assistant::CHATS, raw)?;
            vestra_core::write_setting(db, "native.onboarded", "1")
        }).unwrap();
        assistant::load_chats(&mut app);
        assert!(app.chat.history_locked);
        assert!(!crate::pages::welcome_due(&app));
        app.chat.error = Some("SYNTHETIC_PRIVATE_ERROR_DETAIL".to_owned());
        app.page = crate::Page::Assistant;
        let mut rt = rune::Runtime::new(app, crate::view, (1280., 860.), rune::Env::new(true, 1.));
        for _ in 0..8 { rt.frame(1. / 60.); }
        assert!(rt.find("chat-history-read-only").is_some());
        assert!(rt.find("chat-input").is_none());
        let access = rt.accessibility_json().to_string();
        assert!(access.contains(crate::i18n::t(ERROR)));
        assert!(!access.contains("SYNTHETIC_PRIVATE_ERROR_DETAIL"));
        assert!(!access.contains(crate::i18n::t(BACKUPS_FULL)));
        assistant::save_chats(&mut rt.state);
        assert_eq!(rt.state.store.setting(assistant::CHATS).as_deref(), Some(raw));
    }

    /// A map-only or raw-only occupied slot must not be mistaken for an empty pair.
    #[test]
    fn migration_skips_partly_occupied_backup_slots() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let raw = fixture().to_string();
        app.store.write(|db| {
            vestra_core::write_setting(db, assistant::CHATS, &raw)?;
            vestra_core::write_setting(db, "native.chats.single-timeline-map", "map-only")?;
            vestra_core::write_setting(db, "native.chats.before-single-timeline-2", "raw-only")
        }).unwrap();
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked, "{:?}", app.chat.error);
        assert_eq!(app.store.setting("native.chats.single-timeline-map").as_deref(), Some("map-only"));
        assert_eq!(app.store.setting("native.chats.before-single-timeline-2").as_deref(), Some("raw-only"));
        assert_eq!(app.store.setting("native.chats.before-single-timeline-3").as_deref(), Some(raw.as_str()));
        assert!(app.store.setting("native.chats.single-timeline-map-3").is_some());
    }

    /// The window and the Notch start together, and both find the old conversations.
    #[test]
    fn two_that_start_together_end_with_the_same_chat() {
        let root = tempfile::tempdir().unwrap();
        let mut one = crate::test_app(root.path());
        let raw = fixture().to_string();
        one.store.write(|db| vestra_core::write_setting(db, assistant::CHATS, &raw)).unwrap();
        let mut two = crate::test_app(root.path());
        assistant::load_chats(&mut one);
        // The other one read before the first one wrote.
        assert!(persist(&mut two, assistant::CHATS, Some(&raw), &fixture()).is_err());
        assistant::load_chats(&mut two);
        assert!(!two.chat.history_locked);
        assert_eq!(two.chat.thread, one.chat.thread);
    }

    #[test]
    fn unreadable_records_are_not_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let mut odd = fixture();
        odd["chats"][0]["turns"][0][1] = json!(7);
        let odd = odd.to_string();
        for input in [odd.as_str(), "{unreadable"] {
            app.store.write(|db| vestra_core::write_setting(db, assistant::CHATS, input)).unwrap();
            assistant::load_chats(&mut app);
            assert!(app.chat.history_locked);
            assistant::save_chats(&mut app);
            assert_eq!(app.store.setting(assistant::CHATS).as_deref(), Some(input));
            assert!(app.store.setting("native.chats.before-single-timeline").is_none());
        }
    }

    /// 0.8.41 and 0.8.42 wrote fields that later versions dropped. Their chats join like any
    /// other, and what is no longer known stays in the original.
    #[test]
    fn chats_with_fields_of_another_version_join_too() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let outcome = json!({"turn":1,"pending":false,"sources":[],"files":true,"skill":false,"next":["Lagi"],"run":null,"written":false});
        let old = json!({"folders":[],"archived":[],"later":1,"chats":[
            {"id":2,"title":"Dua","folder":"","turns":[[true,"kedua"],[false,"Siap."]],"acts":[],"attachments":[],"slots":[],"drafts":[],"marks":[{"turn":1,"kind":"later"}],"outcomes":[outcome],"context_used":null,"context_size":null},
            {"id":1,"title":"Satu","folder":"","turns":[[true,"pertama"],[false,"Siap."]],"marks":[],"outcomes":[],"new_metadata":{"important":true}}
        ]});
        let raw = old.to_string();
        app.store.write(|db| vestra_core::write_setting(db, assistant::CHATS, &raw)).unwrap();
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked, "{:?}", app.chat.error);
        let said: Vec<_> = app.chat.thread.iter().map(|(_, words)| words.as_str()).collect();
        assert_eq!(said, ["pertama", "Siap.", "kedua", "Siap."]);
        assert_eq!(app.chat.outcomes[0].turn, 3);
        assert_eq!(app.store.setting("native.chats.before-single-timeline").as_deref(), Some(raw.as_str()));
    }

    /// An archived chat comes back into the one conversation, before what was said since.
    #[test]
    fn an_archived_chat_joins_the_timeline_again() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let raw = json!({"chats":[{"id":4,"title":"Sekarang","turns":[[true,"baru"],[false,"Oke."]]}],
            "archived":[{"id":2,"title":"Resep","turns":[[true,"resep soto"],[false,"Kunyit dan serai."]]}],"current":4,"folders":[]});
        app.store.write(|db| vestra_core::write_setting(db, assistant::CHATS, &raw.to_string())).unwrap();
        assistant::load_chats(&mut app);
        app.chat.prompt = rune::TextEdit::new("belum terkirim");
        crate::pages::assistant_more::rejoin(&mut app, 2);
        let said: Vec<_> = app.chat.thread.iter().map(|(_, words)| words.as_str()).collect();
        assert_eq!(said, ["resep soto", "Kunyit dan serai.", "baru", "Oke."]);
        assert!(app.chat.archived.is_empty() && app.chat.chats.len() == 1);
        assert_eq!((app.chat.prompt.text.as_str(), app.chat.reveal), ("belum terkirim", Some(0)));
        assistant::load_chats(&mut app);
        assert_eq!(app.chat.thread.len(), 4);
    }
}
