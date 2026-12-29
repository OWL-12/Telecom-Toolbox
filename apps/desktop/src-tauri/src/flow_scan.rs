use correlation::sip_flow::{Builder, Flow, LIMIT};
use domain::{
    Result,
    signaling::{MAX_MESSAGE, Mode},
};
use std::io::{Read, Seek, SeekFrom};

pub fn scan(
    file: &mut (impl Read + Seek),
    size: u64,
    mode: Mode,
    target: &str,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Flow> {
    if !matches!(mode, Mode::Trace | Mode::Stream)
        || target.is_empty()
        || target.len() > 512
        || target.contains(char::is_whitespace)
    {
        return Err("invalid_filter");
    }
    let mut builder = Builder::default();
    let mut offset = 0;
    let mut buffer = Vec::new();
    let mut base = 0;
    while offset < size {
        check()?;
        if mode == Mode::Trace {
            let frame = match parser_freeswitch::trace::extract(file, size, offset, &mut check) {
                Ok(trace) => trace,
                Err("no_sip") => break,
                Err("message_limit") => {
                    builder.flow.stopped = Some("message_limit");
                    break;
                }
                Err(e) => return Err(e),
            };
            let sip = parser_sip::parse(&frame.bytes, 0, frame.delimited);
            let span = frame.original_range();
            builder.observe(&sip, target, offset, span.start, || {
                application::checksum(&frame.bytes)
            });
            if !frame.has_more() {
                break;
            }
            offset = span.end;
        } else {
            if offset >= base + buffer.len() as u64 {
                base = offset;
                buffer.resize((size - offset).min(MAX_MESSAGE as u64) as usize, 0);
                file.seek(SeekFrom::Start(base))
                    .map_err(application::io_code)?;
                file.read_exact(&mut buffer).map_err(application::io_code)?;
            }
            let bytes = &buffer[(offset - base) as usize..];
            if bytes.starts_with(b"\r\n") {
                offset += 2;
                continue;
            }
            if bytes.starts_with(b"\n") {
                offset += 1;
                continue;
            }
            let sip = parser_sip::parse(bytes, offset, false);
            if sip.body.is_none() && offset > base && base + (buffer.len() as u64) < size {
                buffer.clear();
                continue;
            }
            let end = sip.body.map(|s| s.end);
            builder.observe(&sip, target, offset, offset, || {
                application::checksum(&bytes[..(end.unwrap_or(offset) - offset) as usize])
            });
            let Some(next) = end.filter(|&n| n > offset && n <= size) else {
                builder.flow.stopped = Some("boundary");
                break;
            };
            offset = next;
        }
        if builder.flow.events.len() >= LIMIT && offset < size {
            builder.flow.stopped = Some("limit");
            break;
        }
    }
    Ok(builder.flow)
}
