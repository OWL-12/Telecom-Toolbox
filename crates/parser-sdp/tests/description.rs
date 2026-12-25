use parser_sdp::parse;

#[test]
fn scope_repeat_unknown_attributes_and_rejected_port() {
    let input=b"v=0\no=test 1 2 IN IP4 media.invalid\ns=test\nt=0 0\na=sendrecv\nm=audio 4000/2 RTP/AVP 0 8\na=x-test:one\na=x-test:two\nm=video 0 RTP/AVP 96\nc=IN IP4 video.invalid\na=inactive";
    let sdp = parse(input, 19);
    assert!(sdp.issues.is_empty());
    assert_eq!(sdp.session.last().unwrap().value, "sendrecv");
    assert_eq!(sdp.media[0].port, Some(4000));
    assert_eq!(sdp.media[0].formats, ["0", "8"]);
    assert_eq!(sdp.media[0].fields[1].value, "x-test:two");
    assert_eq!(sdp.media[1].port, Some(0));
    assert_eq!(sdp.media[1].fields[0].name, "c");
    assert_eq!(sdp.media[1].fields[1].span.end, 19 + input.len() as u64);
}

#[test]
fn empty_malformed_and_over_limit_have_distinct_results() {
    assert_eq!(parse(b"", 0).issues, ["missing_body"]);
    let invalid = parse(b"broken\nm=audio abc RTP/AVP 8\n", 0);
    assert!(invalid.issues.contains(&"invalid_sdp"));
    assert!(invalid.issues.contains(&"invalid_media"));
    assert_eq!(parse(&vec![b'a'; 65537], 0).issues, ["sdp_limit"]);
}
