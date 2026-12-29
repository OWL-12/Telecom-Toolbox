use crate::io_code;
use domain::{
    Result,
    signaling::{MAX_MESSAGE, Mode, Sdp, Signaling, Sip, Span, issue},
};
use std::io::{Read, Seek, SeekFrom};

pub fn read_message(
    source: &mut (impl Read + Seek),
    size: u64,
    offset: u64,
    mode: Mode,
    parse_sip: fn(&[u8], u64, bool) -> Sip,
    parse_sdp: fn(&[u8], u64) -> Sdp,
) -> Result<Signaling> {
    if mode == Mode::Trace || offset > size || (offset != 0 && mode != Mode::Stream) {
        return Err("offset");
    }
    let remaining = size - offset;
    if remaining > MAX_MESSAGE as u64 && mode != Mode::Stream {
        return Err("message_limit");
    }
    source.seek(SeekFrom::Start(offset)).map_err(io_code)?;
    let mut bytes = vec![0; remaining.min(MAX_MESSAGE as u64) as usize];
    source.read_exact(&mut bytes).map_err(io_code)?;
    let mut result = Signaling {
        span: Span {
            start: offset,
            end: offset + bytes.len() as u64,
        },
        sip: None,
        sdp: None,
        more: false,
        version: env!("CARGO_PKG_VERSION"),
    };
    if mode == Mode::Sdp {
        result.sdp = Some(parse_sdp(&bytes, offset));
        return Ok(result);
    }
    // Between stream messages only skip complete empty lines, never search arbitrary payloads.
    let mut message = bytes.as_slice();
    if mode == Mode::Stream {
        while let Some(rest) = message
            .strip_prefix(b"\r\n")
            .or_else(|| message.strip_prefix(b"\n"))
        {
            message = rest;
        }
        result.span.start += (bytes.len() - message.len()) as u64;
    }
    let mut sip = parse_sip(message, result.span.start, mode == Mode::Single);
    if let Some(body) = sip.body {
        result.span.end = body.end;
        let end = (body.end - offset) as usize;
        result.more = mode == Mode::Stream
            && body.end < size
            && ((bytes.len() as u64) < remaining
                || bytes[end..].iter().any(|b| !matches!(b, b'\r' | b'\n')));
        if sip.content_type.as_deref() == Some("application/sdp")
            && !sip.issues.contains(&"duplicate_type")
            && !sip.issues.contains(&"encoded_body")
        {
            let start = (body.start - offset) as usize;
            if start == end {
                issue(&mut sip.issues, "missing_body")
            } else {
                result.sdp = Some(parse_sdp(&bytes[start..end], body.start))
            }
        }
    }
    result.sip = Some(sip);
    Ok(result)
}
