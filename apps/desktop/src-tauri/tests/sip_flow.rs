#[path = "../src/flow_scan.rs"]
mod flow_scan;
use domain::signaling::Mode;
use std::io::Cursor;

fn msg(start: &str, id: &str, from: &str, to: &str, cseq: &str) -> String {
    format!(
        "{start}\r\nVia: SIP/2.0/UDP test.invalid;branch=z9hG4bKtest\r\ni: {id}\r\nFrom: <sip:a@test.invalid>;tag={from}\r\nTo: <sip:b@test.invalid>{to}\r\nCSeq: {cseq}\r\nl: 0\r\n\r\n"
    )
}

#[test]
fn fork_reverse_direction_duplicates_and_method_isolation() {
    let invite = msg(
        "INVITE sip:b@test.invalid SIP/2.0",
        "Demo",
        "a",
        "",
        "1 INVITE",
    );
    let data = invite.clone()
        + &msg("SIP/2.0 100 Trying", "demo", "a", "", "1 INVITE")
        + &invite
        + &msg("SIP/2.0 180 Ringing", "Demo", "a", ";tag=x", "1 INVITE")
        + &msg("SIP/2.0 200 OK", "Demo", "a", ";tag=y", "1 INVITE")
        + &msg(
            "BYE sip:a@test.invalid SIP/2.0",
            "Demo",
            "y",
            ";tag=a",
            "2 BYE",
        )
        + &msg(
            "CANCEL sip:b@test.invalid SIP/2.0",
            "Demo",
            "a",
            "",
            "1 CANCEL",
        )
        + &msg(
            "ACK sip:b@test.invalid SIP/2.0",
            "Demo",
            "a",
            ";tag=y",
            "1 ACK",
        );
    let flow = flow_scan::scan(
        &mut Cursor::new(&data),
        data.len() as u64,
        Mode::Stream,
        "Demo",
        || Ok(()),
    )
    .unwrap();
    let e = flow.events;
    assert_eq!(e.len(), 7);
    assert_eq!(e[1].repeat_of, Some(1));
    assert_eq!(e[2].transaction, Some(1));
    assert_ne!(e[2].dialog, e[3].dialog);
    assert_eq!(e[3].dialog, e[4].dialog);
    assert_ne!(e[5].transaction, e[0].transaction);
    assert!(e[6].transaction.is_none());
    assert_eq!(e[6].dialog, e[3].dialog);
}

#[test]
fn trace_replay_preserves_indentation_and_reports_gaps() {
    let data = String::from(
        "ordinary\n  SIP/2.0 100 Trying\n  l: 0\n  \n  --------\n  SIP/2.0 200 OK\n  i: demo\n  l: 0\n  \n  --------\n",
    );
    let size = data.len() as u64;
    let mut file = Cursor::new(data.as_bytes());
    let flow = flow_scan::scan(&mut file, size, Mode::Trace, "demo", || Ok(())).unwrap();
    assert_eq!(flow.skipped, 1);
    let e = &flow.events[0];
    assert!(e.uncertain);
    assert_eq!(e.start, data.find("SIP/2.0 200").unwrap().to_string());
    let replay =
        parser_freeswitch::trace::extract(&mut file, size, e.offset.parse().unwrap(), || Ok(()))
            .unwrap();
    assert!(replay.bytes.starts_with(b"SIP/2.0 200 OK\ni: demo"));
    assert!(matches!(
        flow_scan::scan(&mut file, size, Mode::Trace, "demo", || Err("cancelled")),
        Err("cancelled")
    ));
}

#[test]
fn broken_stream_stops_and_repeated_ids_are_excluded() {
    let data = "SIP/2.0 200 OK\r\ni: x\r\ni: y\r\nl: 0\r\n\r\nSIP/2.0 408 Timeout\r\ni: x\r\n\r\n";
    let flow = flow_scan::scan(
        &mut Cursor::new(data),
        data.len() as u64,
        Mode::Stream,
        "x",
        || Ok(()),
    )
    .unwrap();
    assert_eq!(flow.skipped, 1);
    assert_eq!(flow.events.len(), 1);
    assert_eq!(flow.stopped, Some("boundary"));
}
