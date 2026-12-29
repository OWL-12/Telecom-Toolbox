use domain::Experience;
use storage_sqlite::Store;

#[test]
fn local_notes_survive_restart_and_reject_stale_edits() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let mut note = Experience {
        id: None,
        revision: 0,
        updated: 0,
        topic: "NO_ANSWER".into(),
        symptom: "超时".into(),
        cause: "拨号计划".into(),
        solution: "检查 SIP 响应\n重新拨测".into(),
    };
    let id = store.save_experience(&note).unwrap();
    note.topic = "桥接失败".into();
    for _ in 0..12 {
        store.save_experience(&note).unwrap();
    }
    drop(store);
    let store = Store::open(dir.path()).unwrap();
    assert_eq!(store.experiences("桥接失败", "", 1).unwrap().len(), 2);
    assert!(store.experiences("", "%", 0).unwrap().is_empty());
    let mut rows = store.experiences("NO_ANSWER", "sip", 0).unwrap();
    assert_eq!(rows.len(), 1);
    let mut first = rows.pop().unwrap();
    assert_eq!(first.id, Some(id));
    first.cause = "条件匹配错误".into();
    store.save_experience(&first).unwrap();
    assert_eq!(store.save_experience(&first), Err("experience_changed"));
    assert_eq!(store.experiences("", "匹配错误", 0).unwrap().len(), 1);
    note.solution = " ".into();
    assert_eq!(store.save_experience(&note), Err("experience_invalid"));
}
