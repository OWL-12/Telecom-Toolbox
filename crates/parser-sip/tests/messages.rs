use parser_sip::parse;

#[test]
fn folded_and_compact_fields_keep_source_order() {
    let input=b"INVITE sip:user@example.invalid SIP/2.0\r\nv: SIP/2.0/TCP example.invalid;\r\n branch=first\r\nVia: SIP/2.0/TCP second;branch=second\r\nf: \"Name;tag=other\" <sip:user@example.invalid;tag=uri>;TAG=actual\r\nt: <sip:test@example.invalid>;tag=end\r\ni: call-id\r\nCSeq: 18 INVITE\r\nl: 0\r\n\r\n";
    let sip = parse(input, 500, false);
    assert!(sip.issues.is_empty());
    assert_eq!(sip.method.as_deref(), Some("INVITE"));
    assert_eq!(sip.branch.as_deref(), Some("first"));
    assert_eq!(sip.from_tag.as_deref(), Some("actual"));
    assert_eq!(sip.to_tag.as_deref(), Some("end"));
    assert_eq!(sip.call_id.as_deref(), Some("call-id"));
    assert_eq!(sip.cseq.as_deref(), Some("18 INVITE"));
    assert_eq!(sip.headers[1].name, "Via");
    let span = sip.headers[0].span;
    assert_eq!(
        &input[(span.start - 500) as usize..(span.end - 500) as usize],
        b"v: SIP/2.0/TCP example.invalid;\r\n branch=first\r\n"
    );
}

#[test]
fn only_explicit_boundaries_allow_implicit_lengths() {
    let input = "SIP/2.0 200 OK\nc: application/sdp\n\n文本".as_bytes();
    let stream = parse(input, 0, false);
    assert_eq!(stream.issues, ["unknown_boundary"]);
    assert!(stream.body.is_none());
    let single = parse(input, 0, true);
    let body = single.body.unwrap();
    assert_eq!(body.end - body.start, 6);
    assert_eq!(single.status, Some(200));
}

#[test]
fn unsafe_lengths_stop_framing() {
    for (header, code) in [
        ("l: 1\nContent-Length: 2", "conflicting_length"),
        ("Content-Length: 99999999999999999999999", "invalid_length"),
        ("l: -1", "invalid_length"),
        ("l: 2000000", "message_limit"),
        ("l: 4", "truncated_body"),
    ] {
        let input = format!("SIP/2.0 408 Request Timeout\n{header}\n\nabc");
        let sip = parse(input.as_bytes(), 0, true);
        assert_eq!(sip.issues, [code]);
        assert!(sip.body.is_none());
    }
    let duplicate = parse(b"SIP/2.0 200 OK\nl: 3\nCONTENT-LENGTH: 3\n\nabc", 0, false);
    assert_eq!(duplicate.issues, ["duplicate_length"]);
    assert!(duplicate.body.is_some());
}

#[test]
fn rejects_missing_separator_and_excess_headers() {
    assert_eq!(
        parse(b"SIP/2.0 200 OK\nl: 0\n", 0, false).issues,
        ["truncated_headers"]
    );
    let input = format!("SIP/2.0 200 OK\n{}\n", "X: a\n".repeat(257));
    assert_eq!(parse(input.as_bytes(), 0, false).issues, ["header_limit"]);
    assert_eq!(
        parse(b"SIP/2.0 200 OK\n\n", u64::MAX, true).issues,
        ["message_limit"]
    );
}
