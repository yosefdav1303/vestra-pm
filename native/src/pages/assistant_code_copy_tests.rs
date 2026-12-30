use rune::Runtime;

const SQL: &str = "SELECT name,\n    value\nFROM sample;";
const SCRIPT: &str = "def sum_values():\n\treturn 1 + 2\n";

#[test]
fn each_code_block_in_a_real_bot_reply_copies_its_own_exact_payload() {
    let root=tempfile::tempdir().unwrap();
    let mut app=crate::test_app(root.path());
    super::super::bot_view::load(&mut app);
    app.store.write(|db| vestra_core::create_task(db,"QA task".into(),String::new(),"medium".into(),None,None)).unwrap();
    app.page=crate::Page::Assistant;
    // The Python block has one deliberate trailing blank line before the closing fence.
    let reply=format!("First query:\n\n```sql\n{SQL}\n```\n\n| Field | Value |\n|---|---|\n| Count | 1 |\n\nSecond example:\n\n```python\n{SCRIPT}\n```");
    app.chat.thread=vec![(true,"synthetic code fixture".into()),(false,reply)];
    let original=app.chat.thread.clone();
    let mut rt=Runtime::new(app,crate::view,(1280.,900.),rune::Env::new(true,1.0));
    let board=rune::clipboard::memory();
    rt.use_clipboard(&board);
    for _ in 0..5 {rt.frame(1./60.);}
    for (key,expected) in [("chat-code-copy-1-0-0",SQL),("chat-code-copy-1-2-0",SCRIPT)] {
        let button=rt.elements().into_iter().find(|el|el.key.as_deref()==Some(key)&&!el.exiting)
            .unwrap_or_else(||panic!("missing per-code-block Copy control {key}"));
        let(x,y)=(button.rect[0]+button.rect[2]/2.,button.rect[1]+button.rect[3]/2.);
        rt.pointer_move(x,y);rt.pointer_down(x,y);rt.pointer_up(x,y);
        for _ in 0..3 {rt.frame(1./60.);}
        assert_eq!(board.text().as_deref().map(String::as_str),Some(expected));
        assert!(rt.state.chat.said.is_some(), "copy feedback shown");
    }
    let table=rt.elements().into_iter().find(|el|el.key.as_deref()==Some("chat-table-copy-1-0")).unwrap();
    let(x,y)=(table.rect[0]+table.rect[2]/2.,table.rect[1]+table.rect[3]/2.);
    rt.pointer_move(x,y);rt.pointer_down(x,y);rt.pointer_up(x,y);
    for _ in 0..3 {rt.frame(1./60.);}
    assert_eq!(board.text().as_deref().map(String::as_str),Some("Field\tValue\nCount\t1"));
    assert_eq!(rt.state.chat.thread,original);
}
