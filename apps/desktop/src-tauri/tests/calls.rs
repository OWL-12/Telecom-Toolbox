#[path = "../src/call_index.rs"]
mod call_index;
use std::io::Cursor;
const A: &str = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
const B: &str = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
const C: &str = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
const T: &str = "2026-01-02 11:00:00.001 [NOTICE] demo.c:1";

#[test]
fn health_groups_peers_but_counts_unlinked_errors_and_last_hangups() {
    let input = format!(
        "{A} {T} Processing demo <7001>->8001 in context test\n{B} {T} Channel demo has been answered\n{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{A} {T} Bridge Failed test\n{A} {T} Hangup test [CS_EXECUTE] [USER_BUSY]\n{A} {T} Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n{B} {T} Hangup demo [CS_EXECUTE] [NORMAL_CLEARING]\n2026-01-02 23:59:59 [ERR] mod.c:7 secret\n{A} 2026-01-03 00:00:00 [ERR] mod.c:7 sample\n2026-01-03T00:04:59 [WARNING] demo.c:2 sample\n2026-01-03 00:05:00 [ALERT] demo.c:2 sample\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let h = &idx.health;
    assert_eq!(
        (h.groups, h.answered, h.bridge_failed, h.channels, h.hangups),
        (1, 1, 1, 2, 2)
    );
    assert_eq!((h.errors, h.warnings, h.records), (3, 1, 11));
    assert_eq!(h.causes.len(), 1);
    assert_eq!(h.causes[0].label, "NORMAL_CLEARING");
    assert_eq!(h.causes[0].line, 6);
    assert_eq!(h.error_sources[0].count, 2);
    assert!(h.error_sources[0].uuid.is_none());
    assert_eq!(h.periods.len(), 3);
    assert_eq!(h.periods[0].label, "2026-01-03 00:00");
    assert_eq!(h.periods[0].count, 2);
    assert!(!serde_json::to_string(h).unwrap().contains("secret"));
    let b = &h.error_sources[0];
    assert!(
        input[b.start.parse::<usize>().unwrap()..b.end.parse::<usize>().unwrap()]
            .contains("secret")
    );
}

#[test]
fn health_without_calls_keeps_invalid_times_out_of_periods() {
    let input = "unknown\n".repeat(1001) + "2026-02-30 23:59:59 [CRIT] sample\n";
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let h = &idx.health;
    assert_eq!((h.groups, h.errors, h.untimed, h.recognized), (0, 1, 1, 1));
    assert!(h.periods.is_empty());
}

#[test]
fn focus_follows_latest_bridge_and_distinguishes_later_success() {
    let mut input = format!(
        "{A} EXECUTE demo bridge(one)\n{A} {T} CHANNEL_BRIDGE\n{A} EXECUTE demo bridge(two)\n{A} {T} Bridge Failed demo\n{A} {T} CHANNEL_BRIDGE\n"
    );
    let evaluate = |input: &str| {
        let idx = call_index::scan(&mut Cursor::new(input), input.len() as u64, || Ok(())).unwrap();
        let call = &idx.list(A, 0).unwrap().items[0];
        let cached = serde_json::from_str(&serde_json::to_string(call).unwrap()).unwrap();
        correlation::diagnostics::evaluate(&cached)
    };
    let hints = evaluate(&input);
    let focus = hints[0].focus.as_ref().unwrap();
    assert_eq!(focus.primary.line, 4);
    assert_eq!(focus.previous.as_ref().unwrap().anchor.line, 3);
    assert!(focus.reason.contains("成功"));
    assert_eq!(
        hints[0].evidence.iter().map(|a| a.line).collect::<Vec<_>>(),
        [3, 4, 5]
    );
    input.push_str(&format!(
        "{A} {T} Channel demo entering state [terminated][408]\n"
    ));
    let hints = evaluate(&input);
    assert!(hints[0].focus.is_none());
    assert_eq!(hints[1].focus.as_ref().unwrap().primary.line, 6);
    input.push_str(&format!(
        "{A} EXECUTE demo bridge(three)\n{A} {T} Bridge Failed demo\n"
    ));
    let hints = evaluate(&input);
    assert_eq!(hints[0].focus.as_ref().unwrap().primary.line, 8);
    assert_eq!(hints[0].evidence.len(), 2);
}

#[test]
fn focus_rejects_argument_text_and_ambiguous_context() {
    let mut input = format!(
        "{A} {T} New Channel demo\n{A} EXECUTE demo lua(test.lua bridge(dummy))\n{A} {T} Hangup demo [CS_EXECUTE] [NORMAL_CLEARING]\n"
    );
    let evaluate = |s: &str| {
        let idx = call_index::scan(&mut Cursor::new(s), s.len() as u64, || Ok(())).unwrap();
        correlation::diagnostics::evaluate(&idx.list(A, 0).unwrap().items[0])
    };
    assert!(evaluate(&input).is_empty());
    input.push_str(&format!(
        "{A} {T} New Channel demo\n{A} {T} Bridge Failed demo\n"
    ));
    let hints = evaluate(&input);
    let focus = hints[0].focus.as_ref().unwrap();
    assert!(focus.previous.is_none());
    assert!(focus.stage.contains("待核实"));
}

#[test]
fn execution_tracks_plans_scripts_and_first_hangup_across_pages() {
    let input = format!(
        "{A} Dialplan: sofia/test Action lua(plan.lua)\n{B} {T} New Channel demo\n{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{}{A} EXECUTE [depth=0] sofia/test lua(/scripts/test.lua hidden)\n{B} {T} Hangup demo [CS_EXECUTE] [USER_BUSY]\n{B} {T} Hangup demo [CS_EXECUTE] [NORMAL_CLEARING]\n",
        format!("{A} EXECUTE sofia/test set(test=value)\n").repeat(50)
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let call = &idx.list(A, 0).unwrap().items[0];
    let leg = &call.legs[0];
    assert_eq!(leg.execution_total, 53);
    assert_eq!(leg.execution.len(), 48);
    assert_eq!(leg.execution[0].label, "计划 lua");
    let last = leg.execution.last().unwrap();
    assert_eq!(last.label, "执行 lua · test.lua");
    assert_eq!((last.anchor.line, last.anchor.page), (54, 1));
    let first = call.legs[1].first_hangup.as_ref().unwrap();
    assert_eq!(first.label, "挂断 · USER_BUSY");
    assert_eq!((first.anchor.line, first.anchor.page), (55, 1));
}

#[test]
fn signal_log_without_packets_keeps_source_and_status() {
    let input = format!(
        "{A} {T} sofia/test receiving invite from test call-id: Mixed@demo.invalid\n{A} {T} Channel test entering state [proceeding][180]\n{A} m=audio 4000 RTP/AVP 0\n{A} c=IN IP4 example.invalid\n{A} {T} Channel test entering state [terminated][487]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    assert_eq!(idx.list("Mixed@demo.invalid", 0).unwrap().total, 1);
    assert_eq!(idx.list("mixed@demo.invalid", 0).unwrap().total, 0);
    let labels = idx
        .rows(0, true, 0)
        .unwrap()
        .map(|r| r.kind.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [
            "收到 INVITE",
            "振铃 · 180",
            "SDP 音频",
            "SDP 连接",
            "终止 · 487"
        ]
    );
}

#[test]
fn call_ids_keep_case_scope_and_source_page() {
    let input = format!("{A} {T} sip_call_id=First@demo.invalid\n{B} {T} sip_call_id=unrelated\n")
        + &format!("{A} Dialplan: test\n").repeat(50)
        + &format!(
            "{A} {T} Call-ID: Second@test.invalid\n{A} {T} sip_call_id=First@demo.invalid\n"
        );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let result = idx.list(A, 0).unwrap();
    let ids = &result.items[0].legs[0].sip_ids;
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0].0, "First@demo.invalid");
    assert_eq!((ids[1].1.page, ids[1].1.line), (1, 53));
}

#[test]
fn answered_interval_uses_same_leg_and_media_evidence() {
    let input = format!(
        "{A} 2026-04-30 23:59:59.500 [INFO] Channel test has been answered\n{A} 2026-05-01 00:00:29.500 [NOTICE] Hangup test [CS_EXECUTE] [MEDIA_TIMEOUT]\n{B} {T} Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("", 0).unwrap();
    assert_eq!(list.items[0].legs[0].answered_ms, Some(30000));
    assert_eq!(list.items[1].legs[0].answered_ms, None);
    let hints = correlation::diagnostics::evaluate(&list.items[0]);
    assert_eq!(hints[0].topic, "MEDIA_TIMEOUT");
    assert_eq!(hints[0].evidence.len(), 2);
}

#[test]
fn stage_clock_and_retry_evidence_are_scoped_to_one_leg() {
    let input = format!(
        "{A} 2026-04-30 23:59:59.800 [INFO] EXECUTE test bridge(test)\n{A} 2026-05-01 00:00:00.050 [INFO] Ring-Ready\n{A} 2026-05-01 00:00:03 [NOTICE] Bridge Failed test\n{A} 2026-05-01 00:00:04 [INFO] Event-Name: CHANNEL_BRIDGE\n{A} 2026-05-01 00:00:03 [INFO] Channel test has been answered\n{A} Hangup test [CS_EXECUTE] [NO_ANSWER]\n{B} {T} Channel test entering state [terminated][408]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let call = &idx.list(A, 0).unwrap().items[0];
    let stages = serde_json::to_value(&call.legs[0].stages).unwrap();
    assert_eq!(stages[1]["elapsed_ms"], 250);
    assert!(stages[4]["elapsed_ms"].is_null());
    assert!(stages[5]["elapsed_ms"].is_null());
    let hints = correlation::diagnostics::evaluate(call);
    assert_eq!(hints.len(), 2);
    assert_eq!(
        hints[0].evidence.iter().map(|e| e.line).collect::<Vec<_>>(),
        [1, 3, 4]
    );
    assert!(hints[1].gap.contains("并存"));
    assert!(
        hints
            .iter()
            .all(|h| !h.scenarios.is_empty() && !h.steps.is_empty())
    );
    let other = correlation::diagnostics::evaluate(&idx.list(B, 0).unwrap().items[0]);
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].evidence.len(), 1);
}

#[test]
fn body_numbers_follow_reroutes_and_long_continuations() {
    let input = format!(
        "{A} {T} Processing user <7001>->8001 in context test\n{A} {T} Processing user <7001>->009988 in context other\n  {}sip:+7081@example.invalid\n{T} user=3333\n",
        "x".repeat(1200)
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    for number in ["009988", "+7081"] {
        let list = idx.list(number, 0).unwrap();
        assert_eq!(list.total, 1);
        assert_eq!(list.items[0].body_hit.as_ref().unwrap().line, 2);
    }
    assert_eq!(idx.list("3333", 0).unwrap().total, 0);
    assert_eq!(idx.list("988", 0).unwrap().total, 0);
    assert!(idx.list("8001", 0).unwrap().items[0].body_hit.is_none());
}

#[test]
fn single_leg_without_answer_links_attempt_and_hangup() {
    let input = format!(
        "{A} EXECUTE sofia/test bridge(test)\n{A} {T} Hangup test [CS_EXECUTE] [NO_ANSWER]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("", 0).unwrap();
    let hints = correlation::diagnostics::evaluate(&list.items[0]);
    assert_eq!(hints.len(), 2);
    assert!(hints[0].steps[0].contains("CANCEL"));
    assert_eq!(hints[1].code, "setup.answer-gap.v1");
    assert_eq!(hints[1].evidence[0].time, None);
}

#[test]
fn timer_diagnostics_preserve_channel_scope_and_evidence() {
    let input = format!(
        "{A} {T} Processing user <7001>->8001 in context test\n{B} {T} Channel [test] has been answered\n{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{A} {T} Channel sofia/test entering state [terminated][408]\n{A} {T} Hangup test [CS_EXECUTE] [RECOVERY_ON_TIMER_EXPIRE]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("", 0).unwrap();
    let hints = correlation::diagnostics::evaluate(&list.items[0]);
    assert_eq!(hints.len(), 3);
    assert!(hints.iter().all(|hint| hint.leg == 0));
    assert_eq!(
        hints[0].evidence.iter().map(|e| e.line).collect::<Vec<_>>(),
        [1, 4]
    );
    assert_eq!(
        hints[1].evidence.iter().map(|e| e.line).collect::<Vec<_>>(),
        [4, 5]
    );
    assert!(hints[1].references.iter().any(|s| s.contains("Q.850 102")));
    assert_eq!(
        hints[2].evidence.iter().map(|e| e.line).collect::<Vec<_>>(),
        [1, 5]
    );
    let cached = serde_json::to_string(&list.items[0]).unwrap();
    let restored = serde_json::from_str(&cached).unwrap();
    assert_eq!(
        serde_json::to_string(&hints).unwrap(),
        serde_json::to_string(&correlation::diagnostics::evaluate(&restored)).unwrap()
    );
}

#[test]
fn answered_call_and_unrelated_digits_do_not_trigger_timeout() {
    let input = format!(
        "{A} {T} Processing user <408>->8001 in context test\n{A} {T} Channel [test] has been answered\n{A} {T} Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n{B} {T} Bridge Failed test->other\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("", 0).unwrap();
    assert!(correlation::diagnostics::evaluate(&list.items[0]).is_empty());
    let hints = correlation::diagnostics::evaluate(&list.items[1]);
    assert_eq!(hints[0].code, "bridge.failed.v1");
    assert_eq!(hints[0].evidence[0].line, 4);
}

#[test]
fn simultaneous_calls_and_original_spans() {
    let input = format!(
        "{A} {T} Processing user <7001>->8001 in context demo\r\n{C} {T} Processing user <7001>->8001 in context demo\n{A} EXECUTE sofia/test bridge(test)\n{B} {T} New Channel sofia/test/8001@example.invalid [{B}]\n{B} a=sendrecv\n{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{B} {T} Channel [test] has been answered\n{A} {T} Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n{T} unrelated 7001\n"
    );
    let mut file = Cursor::new(input.as_bytes());
    let idx = call_index::scan(&mut file, input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("7001", 0).unwrap();
    assert_eq!(list.total, 2);
    assert_eq!(idx.search("7001", "11:00", 0).unwrap().total, 2);
    assert_eq!(idx.search("7001", "11:01", 0).unwrap().total, 0);
    assert_eq!(list.skipped, 1);
    assert_eq!(idx.list("701", 0).unwrap().total, 0);
    let first = &list.items[0];
    assert_eq!(first.legs.len(), 2);
    assert_eq!(first.legs[0].cause, "NORMAL_CLEARING");
    assert!(first.legs[1].answered);
    assert_eq!(first.legs[0].linked_at, Some(6));
    assert_eq!(first.legs[1].answer.as_ref().unwrap().line, 7);
    assert_eq!(first.legs[0].hangup.as_ref().unwrap().line, 8);
    let rows = call_index::events(&mut file, &idx, first.id, false, 0, || Ok(())).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.1.line).collect::<Vec<_>>(),
        [1, 3, 4, 5, 6, 7, 8]
    );
    let media = &rows[3].1;
    assert!(media.timestamp.is_none());
    assert_eq!(
        &input[media.start.parse::<usize>().unwrap()..media.end.parse::<usize>().unwrap()],
        format!("{B} a=sendrecv\n")
    );
    let flow = call_index::events(&mut file, &idx, first.id, true, 0, || Ok(())).unwrap();
    assert_eq!(flow.len(), 7);
    assert_eq!(flow[3].0, "SDP 方向");
    assert_eq!(flow[3].1.line, 5);
}

#[test]
fn flow_anchors_use_merged_key_pages_and_explicit_bridge_evidence() {
    let mut input = format!(
        "{A} EXECUTE sofia/test bridge(test)\n{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{B} {T} Event-Name: CHANNEL_BRIDGE\n"
    );
    input.push_str(&format!("{B} Dialplan: test\n{B} {T} Ring-Ready\n").repeat(47));
    input.push_str(&format!("{A} 2026-01-02 11:01:00 [WARNING] test warning\n{A} {T} Hangup test [CS_EXECUTE] [NORMAL_CLEARING]\n"));
    let mut file = Cursor::new(input.as_bytes());
    let idx = call_index::scan(&mut file, input.len() as u64, || Ok(())).unwrap();
    let list = idx.list("", 0).unwrap();
    let leg = &list.items[0].legs[0];
    let warning = leg.warning.as_ref().unwrap();
    assert_eq!(warning.page, 1);
    assert_eq!(leg.execution.first().unwrap().flow_page, 0);
    assert_eq!(leg.execution.last().unwrap().flow_page, 1);
    assert!(leg.answer.is_none());
    let start = call_index::events(&mut file, &idx, 0, true, 0, || Ok(())).unwrap();
    assert_eq!(
        (&*start[0].0, &*start[1].0, &*start[2].0),
        ("发起桥接", "呼出成功", "桥接成功")
    );
    let next = call_index::events(&mut file, &idx, 0, true, warning.page, || Ok(())).unwrap();
    assert_eq!(next[0].1.line, warning.line);
    assert_eq!(next[1].1.line, leg.hangup.as_ref().unwrap().line);
}

#[test]
fn closed_channel_reuse_and_midnight() {
    let input = format!(
        "{A} 2026-01-01 23:59:59 [INFO] New Channel test\n{A} 2026-01-02 00:02:00 [INFO] Close Channel test\n{A} {T} New Channel other\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    assert_eq!(idx.list(A, 0).unwrap().total, 2);
    assert_eq!(idx.search(A, "00:01", 0).unwrap().total, 1);
    assert_eq!(idx.search(A, "01:01", 0).unwrap().total, 0);
}

#[test]
fn rerouting_after_answer_preserves_both_routes_without_inferring_no_answer() {
    let input = format!(
        "{A} {T} Processing user <7001>->8001 in context test\n{A} {T} Channel test has been answered\n{A} {T} EXECUTE test transfer(8002 XML demo)\n{A} {T} Processing user <7001>->8002 in context demo\n{A} {T} Hangup test [CS_EXECUTE] [NO_ANSWER]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let call = &idx.list("8002", 0).unwrap().items[0];
    assert_eq!(call.body_hit.as_ref().unwrap().line, 3);
    assert_eq!(call.legs[0].target, "8001");
    let hints = correlation::diagnostics::evaluate(call);
    assert_eq!(hints.len(), 1);
    assert!(hints[0].gap.contains("转接"));
}

#[test]
fn competing_edges_do_not_force_pairs() {
    let input = format!(
        "{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{C} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{B} Dialplan: test\n"
    );
    let list = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(()))
        .unwrap()
        .list("", 0)
        .unwrap();
    assert_eq!(list.total, 3);
    assert!(
        list.items
            .iter()
            .all(|c| c.legs.len() == 1 && c.legs[0].ambiguous)
    );
}

#[test]
fn pages_cancel_and_peer_references() {
    let input = format!("{T} Originate Resulted in Success: [test] Peer UUID: {B}\n")
        + &format!("{B} Dialplan: test\n").repeat(103);
    let mut file = Cursor::new(input.as_bytes());
    let size = input.len() as u64;
    assert!(matches!(
        call_index::scan(&mut file, size, || Err("cancelled")),
        Err("cancelled")
    ));
    let idx = call_index::scan(&mut file, size, || Ok(())).unwrap();
    let list = idx.list(B, 0).unwrap();
    assert_eq!(list.items[0].count, 104);
    assert_eq!(
        call_index::events(&mut file, &idx, 0, true, 0, || Ok(())).unwrap()[0].0,
        "对端引用"
    );
    let last = call_index::events(&mut file, &idx, 0, false, 2, || Ok(())).unwrap();
    assert_eq!(last.len(), 4);
    assert_eq!(last[0].1.line, 101);
}
#[test]
fn issue_filters_group_peers_and_keep_success_after_failure() {
    let input = format!(
        "{A} {T} Originate Resulted in Success: [test] Peer UUID: {B}\n{B} {T} Channel demo entering state [terminated][408]\n{A} {T} Bridge Failed demo\n{A} {T} CHANNEL_BRIDGE\n{A} {T} Hangup test [CS_EXECUTE] [NO_ANSWER]\n{B} {T} Hangup test [CS_EXECUTE] [NO_ANSWER]\n{C} {T} Hangup test [CS_EXECUTE] [MEDIA_TIMEOUT]\n"
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    for (issue, total, first) in [
        ("timeout", 1, 2),
        ("status_408", 1, 2),
        ("NO_ANSWER", 1, 5),
        ("bridge", 1, 3),
        ("MEDIA_TIMEOUT", 1, 7),
        ("non_normal", 2, 5),
    ] {
        let f = correlation::Filter {
            issue: issue.into(),
            ..Default::default()
        };
        let list = idx.filtered(&f.search().unwrap(), 0).unwrap();
        assert_eq!(list.total, total);
        let hit = list.items[0].issue_hit.as_ref().unwrap();
        assert_eq!(hit.anchor.line, first);
        assert_eq!(hit.later_success, issue == "bridge");
    }
}

#[test]
fn system_issues_cover_core_and_module_signatures_without_exposing_payloads() {
    let messages = [
        (
            "WARNING",
            "sofia_reg.c",
            "demo Failed Registration [403], setting retry to 30 seconds.",
        ),
        (
            "ERR",
            "sofia_reg.c",
            "demo Failed Registration with status Forbidden [403]. failure #1",
        ),
        ("WARNING", "sofia_reg.c", "Timeout Registering demo"),
        (
            "ERR",
            "switch_odbc.c",
            "Error SQLConnect=-1 errno=1 [private]",
        ),
        (
            "CRIT",
            "switch_core_sqldb.c",
            "queue Error getting db handle",
        ),
        ("ERR", "switch_core_db.c", "SQL ERR [private]"),
        (
            "WARNING",
            "switch_core_db.c",
            "SQLite is LOCKED, sane=0 [private]",
        ),
        (
            "ERR",
            "mod_lua.cpp",
            "/private/demo.lua:15: attempt to index a nil value",
        ),
        ("ERR", "mod_lua.cpp", "LUA script parse/execute error!"),
        (
            "CONSOLE",
            "switch_loadable_module.c",
            "Error Loading module private",
        ),
        ("CRIT", "switch_core_session.c", "Over Session Limit! 20"),
        ("CRIT", "switch_time.c", "Over Session Rate of 10!"),
        ("CRIT", "switch_core_session.c", "Throttle Error! 10"),
        ("ERR", "mod_java.c", "Out of memory!"),
        (
            "WARNING",
            "switch_core_file.c",
            "File has 2 channels, muxing to 1 channel will occur.",
        ),
        (
            "WARNING",
            "switch_core_file.c",
            "File has 1 channels, muxing to 2 channels will occur.",
        ),
    ];
    let mut input = String::new();
    for (level, source, text) in messages {
        input.push_str(&format!(
            "2026-01-01 00:00:00 [{level}] {source}:42 {text}\n"
        ));
    }
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    let h = idx.health;
    assert_eq!(h.groups, 0);
    assert_eq!(h.system.len(), 9);
    assert_eq!(h.system.iter().map(|s| s.count).sum::<u64>(), 16);
    assert_eq!(
        (&*h.system[0].code, h.system[0].count),
        ("gateway.registration.v1", 3)
    );
    assert!(
        !serde_json::to_string(&h.system)
            .unwrap()
            .contains("private")
    );
    for sample in h.system.iter().flat_map(|s| &s.samples) {
        assert!(
            input[sample.start.parse::<usize>().unwrap()..sample.end.parse::<usize>().unwrap()]
                .contains(&sample.location)
        );
    }
}

#[test]
fn system_keeps_bounded_evidence_and_ignores_unrelated_errors() {
    let mut input = String::from(
        "2026-01-01 00:00:00 [WARNING] sofia_reg.c:1 SIP auth challenge (REGISTER)\n2026-01-01 00:00:00 [DEBUG] switch_core_sqldb.c:2 SQL ERR [ignored]\n2026-01-01 00:00:00 [ERR] demo.c:1 Error Loading module demo\n2026-01-01 00:00:00 [ERR] mod_lua.cpp:3 query ok\n2026-01-01 00:00:00 [ERR] SQL ERR [unknown]\n",
    );
    input.push_str(
        &format!("{A} 2026-02-30 12:00:00 [ERR] mod_lua.cpp:202 cannot open demo.lua: missing\n")
            .repeat(10),
    );
    let idx = call_index::scan(&mut Cursor::new(&input), input.len() as u64, || Ok(())).unwrap();
    assert_eq!(idx.health.system.len(), 1);
    let issue = &idx.health.system[0];
    assert_eq!(issue.count, 10);
    assert_eq!(
        issue.samples.iter().map(|s| s.line).collect::<Vec<_>>(),
        [6, 7, 8, 13, 14, 15]
    );
    assert!(
        issue
            .samples
            .iter()
            .all(|s| s.time.is_none() && s.uuid.as_deref() == Some(A))
    );
}
