use parser_sdp::parse;

#[test]
fn audio_review_uses_the_correct_scope() {
    let sdp=parse(b"v=0\no=test 1 2 IN IP4 example.invalid\ns=test\nt=0 0\nc=IN IP4 session.invalid\na=recvonly\nm=audio 4000 RTP/AVP 0\nm=audio 0 RTP/AVP 8\na=inactive\nc=IN IP4 other.invalid\nm=audio 2000 RTP/AVP 0\na=sendonly\na=recvonly\n",10);
    let first = sdp.media[0].audio.as_ref().unwrap();
    assert_eq!(first.direction, "仅接收");
    assert!(first.connection.as_ref().unwrap().session);
    let second = sdp.media[1].audio.as_ref().unwrap();
    assert_eq!(second.direction, "暂停收发");
    assert!(!second.connection.as_ref().unwrap().session);
    assert_eq!(second.connection.as_ref().unwrap().index, 1);
    assert!(
        sdp.media[2]
            .audio
            .as_ref()
            .unwrap()
            .direction
            .contains("重复")
    );
    let plain = parse(
        b"v=0\no=test 1 2 IN IP4 example.invalid\ns=test\nt=0 0\nm=audio 2000 RTP/AVP 8",
        0,
    );
    assert_eq!(
        plain.media[0].audio.as_ref().unwrap().direction,
        "双向收发（默认）"
    );
}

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
