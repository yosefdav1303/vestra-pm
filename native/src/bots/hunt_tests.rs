use super::*;

fn hunt() -> Hunt {
    let words = |list: &[&str]| list.iter().map(|word| (*word).to_owned()).collect();
    Hunt { about: words(&["IT", "Treasury"]), first: words(&["BA", "OPICS"]), place: "Indonesia".into(), ..Hunt::default() }
}

fn at(day: u32, hour: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 12, day, hour, 45, 0).unwrap()
}

fn job(id: &str, title: &str, org: &str, url: &str) -> Listing {
    Listing {
        url: url.into(),
        ids: vec![id.into()],
        title: title.into(),
        org: org.into(),
        place: "Jakarta".into(),
        country: "ID".into(),
        published: Some("2026-12-10".into()),
        text: format!("{title} treasury system OPICS SQL"),
        official: true,
        ..Listing::default()
    }
}

fn seen(listing: Listing) -> Check {
    Check { url: listing.url.clone(), seen: Ok(listing) }
}

fn bank(number: usize) -> Listing {
    job(&format!("BA-{number}"), &format!("Treasury Analyst {number}"), "Bank Contoh", &format!("https://karier.bankcontoh.example/ba-{number}"))
}

fn first(checks: &[Check]) -> Vec<Find> {
    compare(Vec::new(), checks, &hunt(), true, None, at(28, 8)).finds
}

fn next(held: Vec<Find>, checks: &[Check], day: u32) -> Compared {
    compare(held, checks, &hunt(), false, Some(at(day - 1, 8).timestamp_millis()), at(day, 8))
}

#[test]
fn the_same_opening_on_two_pages_is_one_and_the_order_of_pages_says_nothing() {
    let mut portal = bank(1);
    portal.url = "https://portal.example/lowongan/991?utm_source=x".into();
    portal.official = false;
    let checks = vec![seen(portal), seen(bank(1)), seen(bank(2)), seen(bank(3))];
    let finds = first(&checks);
    assert_eq!(finds.len(), 3);
    assert_eq!(finds[0].link(), "https://karier.bankcontoh.example/ba-1", "the employer's page comes first");
    assert_eq!(finds[0].links.len(), 2);
    let turned: Vec<Check> = checks.into_iter().rev().collect();
    let again = next(finds.clone(), &turned, 29);
    assert!(again.events.is_empty() && again.finds.len() == 3 && again.unsure == 0);
    assert_eq!(again.finds[0].verified, at(29, 8).timestamp_millis());
    assert_eq!(again.finds[0].found, at(28, 8).timestamp_millis());
}

#[test]
fn two_jobs_with_one_title_stay_two_and_say_that_they_may_be_one() {
    let mut other = bank(1);
    other.ids = vec!["BA-77".into()];
    other.url = "https://portal.example/lowongan/77".into();
    other.official = false;
    let finds = first(&[seen(bank(1)), seen(other)]);
    assert_eq!(finds.len(), 2);
    assert_eq!(finds[1].twin.as_deref(), Some("https://karier.bankcontoh.example/ba-1"));
    // The same number at another company is another opening.
    let mut far = bank(1);
    far.org = "Bank Lain".into();
    far.url = "https://karier.banklain.example/1".into();
    assert_eq!(first(&[seen(bank(1)), seen(far)]).len(), 2);
}

#[test]
fn new_old_changed_closed_and_reopened_are_told_apart() {
    let mut fresh = bank(4);
    fresh.published = Some("2026-12-30".into());
    let mut late = bank(1);
    late.closes = Some("2027-01-05".into());
    late.place = "Bandung".into();
    let mut over = bank(2);
    over.shut = Some("Lowongan ini sudah ditutup.".into());
    let checks = [seen(fresh), seen(bank(5)), seen(late), seen(over.clone()), seen(bank(3))];
    let day = next(first(&[seen(bank(1)), seen(bank(2)), seen(bank(3))]), &checks, 30);
    let kinds: Vec<_> = day.events.iter().map(|event| (day.finds[event.find].ids[0].as_str(), event.kind.clone())).collect();
    let changed = vec![
        (Field::Closes, String::new(), "2027-01-05".to_owned()),
        (Field::Place, "Jakarta".to_owned(), "Bandung".to_owned()),
    ];
    assert_eq!(kinds[..2], [("BA-4", Kind::Published), ("BA-5", Kind::Found)]);
    assert_eq!(kinds[2..], [("BA-1", Kind::Changed(changed)), ("BA-2", Kind::Closed)]);
    assert_eq!(day.finds[1].evidence().unwrap().words, "Lowongan ini sudah ditutup.");

    // Told once. The next day it is still closed, then it opens again.
    let quiet = next(day.finds, &[seen(over), seen(bank(3))], 31);
    assert!(quiet.events.is_empty());
    let open = compare(quiet.finds, &[seen(bank(2))], &hunt(), false, None, at(31, 12));
    assert_eq!(open.events.iter().map(|event| event.kind.clone()).collect::<Vec<_>>(), [Kind::Reopened]);
}

#[test]
fn a_page_that_does_not_answer_closes_nothing() {
    let held = first(&[seen(bank(1)), seen(bank(2))]);
    for why in [Why::Silent, Why::Refused, Why::Gone, Why::Unclear] {
        let check = Check { url: bank(1).url, seen: Err(why) };
        let day = next(held.clone(), &[check, seen(bank(2))], 31);
        assert!(day.events.is_empty() && day.unsure == 1, "{why:?}");
        assert_eq!((day.finds[0].state, day.finds[0].verified), (State::Open, at(28, 8).timestamp_millis()));
        assert_eq!(day.finds[0].title, "Treasury Analyst 1");
    }
}

#[test]
fn the_employer_decides_against_a_portal_that_still_shows_the_job() {
    let mut portal = bank(1);
    portal.url = "https://portal.example/1".into();
    portal.official = false;
    let held = first(&[seen(bank(1)), seen(portal.clone())]);
    let mut over = bank(1);
    over.shut = Some("Posisi ini telah terisi".into());
    let day = next(held.clone(), &[seen(portal.clone()), seen(over)], 30);
    assert_eq!(day.events[0].kind, Kind::Closed);
    // The other way round the portal's word is not enough.
    portal.shut = Some("Iklan berakhir".into());
    assert!(next(held, &[seen(portal), seen(bank(1))], 30).events.is_empty());
}

#[test]
fn transport_systems_cash_work_and_excluded_words_stay_off_the_list() {
    let fits = |title: &str, text: &str| {
        let listing = Listing { title: title.into(), text: text.into(), country: "Indonesia".into(), ..Listing::default() };
        hunt().points(&listing)
    };
    assert!(fits("TMS Implementation Analyst", "Transportation management system for our fleet and treasury of routes").is_none());
    assert!(fits("Treasury Staff", "Petty cash, kas operasional and bank deposits. Uses a system.").is_none());
    assert!(fits("Treasury Dealer", "Trades foreign exchange for clients").is_none(), "no work on systems");
    assert!(fits("Treasury Application Support", "Cash management team, runs Murex").is_some());
    assert!(fits("Marketing Analyst", "Makes it easy to understand").is_none());
    let ba = fits("Business Analyst Treasury", "OPICS upgrade, UAT").unwrap();
    let qa = fits("QA Treasury", "Murex testing").unwrap();
    assert!(ba > qa, "{ba} {qa}");
    let without = Hunt { without: vec!["magang".into()], ..hunt() };
    let intern = Listing { title: "Magang IT Treasury".into(), text: "SQL".into(), ..Listing::default() };
    assert!(without.points(&intern).is_none());
    let abroad = Listing { title: "IT Treasury Analyst".into(), text: "SQL".into(), country: "SG".into(), place: "Singapore".into(), ..Listing::default() };
    assert!(hunt().points(&abroad).is_none());
}

#[test]
fn an_opening_that_does_not_fit_is_not_read_every_day_and_a_known_number_is_no_news() {
    let mut other = bank(9);
    other.title = "Security Guard".into();
    other.text = "Keeps the office safe".into();
    let held = first(&[seen(bank(1)), seen(other)]);
    assert_eq!(held[1].state, State::Aside);
    let links = again(&held, i64::MAX, at(29, 8).timestamp_millis());
    assert_eq!(links, ["https://karier.bankcontoh.example/ba-1"]);
    let knows = Hunt { ids: vec!["ba-5".into()], ..hunt() };
    let day = compare(held, &[seen(bank(5))], &knows, false, None, at(29, 8));
    assert!(day.events.is_empty() && day.finds.len() == 3);
}

#[test]
fn the_list_survives_being_written_and_read_again() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE bot_jobs(id INTEGER PRIMARY KEY); INSERT INTO bot_jobs VALUES(1),(2);").unwrap();
    migrate(&db).unwrap();
    migrate(&db).unwrap();
    let now = at(28, 8).timestamp_millis();
    keep(&db, 1, &first(&[seen(bank(1)), seen(bank(2))]), now).unwrap();
    let held = list(&db, 1).unwrap();
    assert!(held.len() == 2 && held[0].id > 0 && list(&db, 2).unwrap().is_empty());
    let day = next(held, &[seen(bank(1)), seen(bank(2)), seen(bank(3))], 29);
    keep(&db, 1, &day.finds, now).unwrap();
    assert_eq!(list(&db, 1).unwrap().len(), 3);
    let memory_now = Memory { listed: Some(now), streak: 2, left: vec!["lowongan".into()], ..Memory::default() };
    remember(&db, 1, &memory_now).unwrap();
    assert_eq!(memory(&db, 1).unwrap(), memory_now);
    assert_eq!(memory(&db, 2).unwrap(), Memory::default());
    forget(&db, 1).unwrap();
    assert!(list(&db, 1).unwrap().is_empty());
}

#[test]
fn addresses_are_compared_without_what_only_counts_visitors() {
    assert_eq!(canonical("https://www.a.example/job/1/?utm_source=x&id=5#top"), "https://a.example/job/1/?id=5");
    assert_ne!(canonical("https://a.example/job?id=5"), canonical("https://a.example/job?id=6"));
    assert_eq!(iso_day("2027-01-05T23:59:00+07:00").as_deref(), Some("2027-01-05"));
    assert_eq!(iso_day("1970-01-01"), None);
}
