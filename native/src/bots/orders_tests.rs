use super::*;
use chrono::Timelike;

fn one(line: &str) -> Order {
    let (said, mut orders) = split(&format!("Oke.\n```vestra\n{line}\n```"));
    assert_eq!((said.as_str(), orders.len()), ("Oke.", 1), "{line}: {orders:?}");
    orders.remove(0)
}

fn at(stamp: Option<i64>) -> String {
    let at = Local.timestamp_opt(stamp.unwrap(), 0).unwrap();
    at.format("%Y-%m-%d %H:%M").to_string()
}

fn task(order: Order) -> Task {
    let Order::Task(task) = order else { panic!("{order:?}") };
    task
}

/// A whole request, as a model writes it down.
#[test]
fn a_routine_keeps_every_topic_day_and_search() {
    let order = one(
        r#"{"do":"routine","title":"Belanja hari Kamis","topics":["Bahan yang perlu dibeli hari itu","Cuaca Malang","Harga cabai rawit","Harga beras medium"],"days":["thu"],"time":"08:00","search":["cuaca Malang hari ini","harga cabai rawit hari ini","harga beras medium hari ini"],"workspace":true}"#,
    );
    let Order::Routine(routine) = order else { panic!("{order:?}") };
    assert_eq!(routine.when, Some(When::Days(0b1000, 480)));
    assert_eq!((routine.topics.len(), routine.search.len(), routine.reads), (4, 3, Some(true)));
    assert_eq!(routine.title, "Belanja hari Kamis");
}

#[test]
fn days_and_times_are_read_the_way_models_write_them() {
    for (line, when) in [
        (r#"{"do":"routine","title":"A","days":["Senin","kamis"],"time":"9"}"#, When::Days(0b1001, 540)),
        (r#"{"do":"routine","title":"A","days":"weekdays","time":"08.45"}"#, When::Days(0b1_1111, 525)),
        (r#"{"do":"routine","title":"A","days":["Friday"],"time":"4:30 PM"}"#, When::Days(0b1_0000, 990)),
        (r#"{"do":"routine","title":"A","time":"21:00"}"#, When::Days(0b111_1111, 1260)),
        (r#"{"do":"routine","title":"A","repeat":"monthly","days":["minggu"],"time":"7"}"#, When::Days(0b100_0000, 420)),
        (r#"{"do":"routine","title":"A","every":60}"#, When::Every(60)),
        (r#"{"do":"routine","title":"A","date":"2026-12-28","time":"09:00"}"#, When::Once("2026-12-28".parse().unwrap(), 540)),
    ] {
        let Order::Routine(routine) = one(line) else { panic!("{line}") };
        assert_eq!(routine.when, Some(when), "{line}");
    }
    // Without a time nothing says when it runs, so it is reported instead of guessed.
    assert!(matches!(one(r#"{"do":"routine","title":"A"}"#), Order::Unread(_)));
    let Order::Routine(paused) = one(r#"{"do":"routine","id":3,"on":false}"#) else { panic!() };
    assert_eq!((paused.id, paused.on, paused.when), (Some(3), Some(false), None));
}

#[test]
fn tasks_take_their_board_column_priority_and_date() {
    let made = task(one(
        r#"{"do":"create_task","title":"Bayar listrik","project":"Rumah","status":"In Progress","priority":"mendesak","due":"2026-12-28 09:30","repeat":"monthly","parts":["Cek tagihan","Transfer"]}"#,
    ));
    assert_eq!((made.status.as_deref(), made.priority.as_deref()), (Some("in_progress"), Some("urgent")));
    assert_eq!((at(made.due).as_str(), made.repeat.as_deref()), ("2026-12-28 09:30", Some("monthly")));
    assert_eq!((made.project.as_deref(), made.parts.len()), (Some("Rumah"), 2));
    let whole = task(one(r#"{"do":"task","title":"A","due":"2026-12-28"}"#));
    assert_eq!(at(whole.due), "2026-12-28 12:00");
    let zoned = task(one(r#"{"do":"task","title":"A","due":"2026-12-28T09:00:00Z"}"#));
    assert_eq!(Local.timestamp_opt(zoned.due.unwrap(), 0).unwrap().naive_utc().hour(), 9);
    // A day that does not exist sets no date and says so.
    let odd = task(one(r#"{"do":"task","title":"A","due":"2026-02-31"}"#));
    assert_eq!((odd.due, odd.odd.as_deref()), (None, Some("2026-02-31")));
}

#[test]
fn a_change_holds_only_what_was_asked() {
    let Order::Change { task, to } = one(r##"{"do":"change","task":"#12","status":"selesai"}"##) else { panic!() };
    assert_eq!((task, to), (Pick::Id(12), Change { status: Some("done".into()), ..Default::default() }));
    let Order::Change { task, to } = one(r#"{"do":"update_task","task":"Bayar listrik","due":null}"#) else { panic!() };
    assert_eq!((task, to.due), (Pick::Named("Bayar listrik".into()), Some(None)));
    let Order::Change { to, .. } = one(r#"{"do":"task","id":7,"title":"Baru"}"#) else { panic!() };
    assert_eq!(to.title.as_deref(), Some("Baru"));
    assert!(matches!(one(r#"{"do":"change","task":12}"#), Order::Unread(_)));
    for line in [r#"{"do":"delete","task":4}"#, r#"{"do":"delete_task","id":4}"#, r#"{"do":"delete","what":"task","id":4}"#] {
        assert_eq!(one(line), Order::Delete { what: Item::Task, pick: Pick::Id(4) }, "{line}");
    }
}

#[test]
fn slips_in_the_json_do_not_lose_a_request() {
    // A list, a trailing comma, a comma between lines, and real line breaks inside a string.
    let (said, orders) = split(
        "Siap.\n\n```vestra\n[{\"do\":\"task\",\"title\":\"A\"},\n {\"do\":\"task\",\"title\":\"B\",},]\n{\"do\":\"task\",\"title\":\"C\"},\n{\"do\":\"note\",\"title\":\"D\",\"body\":\"satu\n- \\\"dua\\\"\ttiga\"}\n```\n\nSelesai.",
    );
    assert_eq!(said, "Siap.\n\n\nSelesai.");
    assert_eq!(orders.len(), 4, "{orders:?}");
    let Order::Note { body, .. } = &orders[3] else { panic!("{orders:?}") };
    assert_eq!(body, "satu\n- \"dua\"\ttiga");
}

#[test]
fn a_block_without_its_name_or_fence_still_counts() {
    for reply in [
        "Oke.\n```json\n{\"do\":\"task\",\"title\":\"A\"}\n```",
        "Oke.\n```\n{\"do\":\"task\",\"title\":\"A\"}\n```",
        "Oke.\n```Vestra {\"do\":\"task\",\"title\":\"A\"}\n```",
        "Oke.\n~~~vestra\n{\"do\":\"task\",\"title\":\"A\"}\n~~~",
        "Oke.\n{\"do\":\"task\",\"title\":\"A\"}",
        "Oke.\n```vestra\n{\"do\":\"task\",\"title\":\"A\"}",
    ] {
        let (said, orders) = split(reply);
        assert_eq!((said.as_str(), orders.len()), ("Oke.", 1), "{reply}");
    }
}

#[test]
fn code_the_user_asked_for_stays_in_the_answer() {
    for reply in [
        "Contoh:\n```json\n{\"name\":\"Vestra\",\"title\":\"A\"}\n```\nItu saja.",
        "```rust\nlet a = [1, 2];\n```",
        "Tidak ada blok, cuma {kurung} dan [daftar].",
        "```mermaid\ngraph TD\nA-->B",
        "[1] sumber\n[2] sumber",
    ] {
        assert_eq!(split(reply), (reply.to_owned(), Vec::new()));
    }
}

#[test]
fn what_cannot_be_read_is_reported_and_the_rest_still_runs() {
    let (_, orders) = split("```vestra\n{\"do\":\"task\",\"title\":\"A\"\n{\"do\":\"task\",\"title\":\"B\"}\n{\"do\":\"fly\"}\n```");
    assert!(orders.iter().any(|o| matches!(o, Order::Task(t) if t.title == "B")), "{orders:?}");
    assert_eq!(orders.iter().filter(|o| matches!(o, Order::Unread(_))).count(), 2, "{orders:?}");
}

#[test]
fn a_look_names_one_place() {
    for (line, look) in [
        (r#"{"do":"read","folder":"Documents"}"#, Look::Folder("Documents".into())),
        (r#"{"do":"list_folder","path":"D:/Kerja"}"#, Look::Folder("D:/Kerja".into())),
        (r#"{"do":"read","find":"anggaran 2026","folder":"Documents"}"#, Look::Find { words: "anggaran 2026".into(), folder: Some("Documents".into()) }),
        (r#"{"do":"find_files","words":"anggaran"}"#, Look::Find { words: "anggaran".into(), folder: None }),
        (r#"{"do":"read","file":"D:\\Kerja\\a.pdf"}"#, Look::File("D:\\Kerja\\a.pdf".into())),
        (r#"{"do":"read","computer":true}"#, Look::Computer),
        (r#"{"do":"read","page":"router"}"#, Look::Page("router".into())),
        (r#"{"do":"open_page","url":"http://192.168.1.1/status"}"#, Look::Page("http://192.168.1.1/status".into())),
    ] {
        assert_eq!(one(line), Order::Look(look), "{line}");
    }
    assert!(matches!(one(r#"{"do":"read"}"#), Order::Unread(_)));
}

#[test]
fn memory_and_searches_are_plain_words() {
    assert_eq!(one(r#"{"do":"remember","fact":"Suka jawaban singkat"}"#), Order::Remember("Suka jawaban singkat".into()));
    assert_eq!(one(r#"{"do":"forget","fact":"Suka teh"}"#), Order::Forget("Suka teh".into()));
    let found = one(r#"{"do":"search","words":["a","b","c","d","e","f","g"]}"#);
    assert!(matches!(found, Order::Search(words) if words.len() == MOST));
    assert_eq!(one(r#"{"do":"search","query":"kurs hari ini"}"#), Order::Search(vec!["kurs hari ini".into()]));
}
