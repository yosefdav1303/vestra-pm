//! A model and a web that tests serve on this computer. The real chat runs against them, so a
//! request is judged by what left the app and not by an answer that happens to be right.

use super::assistant;
use super::assistant_web::SERVED;
use super::migration_gate_tests::start;
use crate::App;
use crate::bots::ModelRef;
use rune::TextEdit;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One request that reached the model.
pub(super) struct Call {
    body: serde_json::Value,
    pub(super) reply: Sender<String>,
}

impl Call {
    pub(super) fn model(&self) -> &str {
        self.body["model"].as_str().unwrap()
    }
    pub(super) fn system(&self) -> &str {
        self.body["messages"][0]["content"].as_str().unwrap()
    }
    pub(super) fn prompt(&self) -> &str {
        self.body["messages"][1]["content"].as_str().unwrap()
    }
    pub(super) fn all(&self) -> String {
        self.body.to_string()
    }
}

/// Hands each request to the test and answers only when the test says so.
pub(super) fn receiver() -> (String, Receiver<Call>) {
    receiver_inner(false)
}

pub(super) fn receiver_with_usage() -> (String, Receiver<Call>) { receiver_inner(true) }

fn receiver_inner(usage:bool) -> (String, Receiver<Call>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (calls, inbox) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let calls = calls.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut size, mut line) = (0, String::new());
                while reader.read_line(&mut line).unwrap() > 2 {
                    let lower = line.to_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        size = value.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                let (reply, words) = channel::<String>();
                let body:serde_json::Value = serde_json::from_slice(&body).unwrap();
                let model=body["model"].clone();
                if calls.send(Call { body, reply }).is_err() {
                    return;
                }
                let Ok(words) = words.recv() else { return };
                let data = if usage {serde_json::json!({"model":model,"prompt_eval_count":60,"eval_count":20,"choices":[{"message":{"content":words},"finish_reason":"stop"}]})}else{serde_json::json!({"choices":[{"message":{"content":words}}]})}.to_string();
                let mut stream = stream;
                write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{data}", data.len()).ok();
            });
        }
    });
    (base, inbox)
}

pub(super) fn write(app: &mut App, key: &str, value: &str) {
    app.store
        .write(|db| vestra_core::write_setting(db, key, value))
        .unwrap();
}

/// Opens a workspace whose shared provider was set up before bots had models of their own.
pub(super) fn open_with(dir: &tempfile::TempDir, base: &str, model: &str) -> App {
    let db = rusqlite::Connection::open(vestra_core::database_path(dir.path())).unwrap();
    for (key, value) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base),
        ("provider.model", model),
    ] {
        vestra_core::write_setting(&db, key, value).unwrap();
    }
    // This is a fresh synthetic model test workspace, not a history migration fixture.
    // Its starting timeline is empty; history migration has dedicated tests.
    db.execute("DELETE FROM settings WHERE key = 'native.chats'", []).unwrap();
    std::mem::drop(db);
    start()
}

pub(super) fn give(app: &mut App, bot: i64, base: &str, model: &str) {
    let to = ModelRef {
        provider: "custom".into(),
        via: "custom".into(),
        model: model.into(),
        base: Some(base.into()),
    };
    super::bot_view::change(app, |fleet, db| fleet.set_model(db, bot, Some(&to))).unwrap();
}

pub(super) fn submit(app: &mut App, words: &str) {
    app.chat.prompt = TextEdit::new(words);
    assistant::ask(app, false);
}

pub(super) fn next(inbox: &Receiver<Call>) -> Call {
    inbox.recv_timeout(Duration::from_secs(20)).expect("a request")
}

pub(super) fn nothing(inbox: &Receiver<Call>) {
    assert!(inbox.recv_timeout(Duration::from_millis(400)).is_err());
}

pub(super) fn settle(app: &mut App, mut done: impl FnMut(&App) -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done(app) {
        assert!(Instant::now() < until, "no answer landed: {:?}", app.chat.error);
        assistant::poll_chat(app, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn answer(app: &mut App, call: &Call, words: &str) {
    call.reply.send(words.into()).unwrap();
    settle(app, |app| !app.chat.busy());
    assert_eq!(app.chat.error, None);
}

/// Sends a message, gives the model's one reply, and hands back what the model was told.
pub(super) fn talk(app: &mut App, inbox: &Receiver<Call>, words: &str, reply: &str) -> Call {
    submit(app, words);
    let call = next(inbox);
    answer(app, &call, reply);
    call
}

pub(super) fn last(app: &App) -> &str {
    &app.chat.thread.last().unwrap().1
}

/// Search pages and articles, with the words that were searched for and the pages opened.
pub(super) struct Web {
    asked: Arc<Mutex<Vec<String>>>,
    opened: Arc<Mutex<Vec<String>>>,
}

impl Web {
    /// One article for every search.
    pub(super) fn serve(article: &'static str) -> Self {
        Self::pages(vec![("", article)])
    }

    /// An article for each search that holds its word. Other searches find nothing.
    pub(super) fn pages(pages: Vec<(&'static str, &'static str)>) -> Self {
        let (asked, opened): (Arc<Mutex<Vec<String>>>, Arc<Mutex<Vec<String>>>) = Default::default();
        let (seen, went) = (asked.clone(), opened.clone());
        *SERVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(move |url: url::Url| {
            let words = url.query_pairs().find(|(key, _)| key == "q").map(|(_, words)| words.into_owned());
            let body = match words {
                Some(words) => {
                    let found = pages.iter().position(|(word, _)| words.contains(word));
                    seen.lock().unwrap().push(words);
                    found.map_or_else(
                        || "<p>No results</p>".to_owned(),
                        |at| {
                            let text = scraper::Html::parse_fragment(pages[at].1);
                            let title: String = text.root_element().text().collect::<Vec<_>>().join(" ");
                            let title: String = title.chars().take(90).collect();
                            format!(r#"<div class="result"><a class="result__a" href="https://tugu.example/{at}">{title}</a></div>"#)
                        },
                    )
                }
                None => {
                    went.lock().unwrap().push(url.to_string());
                    let at = url.path().trim_start_matches('/').parse::<usize>();
                    at.ok().and_then(|at| pages.get(at)).map_or("", |(_, article)| *article).to_owned()
                }
            };
            Ok((url, body))
        }));
        Web { asked, opened }
    }

    pub(super) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    pub(super) fn opened(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        *SERVED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
