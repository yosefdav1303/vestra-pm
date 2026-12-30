//! Actual Composer/approval acceptance for M2 Make. The RED revision deliberately
//! compiles using only the existing host APIs: the durable gallery record is missing.
use super::{assistant, assistant_attach, bot_do};
use super::migration_gate_tests::{ENV, fixture_workspace};
use super::test_model::{open_with, receiver, settle, submit};
use sha2::{Digest,Sha256};

fn items(app:&crate::App)->Vec<serde_json::Value>{
    app.store.setting("native.make.v1").map(|raw|serde_json::from_str(&raw).expect("valid durable Make ledger")).unwrap_or_default()
}
#[test]
fn m2_approved_local_excel_copy_enters_make_exactly_once_after_commit(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let root=fixture_workspace(); let work=tempfile::tempdir().unwrap();
    let (base,inbox)=receiver(); let mut app=open_with(&root,&base,"one");
    let source=work.path().join("journal.xlsx");
    let original=include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");
    std::fs::write(&source,original).unwrap();
    for approve in [false,true]{
        app.chat.docs=vec![assistant_attach::read(&source).unwrap()];
        submit(&mut app,"benerin file excel ini");
        settle(&mut app,|a|!a.chat.busy());
        assert!(inbox.try_recv().is_err());
        let turn=app.chat.thread.len()-1;
        assert!(bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
        assert!(items(&app).is_empty(),"preview must not enter Make");
        let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
        let chat=app.chat.current; let bot=app.bot_ui.active;
        bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,approve);
        if !approve{
            assert!(items(&app).is_empty(),"cancel must not enter Make");
            assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);
        }else{
            let output=work.path().join("journal_fixed.xlsx");
            assert!(output.is_file(),"existing exact approved receipt must save real copy");
            let ledger=items(&app);
            assert_eq!(ledger.len(),1,"approved committed output receipt must enter Make exactly once");
            let held=&ledger[0];
            assert_eq!(held["format"],"xlsx");
            assert_eq!(held["bot"],bot);
            assert_eq!(held["chat"],chat.unwrap());
            assert_eq!(held["turn"],turn);
            assert_eq!(held["name"],"journal_fixed.xlsx");
            assert_eq!(held["source_sha256"],format!("{:x}",Sha256::digest(original)));
            assert_eq!(held["output_sha256"],format!("{:x}",Sha256::digest(std::fs::read(output).unwrap())));
            assert!(held["created_at"].as_i64().is_some_and(|n|n>0));
            assert!(held["changes"].as_str().is_some_and(|x|x.contains("audited changes")));
            bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
            assistant::save_chats(&mut app);
            assistant::load_chats(&mut app);
            assert_eq!(items(&app),ledger,"repeat click/save/reopen cannot duplicate receipt");
        }
        assert_eq!(std::fs::read(&source).unwrap(),original);
    }
}
