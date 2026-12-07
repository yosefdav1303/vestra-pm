use super::*;

#[test]
fn tauri_chats_keep_their_title_folder_and_turns() {
    let old = r#"{"chats":[{"id":7,"title":"Vendor","at":1,"folder":"Work","messages":[
        {"id":1,"role":"user","text":"hi"},{"id":2,"role":"assistant","text":"hello","meta":{}}]}],
        "archived":[{"id":3,"title":"Old","at":1,"messages":[]}],"activeId":7,"folders":["Work"]}"#;
    let new = convert(old).unwrap();
    assert_eq!(new["folders"], json!(["Work"]));
    assert_eq!(new["chats"][0]["id"], 7);
    assert_eq!(new["chats"][0]["folder"], "Work");
    assert_eq!(
        new["chats"][0]["turns"],
        json!([[true, "hi"], [false, "hello"]])
    );
    assert_eq!(new["archived"][0]["title"], "Old");
    let chats = super::super::assistant::read_chats(&new);
    assert_eq!(
        chats[0].turns,
        vec![(true, "hi".to_owned()), (false, "hello".to_owned())]
    );
}

#[test]
fn a_broken_file_is_not_taken() {
    assert!(convert("{\"chats\":3}").is_none());
    assert!(convert("not json").is_none());
}
