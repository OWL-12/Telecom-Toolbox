use domain::logs::{LogPage, LogQuery, Position};
use parser_freeswitch::page;

const SAMPLE: &[u8] = include_bytes!("../../../fixtures/freeswitch/knowledge-baseline/input.log");

fn parse(input: &[u8], query: LogQuery) -> LogPage {
    page(
        input,
        input.len() as u64,
        Position::default(),
        &query,
        || Ok(()),
    )
    .unwrap()
}

#[test]
fn phone_matches_whole_digit_runs_across_pages_and_continuations() {
    let mut log = "2026-01-01 00:00:00 [INFO] sample.c:7001 user=170012\n".repeat(120);
    log.push_str("2026-01-01 00:00:01 [NOTICE] sample.c:1 New Channel\n  sip:+7001@example.invalid\nuser='7001'\n");
    let query = LogQuery {
        phone: "+7001".into(),
        merge: true,
        ..Default::default()
    };
    let result = parse(log.as_bytes(), query.clone());
    assert_eq!(result.events.len(), 2);
    assert_eq!(result.events[0].line, 121);
    assert_eq!(result.events[0].last_line, 122);
    assert!(result.events[1].uuid.is_none());
    let filtered = parse(
        log.as_bytes(),
        LogQuery {
            keyword: "New Channel".into(),
            ..query
        },
    );
    assert_eq!(filtered.events.len(), 1);
}

#[test]
fn malformed_phone_does_not_broaden_search() {
    for phone in ["+", "7a", "7 001"] {
        let query = LogQuery {
            phone: phone.into(),
            ..Default::default()
        };
        assert!(matches!(
            page(
                SAMPLE,
                SAMPLE.len() as u64,
                Position::default(),
                &query,
                || Ok(())
            ),
            Err("invalid_filter")
        ));
    }
}

#[test]
fn existing_fixture_and_timezone_handling() {
    let result = parse(SAMPLE, LogQuery::default());
    assert_eq!(result.recognized, 6);
    assert_eq!(result.issues, 0);
    let rows = result.events;
    assert_eq!(rows[0].location.as_deref(), Some("switch_channel.c:100"));
    assert_eq!(rows[0].utc_ns.as_deref(), Some("1767225600123456000"));
    assert_eq!(rows[2].uuid, None);
    assert_eq!(rows[2].utc_ns, None);
    assert_eq!(rows[3].utc_ns.as_deref(), Some("1767225603000000000"));
    let local = parse(
        SAMPLE,
        LogQuery {
            offset_minutes: Some(480),
            ..Default::default()
        },
    );
    assert_eq!(
        local.events[2].utc_ns.as_deref(),
        Some("1767196802000001000")
    );
    assert_eq!(local.events[3].utc_ns, rows[3].utc_ns);
}

#[test]
fn multiline_ranges_and_filters() {
    let input=b"junk\r\n\x1b[31m2026-01-01 00:00:00.1 98.5% [ERR] mod_sofia.c:45 first\x1b[0m\r\n  second\r\n2026-01-01 00:00:01 [NOTICE] end";
    let result = parse(
        input,
        LogQuery {
            merge: true,
            ..Default::default()
        },
    );
    assert_eq!(result.coverage, "partial");
    let event = &result.events[1];
    assert_eq!(event.line, 2);
    assert_eq!(event.last_line, 3);
    assert_eq!(event.message, "first\n  second");
    let start = event.start.parse::<usize>().unwrap();
    let end = event.end.parse::<usize>().unwrap();
    assert_eq!(start, 6);
    assert!(input[start..end].ends_with(b"second\r\n"));
    assert_eq!(result.events[2].end, input.len().to_string());
    let filtered = parse(
        input,
        LogQuery {
            keyword: "second".into(),
            level: "ERR".into(),
            merge: true,
            ..Default::default()
        },
    );
    assert_eq!(filtered.events.len(), 1);
    assert_eq!(parse(input, LogQuery::default()).events.len(), 4);
    let uuid = parse(
        SAMPLE,
        LogQuery {
            uuid: "AAAA".into(),
            level: "INFO".into(),
            ..Default::default()
        },
    );
    assert_eq!(uuid.events.len(), 1);
    assert_eq!(uuid.events[0].line, 5);
}

#[test]
fn malformed_time_and_encoding_and_gbk() {
    let input = b"2026-02-30 00:00:00 [WARNING] \xd6\xd0\xce\xc4";
    let result = parse(input, LogQuery::default());
    assert!(result.events[0].issues.contains(&"invalid_encoding"));
    assert!(result.events[0].issues.contains(&"invalid_time"));
    let result = parse(
        input,
        LogQuery {
            gbk: true,
            ..Default::default()
        },
    );
    assert_eq!(result.events[0].message, "中文");
    assert_eq!(result.issues, 1);
}

#[test]
fn oversized_line_resync_and_cancel() {
    let mut input = vec![b'x'; 2 * 1024 * 1024];
    input.extend_from_slice(b"\n2026-01-01 00:00:01 [DEBUG] recovered");
    let result = parse(&input, LogQuery::default());
    assert!(result.events[0].issues.contains(&"limit_exceeded"));
    assert!(result.events[0].shortened);
    assert_eq!(result.events[1].start, "2097153");
    assert_eq!(result.events[1].message, "recovered");
    let mut checks = 0;
    let cancelled = page(
        &input[..],
        input.len() as u64,
        Position::default(),
        &LogQuery::default(),
        || {
            checks += 1;
            if checks == 4 {
                Err("cancelled")
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(cancelled.unwrap_err(), "cancelled");
    assert_eq!(parse(&[], LogQuery::default()).coverage, "empty");
}

#[test]
fn bounded_json_and_replay() {
    let input = format!("2026-01-01 00:00:00 [DEBUG] {}\n", "\0".repeat(1500)).repeat(101);
    let first = parse(input.as_bytes(), LogQuery::default());
    assert_eq!(first.events.len(), 100);
    assert!(first.more);
    assert!(serde_json::to_vec(&first).unwrap().len() < 1024 * 1024);
    let next = page(
        &input.as_bytes()[first.position.offset as usize..],
        input.len() as u64,
        first.position,
        &LogQuery::default(),
        || Ok(()),
    )
    .unwrap();
    assert_eq!(next.events[0].line, 101);
    assert_eq!(next.events[0].start, first.scanned);
    assert!(!next.more);
    assert_eq!(next.recognized, 101);
}
