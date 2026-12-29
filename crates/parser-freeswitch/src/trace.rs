use crate::{HEADER, HEADER_LIMIT, LINE_LIMIT, line};
use domain::{
    Result,
    signaling::{MAX_MESSAGE, Signaling, Span},
};
use regex::bytes::Regex;
use std::{
    io::{BufReader, Read, Seek, SeekFrom},
    sync::LazyLock,
};

static START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:SIP/2\.0[ \t]+[1-6][0-9]{2}(?:[ \t]|$)|[A-Z][A-Z0-9._+-]*[ \t]+[^ \t]+[ \t]+SIP/2\.0[ \t]*$)"
).expect("SIP request or response line")
});

struct Mapping {
    local: u64,
    original: u64,
}

pub struct Trace {
    pub bytes: Vec<u8>,
    pub delimited: bool,
    lines: Vec<Mapping>,
    more: bool,
}

impl Trace {
    pub fn original_range(&self) -> Span {
        self.span(Span {
            start: 0,
            end: self.bytes.len() as u64,
        })
    }
    pub fn has_more(&self) -> bool {
        self.more
    }

    // For an exclusive end exactly at a line break use the preceding line's mapping.
    fn span(&self, span: Span) -> Span {
        let locate = |pos: u64| {
            let index = self.lines.partition_point(|line| line.local <= pos);
            let line = &self.lines[index - 1];
            line.original + (pos - line.local)
        };
        let start = locate(span.start);
        let end = if span.end == span.start {
            start
        } else {
            locate(span.end - 1) + 1
        };
        Span { start, end }
    }

    pub fn restore(&self, result: &mut Signaling) {
        result.span = self.span(result.span);
        result.more = self.more;
        if let Some(sip) = &mut result.sip {
            for field in &mut sip.headers {
                field.span = self.span(field.span)
            }
            sip.body = sip.body.map(|span| self.span(span));
        }
        if let Some(sdp) = &mut result.sdp {
            for field in &mut sdp.session {
                field.span = self.span(field.span)
            }
            for media in &mut sdp.media {
                media.declaration.span = self.span(media.declaration.span);
                for field in &mut media.fields {
                    field.span = self.span(field.span)
                }
            }
        }
    }
}

fn log_prefix(bytes: &[u8]) -> usize {
    let head = &bytes[..bytes.len().min(HEADER_LIMIT)];
    let valid = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(error) => std::str::from_utf8(&head[..error.valid_up_to()]).unwrap_or_default(),
    };
    HEADER.find(valid).map_or(0, |m| m.end())
}

pub fn extract(
    source: &mut (impl Read + Seek),
    size: u64,
    offset: u64,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Trace> {
    if offset > size {
        return Err("offset");
    }
    source
        .seek(SeekFrom::Start(offset))
        .map_err(|_| "file_io")?;
    let mut reader = BufReader::with_capacity(64 * 1024, source);
    let mut raw = Vec::new();
    let mut cursor = offset;
    let mut trace = Trace {
        bytes: Vec::new(),
        lines: Vec::new(),
        delimited: false,
        more: false,
    };
    let mut indent = 0;
    let mut finished = false;
    let marker = memchr::memmem::Finder::new(b"SIP/2.0");
    while cursor < size {
        let start = cursor;
        let len = line(&mut reader, &mut raw, &mut check)?;
        if len == 0 || len > size - cursor {
            return Err("size_changed");
        }
        cursor += len;
        if raw.len() > LINE_LIMIT {
            if !finished && !trace.lines.is_empty() {
                return Err("message_limit");
            }
            continue;
        }
        if (finished || trace.lines.is_empty()) && marker.find(&raw).is_none() {
            continue;
        }
        let prefix = log_prefix(&raw);
        let content = &raw[prefix..];
        let trimmed = content.trim_ascii_start();
        let spaces = content.len() - trimmed.len();
        if START.is_match(trimmed) {
            if !trace.lines.is_empty() {
                trace.more = true;
                break;
            }
            indent = spaces;
        } else if finished || trace.lines.is_empty() {
            continue;
        } else if trimmed.len() >= 8 && trimmed.iter().all(|&b| b == b'-') {
            trace.delimited = true;
            finished = true;
            continue;
        } else if prefix > 0 || trimmed.starts_with(b"recv ") || trimmed.starts_with(b"send ") {
            finished = true;
            continue;
        }
        let skip = prefix + spaces.min(indent);
        let ending = match len - raw.len() as u64 {
            2 => b"\r\n".as_slice(),
            1 => b"\n".as_slice(),
            _ => b"".as_slice(),
        };
        if trace.lines.len() >= 4096
            || trace.bytes.len() + raw.len() - skip + ending.len() > MAX_MESSAGE
        {
            return Err("message_limit");
        }
        trace.lines.push(Mapping {
            local: trace.bytes.len() as u64,
            original: start + skip as u64,
        });
        trace.bytes.extend_from_slice(&raw[skip..]);
        trace.bytes.extend_from_slice(ending);
    }
    if trace.lines.is_empty() {
        return Err("no_sip");
    }
    Ok(trace)
}
