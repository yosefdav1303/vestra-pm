//! Convert active conversations into a timeline only after preserving their original raw record.
use super::assistant::read_chats;
use serde_json::{Value, json};

const INDEXED: [&str; 5] = ["slots", "drafts", "outcomes", "deeds", "acts"];
const ERROR: &str = "Chat history could not be safely combined. Original history is unchanged.";

// A serialization round-trip must retain every original field (including nested metadata).
// Added default fields are fine; unknown or malformed fields require a newer migration.
fn retains(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .all(|(k, v)| b.get(k).is_some_and(|n| retains(v, n))),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, n)| retains(v, n))
        }
        _ => old == new,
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
    if root
        .keys()
        .any(|k| !matches!(k.as_str(), "chats" | "current" | "folders" | "archived"))
    {
        return Err(ERROR.into());
    }
    let mut rows = read_chats(saved);
    if rows.len() != chats.len()
        || chats
            .iter()
            .zip(&rows)
            .any(|(raw, row)| !retains(raw, &row.json()))
    {
        return Err(ERROR.into());
    }
    // IDs were assigned monotonically on creation. Use them to keep the sequence even if
    // a restored conversation moved to the head of the list. Never invent message timestamps.
    rows.sort_by_key(|row| row.id);
    let mut ids = std::collections::HashSet::new();
    if rows.iter().any(|r| r.id <= 0 || !ids.insert(r.id)) {
        return Err(ERROR.into());
    }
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
    let (mut context_start,mut attachment_start)=(0usize,0usize);
    for (i, row) in rows.iter().enumerate() {
        let offset = turns.len();
        let record = row.json();
        let count = row.turns.len();
        origins.insert(row.id.to_string(), json!({"offset":offset,"count":count}));
        for key in INDEXED {
            for source in record[key].as_array().ok_or(ERROR)? {
                let mut item = source.clone();
                let turn = item["turn"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .filter(|n| *n < count)
                    .ok_or(ERROR)?;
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
            let turn = key
                .parse::<usize>()
                .ok()
                .filter(|n| *n < count)
                .ok_or(ERROR)?;
            documents.insert(
                offset.checked_add(turn).ok_or(ERROR)?.to_string(),
                value.clone(),
            );
        }
        if i==last {context_start=offset; attachment_start=attachments.len();}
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
        json!({"timeline":new_id, "origins":origins,"context_start":context_start,"attachment_start":attachment_start}),
    )))
}

/// Only a recorded active chat origin may be followed to this bot's migrated timeline.
/// Deleted, archived and unknown IDs are never guessed.
fn mapping(s: &crate::App) -> Option<Value> {
    if s.chat.history_locked { return None; }
    let key=super::assistant::bot_key("native.chats.single-timeline-map",s.bot_ui.active);
    let raw=s.store.setting(&key)?;
    let map=serde_json::from_str::<Value>(&raw).ok()?;
    (s.chat.current.is_some() && map["timeline"].as_i64()==s.chat.current).then_some(map)
}
pub(super) fn mapped_home(s: &crate::App, home: i64) -> bool {
    mapping(s).is_some_and(|map| map["origins"].as_object().is_some_and(|origins| origins.contains_key(&home.to_string())))
}
/// Previous segments remain visibly recoverable, but do not become implicit prompt context.
fn has_backup(s:&crate::App)->bool {
    s.store.setting(&super::assistant::bot_key("native.chats.before-single-timeline",s.bot_ui.active)).is_some()
}
pub(super) fn context_start(s:&crate::App)->usize {
    mapping(s).map_or_else(|| if has_backup(s){s.chat.folded.min(s.chat.thread.len())}else{0}, |m| m["context_start"].as_u64().and_then(|n|usize::try_from(n).ok()).unwrap_or(s.chat.folded).min(s.chat.thread.len()))
}
/// Older spreadsheets remain referenced in the timeline, but never become an implicit edit target.
pub(super) fn attachment_start(s:&crate::App)->usize {
    mapping(s).map_or_else(||if has_backup(s){s.chat.attachments.len()}else{0}, |m| m["attachment_start"].as_u64().and_then(|n|usize::try_from(n).ok()).unwrap_or(s.chat.attachments.len()).min(s.chat.attachments.len()))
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
    let backup = super::assistant::bot_key("native.chats.before-single-timeline", s.bot_ui.active);
    let map = super::assistant::bot_key("native.chats.single-timeline-map", s.bot_ui.active);
    let data = merged.to_string();
    let mapping_data = mapping.to_string();
    let wrote = s.store.write(|db| {
        vestra_core::immediate_write(db, |db| {
            // Do not overwrite concurrent changes or replace an earlier original backup.
            let current=vestra_core::read_setting(db,key)?;
            let held_backup=vestra_core::read_setting(db,&backup)?;
            let held_map=vestra_core::read_setting(db,&map)?;
            // The other window might have completed precisely this migration first.
            if current.as_deref()==Some(data.as_str()) && held_backup.as_deref()==Some(original.as_str()) && held_map.as_deref()==Some(mapping_data.as_str()) { return Ok(()); }
            if current.as_deref() != raw || held_backup.is_some() || held_map.is_some() {
                return Err(ERROR.into());
            }
            vestra_core::write_setting(db, &backup, &original)?;
            vestra_core::write_setting(db, &map, &mapping_data)?;
            vestra_core::write_setting(db, key, &data)
        })
    });
    wrote.ok_or_else(|| ERROR.to_owned())?;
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
        assert_eq!(map["context_start"],2);
        assert_eq!(map["attachment_start"],0);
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
        assert!(mapped_home(&app,1) && mapped_home(&app,2) && mapped_home(&app,3));
        assert_eq!(context_start(&app),2);
        assert!(!super::super::bot_turn::typed(&app,"next").contains("first question"));
        assert!(super::super::bot_turn::typed(&app,"next").contains("second question"));
        assert!(!mapped_home(&app,6) && !mapped_home(&app,77));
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
        assert!(mapped_home(&app,1) && mapped_home(&app,2));
        assert!(!mapped_home(&app,3));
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

    #[test]
    fn an_existing_backup_prevents_partial_or_second_migration_overwrite() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let raw = fixture().to_string();
        let previous_backup = "original backup from a prior migration";
        app.store
            .write(|db| {
                vestra_core::write_setting(db, assistant::CHATS, &raw)?;
                vestra_core::write_setting(
                    db,
                    "native.chats.before-single-timeline",
                    previous_backup,
                )
            })
            .unwrap();
        assistant::load_chats(&mut app);
        assert!(app.chat.history_locked);
        assert_eq!(
            app.store.setting(assistant::CHATS).as_deref(),
            Some(raw.as_str())
        );
        assert_eq!(
            app.store
                .setting("native.chats.before-single-timeline")
                .as_deref(),
            Some(previous_backup)
        );
        assert!(
            app.store
                .setting("native.chats.single-timeline-map")
                .is_none()
        );
        assistant::save_chats(&mut app);
        assert_eq!(
            app.store.setting(assistant::CHATS).as_deref(),
            Some(raw.as_str())
        );
    }

    #[test]
    fn previous_files_and_connector_results_stay_visible_but_not_implicit() {
        let root=tempfile::tempdir().unwrap();
        let mut app=crate::test_app(root.path());
        bot_view::load(&mut app);
        let mut old=fixture();
        old["chats"][2]["attachments"]=json!([{"name":"old.xlsx","path":"docs/old.xlsx"}]);
        old["chats"][2]["documents"]=json!({"1":"docs/old.docx"});
        old["chats"][2]["turns"][1]=json!([false,format!("{}\nold connector secret",super::super::bot_connectors::DATA_MARK)]);
        old["chats"][1]["attachments"]=json!([]);
        old["chats"][1]["documents"]=json!({});
        let raw=old.to_string();
        app.store.write(|db| vestra_core::write_setting(db,assistant::CHATS,&raw)).unwrap();
        assistant::load_chats(&mut app);
        assert!(!app.chat.history_locked);
        assert_eq!(app.chat.attachments.len(),1);
        assert_eq!(app.chat.attachments[0].name,"old.xlsx");
        assert_eq!(attachment_start(&app),1);
        assert_eq!(context_start(&app),2);
        assert!(app.chat.documents.contains_key(&1));
        assert!(!super::super::bot_documents::follow_up(&mut app,"mana dokumennya"));
        assert!(super::super::bot_connectors::results(&app).is_empty());
        assert!(app.chat.thread[1].1.contains("old connector secret"));
    }

    #[test]
    fn identical_concurrent_migrations_keep_one_exact_backup() {
        let root=tempfile::tempdir().unwrap();
        let mut a=crate::test_app(root.path());
        let raw=fixture().to_string();
        a.store.write(|db| vestra_core::write_setting(db,assistant::CHATS,&raw)).unwrap();
        let mut b=crate::test_app(root.path());
        let first=persist(&mut a,assistant::CHATS,Some(&raw),&fixture()).unwrap();
        let second=persist(&mut b,assistant::CHATS,Some(&raw),&fixture()).unwrap();
        assert_eq!(first,second);
        assert_eq!(b.store.setting("native.chats.before-single-timeline").as_deref(),Some(raw.as_str()));
        assert!(b.store.setting("native.chats.single-timeline-map").is_some());
    }

    #[test]
    fn unknown_and_unreadable_records_are_not_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        let mut future = fixture();
        future["chats"][0]["new_metadata"] = json!({"important":true});
        let raw = future.to_string();
        for input in [&raw, "{unreadable"] {
            app.store
                .write(|db| vestra_core::write_setting(db, assistant::CHATS, input))
                .unwrap();
            assistant::load_chats(&mut app);
            assert!(app.chat.history_locked);
            assistant::save_chats(&mut app);
            assert_eq!(app.store.setting(assistant::CHATS).as_deref(), Some(input));
            assert!(
                app.store
                    .setting("native.chats.before-single-timeline")
                    .is_none()
            );
        }
    }
    #[test]
    fn locked_history_remains_visible_without_a_composer_or_actions() {
        let root=tempfile::tempdir().unwrap();
        let mut app=crate::test_app(root.path());
        bot_view::load(&mut app);
        let mut future=fixture();
        future["chats"][0]["unknown_future_metadata"]=json!(true);
        let raw=future.to_string();
        app.store.write(|db| {
            vestra_core::write_setting(db,assistant::CHATS,&raw)?;
            vestra_core::write_setting(db,"native.onboarded","1")
        }).unwrap();
        assistant::load_chats(&mut app);
        assert!(app.chat.history_locked);
        app.page=crate::Page::Assistant;
        let mut rt=rune::Runtime::new(app,crate::view,(1280.,860.),rune::Env::new(true,1.));
        for _ in 0..8 {rt.frame(1./60.);}
        assert!(rt.find("history-recovery").is_some());
        assert!(rt.find("chat-send").is_none());
        assert_eq!(rt.state.store.setting(assistant::CHATS).as_deref(),Some(raw.as_str()));
    }

}
