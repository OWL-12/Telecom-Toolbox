use application::{ImportRepository, checksum, enqueue, open_stable};
use rusqlite::Connection;
use std::{fs, path::Path, sync::Arc, time::Duration};
use storage_sqlite::Store;

fn database(root: &Path) -> Connection {
    Connection::open(root.join("workspace.sqlite")).unwrap()
}

fn key(root: &Path, id: i64) -> std::path::PathBuf {
    let name: String = database(root)
        .query_row("SELECT file_key FROM jobs WHERE id=?1", [id], |r| r.get(0))
        .unwrap();
    root.join(name)
}

#[test]
fn import_restart_dedup_preview_and_isolation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = root.join("模拟 日志.log");
    let data = vec![b'x'; domain::PAGE_BYTES + 9];
    fs::write(&source, &data).unwrap();
    let store = Arc::new(Store::open(root).unwrap());
    assert_eq!(store.create_case(" "), Err("invalid_title"));
    let case = store.create_case(" 测试 ").unwrap();
    let other = store.create_case("相互隔离").unwrap();
    for expected in ["completed", "duplicate"] {
        enqueue(store.clone(), case, &source).unwrap();
        for _ in 0..500 {
            if Arc::strong_count(&store) == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let jobs = store.jobs(case, None).unwrap();
        assert_eq!(jobs[0].state, expected);
        assert_eq!(jobs[0].sha256.as_deref(), Some(checksum(&data).as_str()));
    }
    assert_eq!(fs::read(&source).unwrap(), data);
    drop(store);
    let store = Store::open(root).unwrap();
    let jobs = store.jobs(case, None).unwrap();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].artifact, jobs[1].artifact);
    let id = jobs[0].artifact.unwrap();
    assert_eq!(store.cases(false, None).unwrap()[1].files, 1);
    assert_eq!(
        store.preview(case, id, 0).unwrap().text.len(),
        domain::PAGE_BYTES
    );
    assert_eq!(store.preview(case, id, 16384).unwrap().text, "xxxxxxxxx");
    assert_eq!(store.preview(other, id, 0).unwrap_err(), "missing");
    assert_eq!(store.preview(case, id, 20000).unwrap_err(), "offset");
    store.archive(case, true).unwrap();
    assert_eq!(store.cases(true, None).unwrap()[0].title, "测试");
    assert_eq!(store.begin(case, "demo", 0), Err("inactive"));
    store.archive(case, false).unwrap();
    drop(store);
    let managed = key(root, jobs[1].id);
    fs::write(&managed, vec![b'y'; data.len()]).unwrap();
    let store = Store::open(root).unwrap();
    assert_eq!(store.preview(case, id, 0).unwrap_err(), "integrity");
    fs::remove_file(managed).unwrap();
    assert_eq!(
        store.jobs(case, None).unwrap()[0].error.as_deref(),
        Some("missing")
    );
    assert_eq!(fs::read(source).unwrap(), data);
}

#[test]
fn cancellation_and_restart_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = Store::open(root).unwrap();
    assert!(matches!(Store::open(root), Err("workspace_busy")));
    let case = store.create_case("test").unwrap();
    let id = store.begin(case, "input", 4).unwrap();
    assert_eq!(store.begin(case, "another", 4), Err("busy"));
    assert_eq!(store.archive(case, true), Err("busy"));
    let source = root.join("source");
    fs::write(&source, b"data").unwrap();
    store.cancel(id).unwrap();
    let code = store
        .copy(id, open_stable(&source).unwrap(), 4)
        .unwrap_err();
    assert_eq!(code, "cancelled");
    store.fail(id, code).unwrap();
    assert!(!key(root, id).with_extension("part").exists());
    let unfinished = store.begin(case, "input", 4).unwrap();
    let part = key(root, unfinished).with_extension("part");
    fs::write(&part, b"da").unwrap();
    drop(store);
    let store = Store::open(root).unwrap();
    assert!(!part.exists());
    assert_eq!(
        store.jobs(case, None).unwrap()[0].error.as_deref(),
        Some("interrupted")
    );
    let pending = store.begin(case, "input", 4).unwrap();
    let published = key(root, pending);
    fs::write(&published, b"data").unwrap();
    drop(store);
    let store = Store::open(root).unwrap();
    assert_eq!(
        store.jobs(case, None).unwrap()[0].error.as_deref(),
        Some("orphan")
    );
    assert_eq!(fs::read(published).unwrap(), b"data");
    assert_eq!(store.cases(false, None).unwrap()[0].files, 0);
}

#[test]
fn rejects_modified_and_future_migrations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    drop(Store::open(root).unwrap());
    database(root)
        .execute("UPDATE schema_migrations SET checksum='bad'", [])
        .unwrap();
    assert!(matches!(Store::open(root), Err("schema_mismatch")));
    database(root)
        .pragma_update(None, "user_version", 2)
        .unwrap();
    assert!(matches!(Store::open(root), Err("schema_version")));
}

#[test]
fn empty_file_and_stable_case_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let case = store.create_case("first").unwrap();
    for _ in 0..100 {
        store.create_case("sample").unwrap();
    }
    let page = store.cases(false, None).unwrap();
    assert_eq!(page.len(), 100);
    let last = store.cases(false, Some(page.last().unwrap().id)).unwrap();
    assert_eq!(last[0].id, case);
    let source = dir.path().join("empty");
    fs::write(&source, []).unwrap();
    let job = store.begin(case, "empty", 0).unwrap();
    store.copy(job, open_stable(&source).unwrap(), 0).unwrap();
    let id = store.jobs(case, None).unwrap()[0].artifact.unwrap();
    assert_eq!(store.preview(case, id, 0).unwrap().end, "0");
}
