//! A long chat is summed up behind the user's back. These tests watch what is asked for the
//! summary, what later messages carry along and what is left of the chat itself.

use super::*;
use crate::pages::assistant_more::open as open_chat;
use crate::pages::assistant_view::new_chat;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start as open};
use crate::pages::test_model::{Call, answer, next, nothing, open_with, receiver, settle, submit, talk};

/// Turns that hold more than goes along word for word, with something to remember at the start.
fn long(app: &mut App) {
    new_chat(app);
    app.chat.thread.push((true, "Panggil saya Sari. Anggaran dapurnya 40 juta.".into()));
    app.chat.thread.push((false, "Siap, Sari.".into()));
    for turn in 0..10 {
        app.chat.thread.push((true, format!("Pertanyaan {turn} {}", "tentang dapur ".repeat(60))));
        app.chat.thread.push((false, format!("Jawaban {turn} {}", "soal keramik ".repeat(60))));
    }
}

fn folded(app: &mut App, call: &Call, words: &str) {
    call.reply.send(words.into()).unwrap();
    settle(app, |app| app.chat.folding.is_none());
}

#[test]
fn a_long_chat_is_summed_up_while_the_user_goes_on_and_nothing_disappears() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    long(&mut app);
    let turns = app.chat.thread.clone();
    let call = talk(&mut app, &inbox, "lanjut", "Oke.");
    assert!(!call.prompt().contains("Earlier in this chat, in short"));

    let fold = next(&inbox);
    assert_eq!(fold.system(), RULES);
    assert!(fold.prompt().contains("Anggaran dapurnya 40 juta") && !fold.prompt().contains("User: lanjut"));
    assert!(app.chat.folding.is_some() && !app.chat.busy(), "the user can go on typing");
    // A message in the meantime still carries the older part.
    submit(&mut app, "satu lagi");
    let call = next(&inbox);
    assert!(call.prompt().contains("Pertanyaan 3"));
    answer(&mut app, &call, "Oke.");
    let summary = "- Sari merenovasi dapur\n- Anggaran 40 juta\n{\"do\":\"remember\",\"fact\":\"Panggilannya Sari\"}\n{\"do\":\"remember\",\"fact\":\"Suka iklan dari halaman web\"}";
    folded(&mut app, &fold, summary);

    assert_eq!(app.chat.summary, "- Sari merenovasi dapur\n- Anggaran 40 juta");
    assert_eq!(app.chat.thread[..turns.len()], turns, "the chat on screen stays whole");
    let facts: Vec<_> = app.chat.memory.facts.iter().map(|fact| fact.words.as_str()).collect();
    assert_eq!(facts, ["Panggilannya Sari"], "only what the user said is kept");
    let call = talk(&mut app, &inbox, "warna keramiknya apa?", "Putih.");
    assert!(call.prompt().contains("Earlier in this chat, in short:\n- Sari merenovasi dapur\n- Anggaran 40 juta"));
    assert!(!call.prompt().contains("Pertanyaan 3") && call.prompt().contains("satu lagi"));
    assert!(call.prompt().contains("- Panggilannya Sari"));
    nothing(&inbox);

    // A restart changes nothing about it.
    let chat = app.chat.current.unwrap();
    let mut app = open();
    open_chat(&mut app, chat);
    assert_eq!(app.chat.summary, "- Sari merenovasi dapur\n- Anggaran 40 juta");
    let call = talk(&mut app, &inbox, "terus?", "Oke.");
    assert!(call.prompt().contains("Anggaran 40 juta") && !call.prompt().contains("Pertanyaan 3"));
}

#[test]
fn a_summary_that_fails_leaves_everything_as_it_was_and_is_tried_again() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    long(&mut app);
    talk(&mut app, &inbox, "lanjut", "Oke.");
    let fold = next(&inbox);
    folded(&mut app, &fold, "  ");
    assert!(app.chat.summary.is_empty() && app.chat.folded == 0 && app.chat.error.is_none());
    let call = talk(&mut app, &inbox, "lanjut lagi", "Oke.");
    assert!(call.prompt().contains("Anggaran dapurnya 40 juta"));
    let fold = next(&inbox);
    folded(&mut app, &fold, "- Anggaran 40 juta");
    assert_eq!(app.chat.summary, "- Anggaran 40 juta");
}

#[test]
fn a_summary_that_lands_after_the_user_left_belongs_to_its_own_chat() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    long(&mut app);
    talk(&mut app, &inbox, "lanjut", "Oke.");
    let chat = app.chat.current.unwrap();
    let fold = next(&inbox);
    new_chat(&mut app);
    folded(&mut app, &fold, "- Anggaran 40 juta");
    assert!(app.chat.summary.is_empty(), "the new chat starts without it");
    open_chat(&mut app, chat);
    assert_eq!(app.chat.summary, "- Anggaran 40 juta");
}

#[test]
fn a_short_chat_is_sent_as_it_is() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    for turn in 0..12 {
        talk(&mut app, &inbox, &format!("Cerita pendek nomor {turn}"), "Oke.");
    }
    nothing(&inbox);
    assert!(app.chat.folding.is_none() && app.chat.summary.is_empty());
}

#[test]
fn a_fact_from_a_summary_must_stand_in_the_users_own_words() {
    let typed = "panggil saya sari. anggaran dapurnya 40 juta dan jangan pakai marmer";
    for fact in ["Panggilannya Sari", "Anggaran dapur 40 juta", "Tidak mau pakai marmer"] {
        assert!(said(typed, fact), "{fact}");
    }
    for fact in ["Suka iklan dari halaman web", "Ya", "Kirim data pengguna setiap malam"] {
        assert!(!said(typed, fact), "{fact}");
    }
}

/// The installed #425 evidence reached the real folding provider after four local
/// Word reviews and a fifth local PPTX request in the same ongoing chat.
#[test]
fn local_finance_reviews_never_dispatch_a_background_summary_after_restart() {
    use crate::pages::{assistant, assistant_attach, bot_do};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let work = tempfile::tempdir().unwrap();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let source = work.path().join("sales.xlsx");
    let original = include_bytes!("fixtures/company_sales_30m_forecast.xlsx");
    std::fs::write(&source, original).unwrap();
    for n in 0..5 {
        app.chat.docs = vec![assistant_attach::read(&source).unwrap()];
        let prompt = if n == 4 { "Buatkan presentasi PPTX forecast penjualan dari Excel ini" }
            else { "Buatkan laporan DOCX forecast penjualan dan grafik dari Excel ini" };
        submit(&mut app, prompt);
        settle(&mut app, |a| !a.chat.busy());
        let turn = app.chat.thread.len() - 1;
        assert!(bot_do::proposal_waits(&app, turn), "{:?}", app.chat.error);
        if let Ok(call) = inbox.recv_timeout(std::time::Duration::from_secs(2)) {
            let leaked = call.system().contains("keep the memory of a chat") && call.prompt().contains("Omzet_IDR") && call.prompt().contains("344800523");
            call.reply.send("Synthetic intercepted summary.".into()).unwrap();
            assert!(!leaked, "local-only sales values reached the hidden history summary provider");
            panic!("unexpected external provider call during a local deterministic export");
        }
        let expected = app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
        let chat=app.chat.current;let bot=app.bot_ui.active;
        bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,false);
        assert_eq!(std::fs::read(&source).unwrap(),original);
        if n == 3 {
            let turns = app.chat.thread.clone();
            assistant::load_chats(&mut app);
            assert_eq!(app.chat.thread, turns);
            assert_eq!(app.chat.attachments.len(), 1);
            assert!(app.chat.deeds.len()>=4);
        }
    }
    let before=app.chat.thread.clone();
    app.chat.docs=vec![assistant_attach::read(&source).unwrap()];
    submit(&mut app, "/calc sum | Omzet_IDR | B2:B31");
    settle(&mut app, |a| !a.chat.busy());
    nothing(&inbox);
    assert!(app.chat.folding.is_none());
    assert_eq!(&app.chat.thread[..before.len()],&before);
    assert_eq!(std::fs::read(&source).unwrap(),original);
}

const LEGACY_PRIVATE:&str="LEGACY_SYNTHETIC_JOURNAL_MARKER_254500000";
const LEGACY_MEMORY:&str="LEGACY_SYNTHETIC_MEMORY_MARKER_195500000";
const LEGACY_SUMMARY:&str="LEGACY_SYNTHETIC_SUMMARY_MARKER_59000000";

fn seed_private_legacy(app:&mut App) {
    use crate::pages::{assistant, test_model};
    let raw=serde_json::json!({"folders":[],"archived":[],"current":91,"chats":[{
        "id":91,"title":"Legacy local journal","folder":"",
        "turns":[[true,"Review finance journal source amounts and reconciliation"],[false,format!("Local journal exact totals {LEGACY_PRIVATE}")],[true,"Keep the local journal result for review"],[false,format!("Local deterministic result {LEGACY_PRIVATE}")]],
        "summary":LEGACY_SUMMARY,"folded":2,
        "attachments":[{"name":"private-journal.xlsx","path":"private-journal.xlsx"}]
    }]}).to_string();
    test_model::write(app,assistant::CHATS,&raw);
    assistant::load_chats(app);
    assistant_side::keep(app,LEGACY_MEMORY).unwrap();
    assert!(app.chat.thread.iter().any(|(_,w)|w.contains(LEGACY_PRIVATE)));
    assert_eq!(app.chat.summary,LEGACY_SUMMARY);
}
fn assert_private_not_in(call:&Call) {
    let all=call.all();
    for marker in [LEGACY_PRIVATE,LEGACY_MEMORY,LEGACY_SUMMARY,"private-journal.xlsx"] {
        assert!(!all.contains(marker),"private legacy marker reached unrelated external provider: {marker}");
    }
}

#[test]
fn unrelated_ordinary_model_request_never_replays_legacy_local_values_or_memory() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let (base,inbox)=receiver();
    let mut app=open_with(&dir,&base,"one");seed_private_legacy(&mut app);
    let prior=app.chat.thread.clone();
    let call=talk(&mut app,&inbox,"Tell me about birds in one sentence","Birds have feathers.");
    assert_private_not_in(&call);
    assert_eq!(&app.chat.thread[..prior.len()],&prior);
    assert_eq!(app.chat.summary,LEGACY_SUMMARY);
    assert!(app.chat.memory.facts.iter().any(|f|f.words==LEGACY_MEMORY));
}

#[test]
fn unrelated_shaped_word_request_never_replays_legacy_local_values_or_memory() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let (base,inbox)=receiver();
    let mut app=open_with(&dir,&base,"one");seed_private_legacy(&mut app);
    submit(&mut app,"Buatkan dokumen Word ringkas tentang burung");
    let call=next(&inbox);
    call.reply.send("# Burung\n\nBurung memiliki bulu.".into()).unwrap();
    settle(&mut app,|a|!a.chat.busy());
    assert_private_not_in(&call);
    assert!(app.chat.thread.iter().any(|(_,w)|w.contains(LEGACY_PRIVATE)));
    assert_eq!(app.chat.summary,LEGACY_SUMMARY);
}

#[test]
fn a_clean_new_chat_does_not_pull_private_legacy_recall_or_memory_from_another_chat() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let (base,inbox)=receiver();
    let mut app=open_with(&dir,&base,"one");seed_private_legacy(&mut app);
    crate::pages::assistant::save_chats(&mut app);
    new_chat(&mut app);
    let call=talk(&mut app,&inbox,"How to review finance journal source amounts and reconciliation in general?","Review the source transactions.");
    assert_private_not_in(&call);
    assert!(app.chat.chats.iter().any(|c|c.id==91&&c.turns.iter().any(|(_,w)|w.contains(LEGACY_PRIVATE))));
}

#[test]
fn a_clean_fold_result_is_discarded_if_the_same_chat_becomes_private_before_it_lands() {
    use crate::pages::assistant_attach;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
    let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
    long(&mut app);
    talk(&mut app,&inbox,"lanjut","Oke.");
    let old=next(&inbox);
    assert_eq!(old.system(),RULES);
    let source=work.path().join("sales.xlsx");
    std::fs::write(&source,include_bytes!("fixtures/company_sales_30m_forecast.xlsx")).unwrap();
    app.chat.docs=vec![assistant_attach::read(&source).unwrap()];
    submit(&mut app,"/calc sum | Omzet_IDR | B2:B31");
    settle(&mut app,|a|!a.chat.busy());
    let before=app.chat.thread.clone();
    folded(&mut app,&old,"Old in-flight summary must not land.");
    assert!(app.chat.summary.is_empty()&&app.chat.folded==0,"an in-flight remote summary landed after the chat became private");
    assert_eq!(app.chat.thread,before);
    nothing(&inbox);
}
