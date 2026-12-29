use domain::signaling::{Field, MAX_MESSAGE, Sip, Span, issue};

const MAX_HEADERS: usize = 256;
const MAX_HEADER_BYTES: usize = 32 * 1024;

fn canonical(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "v" => "via",
        "f" => "from",
        "t" => "to",
        "i" => "call-id",
        "l" => "content-length",
        "c" => "content-type",
        "m" => "contact",
        "e" => "content-encoding",
        "s" => "subject",
        "k" => "supported",
        _ => return lower,
    }
    .to_owned()
}

// Parameters in a quoted display name or bracketed URI do not belong to the header.
fn parameter(value: &str, key: &str) -> Option<String> {
    let (mut quoted, mut escaped, mut uri) = (false, false, false);
    for (i, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '<' => uri = true,
            '>' => uri = false,
            ',' if !uri => break,
            ';' if !uri => {
                let part = value[i + 1..].split([';', ',']).next()?;
                if let Some((name, val)) = part.split_once('=')
                    && name.trim().eq_ignore_ascii_case(key)
                    && !val.trim().is_empty()
                {
                    return Some(val.trim().to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

fn start_line(sip: &mut Sip) {
    let mut words = sip.start_line.split_ascii_whitespace();
    let first = words.next().unwrap_or_default();
    if first == "SIP/2.0" {
        sip.status = words
            .next()
            .filter(|s| s.len() == 3)
            .and_then(|s| s.parse().ok())
            .filter(|code| (100..=699).contains(code));
        if sip.status.is_some() {
            return;
        }
    } else if !first.is_empty()
        && first.bytes().all(token)
        && words.next().is_some()
        && words.next() == Some("SIP/2.0")
        && words.next().is_none()
    {
        sip.method = Some(first.to_owned());
        return;
    }
    issue(&mut sip.issues, "invalid_start")
}

fn token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"-.!%*_+\x60'~".contains(&b)
}

fn headers(sip: &mut Sip, input: &[u8], base: u64) -> Option<usize> {
    let mut offset = 0;
    for raw in input.split_inclusive(|b| *b == b'\n') {
        let start = offset;
        offset += raw.len();
        if offset > MAX_HEADER_BYTES {
            issue(&mut sip.issues, "header_limit");
            return None;
        }
        if !raw.ends_with(b"\n") {
            break;
        }
        let line = &raw[..raw.len() - 1];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() && start > 0 {
            return Some(offset);
        }
        let text = String::from_utf8_lossy(line);
        if matches!(text, std::borrow::Cow::Owned(_)) {
            issue(&mut sip.issues, "invalid_encoding")
        }
        if start == 0 {
            sip.start_line = text.into_owned();
            start_line(sip);
            if sip.issues.contains(&"invalid_start") {
                sip.start_line.clear();
                return None;
            }
            continue;
        }
        if text.starts_with([' ', '\t']) {
            if let Some(last) = sip.headers.last_mut() {
                last.value.push(' ');
                last.value.push_str(text.trim());
                last.span.end = base + offset as u64;
            } else {
                issue(&mut sip.issues, "invalid_header")
            }
            continue;
        }
        if sip.headers.len() >= MAX_HEADERS {
            issue(&mut sip.issues, "header_limit");
            return None;
        }
        let Some((name, value)) = text.split_once(':') else {
            issue(&mut sip.issues, "invalid_header");
            continue;
        };
        let name = name.trim_end();
        if name.is_empty() || !name.bytes().all(token) {
            issue(&mut sip.issues, "invalid_header");
            continue;
        }
        sip.headers.push(Field {
            name: name.to_owned(),
            value: value.trim().to_owned(),
            span: Span {
                start: base + start as u64,
                end: base + offset as u64,
            },
        });
    }
    issue(&mut sip.issues, "truncated_headers");
    None
}

/// Input is a bounded window. Only a caller-supplied packet boundary can replace a missing length.
pub fn parse(input: &[u8], base: u64, single: bool) -> Sip {
    let mut sip = Sip::default();
    if input.len() > MAX_MESSAGE || base.checked_add(input.len() as u64).is_none() {
        issue(&mut sip.issues, "message_limit");
        return sip;
    }
    let Some(body_start) = headers(&mut sip, input, base) else {
        return sip;
    };
    let mut length = None;
    let mut first_via = true;
    for field in &sip.headers {
        let value = &field.value;
        match canonical(&field.name).as_str() {
            "call-id" if sip.call_id.is_none() => sip.call_id = Some(value.clone()),
            "cseq" if sip.cseq.is_none() => sip.cseq = Some(value.clone()),
            "via" if first_via => {
                first_via = false;
                sip.branch = parameter(value, "branch")
            }
            "from" => sip.from_tag = parameter(value, "tag"),
            "to" => sip.to_tag = parameter(value, "tag"),
            "content-type" => {
                let media = value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                if sip.content_type.is_some() {
                    issue(&mut sip.issues, "duplicate_type")
                }
                sip.content_type = Some(media)
            }
            "content-encoding" if !value.eq_ignore_ascii_case("identity") => {
                issue(&mut sip.issues, "encoded_body")
            }
            "content-length" => {
                let parsed = value
                    .parse::<usize>()
                    .ok()
                    .filter(|_| value.bytes().all(|c| c.is_ascii_digit()));
                match (length, parsed) {
                    (_, None) => issue(&mut sip.issues, "invalid_length"),
                    (Some(old), Some(new)) if old != new => {
                        issue(&mut sip.issues, "conflicting_length")
                    }
                    (Some(_), Some(_)) => issue(&mut sip.issues, "duplicate_length"),
                    _ => length = parsed,
                }
            }
            _ => {}
        }
    }
    if sip.issues.iter().any(|code| {
        matches!(
            *code,
            "invalid_length" | "conflicting_length" | "invalid_start" | "invalid_header"
        )
    }) {
        return sip;
    }
    let available = input.len() - body_start;
    let size = match length {
        Some(n) => n,
        None if single => available,
        None => {
            issue(&mut sip.issues, "unknown_boundary");
            return sip;
        }
    };
    if size > MAX_MESSAGE - body_start {
        issue(&mut sip.issues, "message_limit");
        return sip;
    }
    if size > available {
        issue(&mut sip.issues, "truncated_body");
        return sip;
    }
    if single && size < available {
        issue(&mut sip.issues, "trailing_bytes")
    }
    let start = base + body_start as u64;
    sip.body = Some(Span {
        start,
        end: start + size as u64,
    });
    sip
}
