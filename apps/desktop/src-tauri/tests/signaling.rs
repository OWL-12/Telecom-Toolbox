use application::{ImportRepository, open_stable, signaling::read_message};
use domain::signaling::{Mode, Signaling};
use std::{io::Cursor, path::Path};
use storage_sqlite::Store;

fn decode(bytes: &[u8], mode: Mode) -> Signaling {
    read_message(
        &mut Cursor::new(bytes),
        bytes.len() as u64,
        0,
        mode,
        parser_sip::parse,
        parser_sdp::parse,
    )
    .unwrap()
}

#[test]
fn trace_skips_ordinary_logs_and_preserves_nested_evidence() {
    let body = "v=0\r\no=test 1 1 IN IP4 media.invalid\r\ns=测试\r\nt=0 0\r\nm=audio 4000 RTP/AVP 0\r\na=sendrecv\r\n";
    let message = format!(
        "INVITE sip:demo@example.invalid SIP/2.0\r\ni: demo\r\nc: application/sdp\r\nl: {}\r\n\r\n{body}",
        body.len()
    );
    let mut log = "2026-01-01 00:00:00.123456 100.00% [NOTICE] switch_cpp.cpp:42 synthetic log\n"
        .repeat(16000);
    log.push_str("recv 123 bytes\n   ------------\n");
    for line in message.split_inclusive('\n') {
        log.push_str("   ");
        log.push_str(line);
    }
    log.push_str("   ------------\n2026-01-01 00:00:01 [INFO] unrelated\n   SIP/2.0 200 OK\n   l: 0\n   \n   ------------\n");
    let mut reader = Cursor::new(log.as_bytes());
    let extract = |reader: &mut Cursor<&[u8]>, offset| {
        parser_freeswitch::trace::extract(reader, log.len() as u64, offset, || Ok(())).unwrap()
    };
    let first = extract(&mut reader, 0);
    let mut result = decode(&first.bytes, Mode::Single);
    first.restore(&mut result);
    assert!(result.more);
    let span = result.sdp.unwrap().media[0].fields[0].span;
    assert_eq!(
        &log[span.start as usize..span.end as usize],
        "a=sendrecv\r\n"
    );
    let header = result.sip.unwrap().headers[0].span;
    assert_eq!(
        &log[header.start as usize..header.end as usize],
        "i: demo\r\n"
    );
    let second = extract(&mut reader, result.span.end);
    let mut response = decode(&second.bytes, Mode::Single);
    second.restore(&mut response);
    assert_eq!(response.sip.unwrap().status, Some(200));
    assert!(!response.more);
}

#[test]
fn ordinary_log_has_no_sip_and_cancellation_is_observed() {
    let log = "2026-01-01 00:00:00.123456 100.00% [NOTICE] switch_cpp.cpp:42 synthetic message\n"
        .repeat(1000);
    let mut reader = Cursor::new(log.as_bytes());
    let result = parser_freeswitch::trace::extract(&mut reader, log.len() as u64, 0, || Ok(()));
    assert!(matches!(result, Err("no_sip")));
    let result =
        parser_freeswitch::trace::extract(&mut reader, log.len() as u64, 0, || Err("cancelled"));
    assert!(matches!(result, Err("cancelled")));
    let direct = decode(log.as_bytes(), Mode::Stream).sip.unwrap();
    assert!(direct.start_line.is_empty());
    assert_eq!(direct.issues, ["invalid_start"]);
}

#[test]
fn leading_blank_lines_keep_absolute_spans() {
    let input = b"\r\nSIP/2.0 180 Ringing\r\nl: 0\r\n\r\n\r\n";
    let result = decode(input, Mode::Stream);
    assert_eq!(result.span.start, 2);
    assert_eq!(result.span.end, input.len() as u64 - 2);
    assert!(!result.more);
    assert_eq!(result.sip.unwrap().status, Some(180));
}

#[test]
fn nested_sdp_seeks_to_exact_verified_bytes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/sip/multimedia");
    let source = root.join("input.sip");
    let bytes = std::fs::read(&source).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("expected.json")).unwrap()).unwrap();
    assert_eq!(manifest["sha256"], application::checksum(&bytes));
    assert_eq!(manifest["size_bytes"], bytes.len());
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let case = store.create_case("SIP").unwrap();
    let size = bytes.len() as u64;
    let job = store.begin(case, "input.sip", size).unwrap();
    store
        .copy(job, open_stable(&source).unwrap(), size)
        .unwrap();
    let artifact = store.jobs(case, None).unwrap()[0].artifact.unwrap();
    let read = |offset| {
        store
            .with_verified(
                case,
                artifact,
                |_| Ok(()),
                |file, size| {
                    read_message(
                        file,
                        size,
                        offset,
                        Mode::Stream,
                        parser_sip::parse,
                        parser_sdp::parse,
                    )
                },
            )
            .unwrap()
    };
    let first = read(0);
    assert!(first.more);
    assert_eq!(first.span.end, expected["second_start"]);
    let sdp = first.sdp.unwrap();
    assert!(sdp.issues.is_empty());
    assert_eq!(sdp.media.len(), expected["media"]);
    let span = sdp.media[1].fields[1].span;
    assert_eq!(span.start, expected["video_attribute"]["start"]);
    assert_eq!(span.end, expected["video_attribute"]["end"]);
    let preview = store
        .preview_range(case, artifact, span.start, Some(span.end))
        .unwrap();
    assert_eq!(preview.text, "a=rtpmap:96 VP8/90000\r\n");
    let second = read(first.span.end);
    assert_eq!(second.sip.unwrap().status, Some(200));
    assert_eq!(second.span.end, size);
    assert!(!second.more);
}

#[test]
fn dispatch_requires_type_and_safe_boundary() {
    for headers in [
        "c: text/plain",
        "c: application/sdp\nl: 7",
        "c: application/sdp\nl: 3\nl: 4",
        "c: application/sdp\ne: gzip",
        "c: text/plain\nc: application/sdp",
    ] {
        let input = format!("SIP/2.0 200 OK\n{headers}\n\nv=0");
        assert!(decode(input.as_bytes(), Mode::Single).sdp.is_none());
    }
    let input = b"SIP/2.0 200 OK\nc: Application/SDP; charset=UTF-8\n\nv=0";
    assert!(decode(input, Mode::Stream).sdp.is_none());
    assert_eq!(
        decode(input, Mode::Single).sdp.unwrap().issues,
        ["invalid_sdp"]
    );
    let empty = decode(
        b"SIP/2.0 200 OK\nc: application/sdp\nl: 0\n\n",
        Mode::Stream,
    );
    assert_eq!(empty.sip.unwrap().issues, ["missing_body"]);
    assert!(decode(b"v=0", Mode::Sdp).sip.is_none());
}
