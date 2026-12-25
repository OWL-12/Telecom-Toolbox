use application::{ImportRepository, open_stable};
use domain::logs::{LogQuery, Position};
use std::{
    fs,
    io::{Seek, SeekFrom},
};
use storage_sqlite::Store;

#[test]
fn filtered_event_seeks_to_verified_bytes_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = Store::open(root).unwrap();
    let case = store.create_case("日志回放").unwrap();
    let source = root.join("synthetic.log");
    let first = "2026-01-01 00:00:00 [DEBUG] 开始\r\n";
    let second = "2026-01-01 00:00:01 [ERR] mod_sofia.c:10 结束\r\n  附加信息";
    let input = format!("{first}{second}");
    fs::write(&source, &input).unwrap();
    let size = input.len() as u64;
    let job = store.begin(case, "synthetic.log", size).unwrap();
    store
        .copy(job, open_stable(&source).unwrap(), size)
        .unwrap();
    drop(store);
    let store = Store::open(root).unwrap();
    let artifact = store.jobs(case, None).unwrap()[0].artifact.unwrap();
    let query = LogQuery {
        merge: true,
        level: "ERR".into(),
        ..Default::default()
    };
    let page = store
        .with_verified(
            case,
            artifact,
            |_| Ok(()),
            |file, size| {
                file.seek(SeekFrom::Start(0)).unwrap();
                parser_freeswitch::page(file, size, Position::default(), &query, || Ok(()))
            },
        )
        .unwrap();
    assert_eq!(page.events.len(), 1);
    let event = &page.events[0];
    assert_eq!(event.start, first.len().to_string());
    assert_eq!(event.end, input.len().to_string());
    assert_eq!(event.message, "结束\n  附加信息");
    let original = store
        .preview(case, artifact, event.start.parse().unwrap())
        .unwrap();
    assert_eq!(original.text, second);
    assert_eq!(fs::read_to_string(source).unwrap(), input);
}
