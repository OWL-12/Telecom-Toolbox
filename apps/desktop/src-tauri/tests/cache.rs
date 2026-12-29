#[path = "../src/call_index.rs"]
mod call_index;
#[path = "../src/call_store.rs"]
mod call_store;
use application::{ImportRepository, open_stable};
use std::{fs, sync::Arc, time::Instant};
use storage_sqlite::Store;

impl call_store::Reader {
    fn search(&self, number: &str, minute: &str, page: usize) -> domain::Result<correlation::List> {
        self.filtered(
            &correlation::Filter {
                number: number.into(),
                minute: minute.into(),
                ..Default::default()
            },
            page,
        )
    }
}
fn input(n: usize) -> String {
    let mut text = String::new();
    for id in 0..n {
        let uuid = format!("aaaaaaaa-aaaa-4aaa-aaaa-{id:012x}");
        text.push_str(&format!(
            "{uuid} 2026-04-30 23:59:11 [INFO] Processing user <7001>->+{id:06} in context test\n"
        ));
        for _ in 0..110 {
            text.push_str(&format!("{uuid} Dialplan: synthetic-only payload\n"));
        }
        text.push_str(&format!(
            "{uuid} 2026-05-01 00:01:11 [NOTICE] Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n"
        ));
    }
    text
}
fn import(dir: &std::path::Path, text: &str) -> (Store, i64, i64) {
    let store = Store::open(dir).unwrap();
    let case = store.create_case("synthetic").unwrap();
    let file = dir.join("synthetic.log");
    fs::write(&file, text).unwrap();
    let job = store
        .begin(case, "synthetic.log", text.len() as u64)
        .unwrap();
    store
        .copy(job, open_stable(&file).unwrap(), text.len() as u64)
        .unwrap();
    let artifact = store.imported_artifact(case, job).unwrap();
    (store, case, artifact)
}
#[test]
fn backup_restore_keeps_original_and_rejects_damage() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    let original = base.join("workspace");
    let (store, case, id) = import(&original, "synthetic");
    store
        .save_experience(&domain::Experience {
            id: None,
            revision: 0,
            updated: 0,
            topic: "TEST".into(),
            symptom: "sample".into(),
            cause: "test".into(),
            solution: "fixed".into(),
        })
        .unwrap();
    let good = store.backup(base).unwrap();
    let bad = store.backup(base).unwrap();
    assert_ne!(good, bad);
    fs::write(bad.join("workspace.sqlite"), b"x").unwrap();
    assert_eq!(store.restore(&bad), Err("integrity"));
    assert!(!base.join("active-workspace.txt").exists());
    store.create_case("later").unwrap();
    store.restore(&good).unwrap();
    drop(store);
    let active = Store::open_active(base).unwrap();
    assert_eq!(active.preview(case, id, 0).unwrap().text, "synthetic");
    assert_eq!(
        active.experiences("TEST", "", 0).unwrap()[0].solution,
        "fixed"
    );
    assert_eq!(active.cases(false, None).unwrap().len(), 1);
    assert_eq!(
        Store::open(&original)
            .unwrap()
            .cases(false, None)
            .unwrap()
            .len(),
        2
    );
    active.restore(&good).unwrap();
    drop(active);
    assert!(Store::open_active(base).is_ok());
}
#[test]
fn repeated_calls_by_date_rank_and_midnight_match_memory() {
    let data = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa 2026-04-30 23:59:11 [INFO] Processing user <7001>->8001 in context one\n\
                bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb 2026-04-30 23:59:52 [INFO] Processing user <7001>->8002 in context two\n\
                cccccccc-cccc-4ccc-cccc-cccccccccccc 2026-05-01 00:01:00 [INFO] Dialplan: target 7001\n\
                dddddddd-dddd-4ddd-dddd-dddddddddddd 2026-05-01 23:59:52 [INFO] Processing user <7001>->8002 in context three\n\
                2026-04-30 23:59:00 [INFO] user=7001\n";
    let dir = tempfile::tempdir().unwrap();
    let (store, case, id) = import(dir.path(), data);
    let disk = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(disk.status, "built");
    let memory = call_index::scan(
        &mut std::io::Cursor::new(data),
        data.len() as u64,
        || Ok(()),
    )
    .unwrap();
    assert_eq!(disk.health().unwrap(), memory.health);
    let reopened = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(reopened.status, "reused");
    assert_eq!(reopened.health().unwrap(), memory.health);
    for (date, minute, until, expected) in [
        ("2026-04-30", "23:59", "00:01", vec![1, 0, 2]),
        ("2026-05-01", "", "", vec![3, 2]),
        ("", "23:59", "00:01", vec![3, 1, 0, 2]),
        ("2026-04-30", "00:00", "00:02", vec![]),
    ] {
        let filter = correlation::Filter {
            date: date.into(),
            minute: minute.into(),
            until: until.into(),
            number: "7001".into(),
            ..Default::default()
        };
        for list in [
            disk.filtered(&filter, 0).unwrap(),
            memory.filtered(&filter.search().unwrap(), 0).unwrap(),
        ] {
            assert_eq!(list.skipped, 1);
            assert_eq!(
                list.items.iter().map(|c| c.id).collect::<Vec<_>>(),
                expected
            );
        }
    }
    assert!(
        correlation::Filter {
            date: "2026-02-29".into(),
            ..Default::default()
        }
        .search()
        .is_err()
    );
}

#[test]
fn restart_search_and_hot_pages() {
    let dir = tempfile::tempdir().unwrap();
    let n = if std::env::var_os("TOOLBOX_CACHE_BENCH").is_some() {
        3000
    } else {
        30
    };
    let data = input(n).replacen(
        "Dialplan: synthetic-only payload",
        "Dialplan: secondary <00991234>",
        1,
    );
    let (store, case, id) = import(dir.path(), &data);
    let start = Instant::now();
    let reader = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(reader.status, "built");
    let first = start.elapsed();
    assert_eq!(reader.search("7001", "00:00", 1).unwrap().items[0].id, 25);
    assert_eq!(reader.search("7001", "00:02", 0).unwrap().total, 0);
    assert_eq!(reader.search("000007", "", 0).unwrap().total, 1);
    assert_eq!(
        reader
            .search("aaaaaaaa-aaaa-4aaa-aaaa-000000000007", "", 0)
            .unwrap()
            .items[0]
            .id,
        7
    );
    drop(reader);
    drop(store);
    let store = Store::open(dir.path()).unwrap();
    let start = Instant::now();
    let mut reader = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(reader.status, "reused");
    let result = reader.search("+00991234", "", 0).unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.items[0].body_hit.as_ref().unwrap().line, 2);
    assert_eq!(reader.search("991234", "", 0).unwrap().total, 0);
    assert_eq!(reader.search("", "", 0).unwrap().total, n);
    let restart = start.elapsed();
    let t = Instant::now();
    let call = reader.search("+000007", "23:59", 0).unwrap().items[0].id;
    let lookup = t.elapsed();
    let t = Instant::now();
    store.with_verified(case,id,|_|Ok(()),|f,_|{
    let spans=reader.report_page(call,false,1)?;
    let a=reader.events(f,call,false,1,||Ok(()))?;
    assert_eq!(spans[0].line,a[0].1.line);
    assert_eq!(a.len(),50);
    assert_eq!(a[0].1.line,7*112+51);
    let cold=t.elapsed();
    let t=Instant::now();
    let b=reader.events(f,call,false,1,||panic!("hot page must not reparse"))?;
    let hot=t.elapsed();
    assert_eq!(a[0].1.start,b[0].1.start);
    let keys=reader.events(f,call,true,0,||Ok(()))?;
    let tail=reader.events(f,call,false,2,||Ok(()))?;
    assert_eq!(keys.len(),2);
    assert_eq!(tail.len(),12);
    assert_eq!(keys[1].2,Some([2,0]));
    assert_eq!(tail[11].2,keys[1].2);
    assert_eq!(tail[11].1.start,keys[1].1.start);
    assert!(tail[0].2.is_none());
    for c in 0..9 {reader.events(f,c,false,0,||Ok(()))?;}
    assert!(matches!(reader.events(f,call,false,1,||Err("cancelled")),Err("cancelled")));
    println!("bytes={} calls={n} build={first:?} reopen_and_list={restart:?} lookup={lookup:?} first_page={cold:?} hot_page={hot:?}",data.len());
    Ok(())
 }).unwrap();
    assert!(matches!(
        call_store::open(&store, case + 1, id, false, || Ok(())),
        Err("missing")
    ));
}

#[test]
fn version_rollback_rebuild_and_integrity() {
    let dir = tempfile::tempdir().unwrap();
    let (store, case, id) = import(dir.path(), &input(2));
    assert!(matches!(
        call_store::open(&store, case, id, false, || Err("cancelled")),
        Err("cancelled")
    ));
    let mut old = store.call_cache(case, id, "old").unwrap();
    assert!(old.metadata().unwrap().is_none());
    old.publish(123, 456, |_| Ok(())).unwrap();
    let result = old.publish(0, 0, |w| {
        w.summary(1, "incomplete")?;
        Err("cancelled")
    });
    assert_eq!(result, Err("cancelled"));
    assert_eq!(old.metadata().unwrap(), Some((123, 456)));
    assert_eq!(old.search("", "", 0, |_| Some(0)).unwrap().0, 0);
    assert_eq!(
        call_store::open(&store, case, id, false, || Ok(()))
            .unwrap()
            .status,
        "built"
    );
    assert!(old.metadata().unwrap().is_none());
    assert_eq!(
        call_store::open(&store, case, id, true, || Ok(()))
            .unwrap()
            .status,
        "built"
    );
    drop(old);
    drop(store);
    let managed = fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .find(|e| e.file_name().len() == 32)
        .unwrap()
        .path();
    fs::write(&managed, vec![0; input(2).len()]).unwrap();
    let store = Store::open(dir.path()).unwrap();
    assert!(matches!(
        call_store::open(&store, case, id, false, || Ok(())),
        Err("integrity")
    ));
}

#[test]
fn automatic_import_and_duplicate_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(dir.path()).unwrap());
    let case = store.create_case("warm").unwrap();
    let file = dir.path().join("auto.log");
    fs::write(&file, input(1)).unwrap();
    for expected in ["built", "reused"] {
        let repo = store.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        application::enqueue_then(store.clone(), case, &file, move |job| {
            let id = repo.imported_artifact(case, job).unwrap();
            let reader = call_store::open(&repo, case, id, false, || Ok(())).unwrap();
            tx.send(reader.status).unwrap();
        })
        .unwrap();
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap(),
            expected
        );
    }
}

#[test]
fn cache_unavailable_still_allows_analysis() {
    let dir = tempfile::tempdir().unwrap();
    let (store, case, id) = import(dir.path(), &input(1));
    fs::write(dir.path().join("call-cache-v1"), "occupied").unwrap();
    let reader = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(reader.status, "memory");
    assert_eq!(reader.search("7001", "", 0).unwrap().total, 1);
}
#[test]
fn issues_filter_before_paging_and_combine_with_time_and_number() {
    let mut data = String::new();
    for i in 0..55 {
        let uuid = format!("aaaaaaaa-aaaa-4aaa-aaaa-{i:012x}");
        let cause = if i % 2 == 0 {
            "USER_BUSY"
        } else {
            "NORMAL_CLEARING"
        };
        data.push_str(&format!("{uuid} 2026-04-30 23:59:11 [INFO] Processing user <7001>->8{i:03} in context demo\n{uuid} 2026-05-01 00:01:00 [NOTICE] Hangup test [CS_EXECUTE] [{cause}]\n"));
    }
    let dir = tempfile::tempdir().unwrap();
    let (store, case, id) = import(dir.path(), &data);
    let disk = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    let memory = call_index::scan(&mut std::io::Cursor::new(&data), data.len() as u64, || {
        Ok(())
    })
    .unwrap();
    let mut f = correlation::Filter {
        issue: "USER_BUSY".into(),
        ..Default::default()
    };
    for (number, minute, total) in [
        ("", "", 28usize),
        ("7001", "00:00", 28),
        ("8054", "", 1),
        ("8053", "", 0),
        ("", "09:00", 0),
    ] {
        f.number = number.into();
        f.minute = minute.into();
        for page in 0..=1 {
            let a = disk.filtered(&f, page).unwrap();
            let b = memory.filtered(&f.search().unwrap(), page).unwrap();
            assert_eq!(a.total, total);
            assert_eq!(a.items.len(), total.saturating_sub(25 * page).min(25));
            assert_eq!(
                serde_json::to_value(&a).unwrap(),
                serde_json::to_value(&b).unwrap()
            );
            for item in &a.items {
                assert_eq!(
                    item.issue_hit.as_ref().unwrap().anchor.line,
                    (item.id * 2 + 2) as u64
                );
            }
        }
    }
    f.issue = "bad filter".into();
    assert!(f.search().is_err());
}

#[test]
fn system_only_cache_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let (store, case, id) = import(
        dir.path(),
        "2026-01-01 00:00:00 [ERR] switch_core_sqldb.c:1 Cannot connect DSN synthetic\n",
    );
    let built = call_store::open(&store, case, id, false, || Ok(()))
        .unwrap()
        .health()
        .unwrap();
    assert_eq!(built.system[0].code, "database.connection.v1");
    let reader = call_store::open(&store, case, id, false, || Ok(())).unwrap();
    assert_eq!(reader.status, "reused");
    assert_eq!(built, reader.health().unwrap());
}
