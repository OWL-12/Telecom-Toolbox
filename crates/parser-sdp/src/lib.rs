use domain::signaling::{AudioReview, Field, FieldRef, Media, Sdp, Span, issue};

const MAX_FIELDS: usize = 512;
const MAX_BYTES: usize = 64 * 1024;

fn media(declaration: Field, issues: &mut Vec<&'static str>) -> Media {
    let mut words = declaration.value.split_ascii_whitespace();
    let kind = words.next().unwrap_or_default().to_owned();
    let port = words.next().and_then(|ports| {
        let mut parts = ports.split('/');
        let port = parts.next()?.parse::<u16>().ok()?;
        if let Some(count) = parts.next()
            && (count.parse::<u16>().ok()? == 0 || parts.next().is_some())
        {
            return None;
        }
        Some(port)
    });
    let protocol = words.next().unwrap_or_default().to_owned();
    let formats: Vec<_> = words.by_ref().take(128).map(str::to_owned).collect();
    if words.next().is_some() {
        issue(issues, "sdp_limit")
    }
    if port.is_none() || protocol.is_empty() || formats.is_empty() {
        issue(issues, "invalid_media")
    }
    Media {
        audio: None,
        declaration,
        kind,
        port,
        protocol,
        formats,
        fields: Vec::new(),
    }
}

fn scoped(
    session: &[Field],
    media: &[Field],
    matches: impl Fn(&Field) -> bool,
) -> (Option<FieldRef>, bool) {
    for (is_session, fields) in [(false, media), (true, session)] {
        let mut hits = fields.iter().enumerate().filter(|(_, f)| matches(f));
        if let Some((index, _)) = hits.next() {
            return (
                Some(FieldRef {
                    session: is_session,
                    index,
                }),
                hits.next().is_some(),
            );
        }
    }
    (None, false)
}

fn review(session: &[Field], media: &[Field], complete: bool) -> AudioReview {
    let (connection, multiple_connections) = scoped(session, media, |f| f.name == "c");
    let (direction_field, duplicate) = scoped(session, media, |f| {
        f.name == "a"
            && matches!(
                f.value.trim(),
                "sendrecv" | "sendonly" | "recvonly" | "inactive"
            )
    });
    let direction = if duplicate {
        "方向属性重复，需核对"
    } else if let Some(r) = &direction_field {
        let field = if r.session {
            &session[r.index]
        } else {
            &media[r.index]
        };
        match field.value.trim() {
            "sendonly" => "仅发送",
            "recvonly" => "仅接收",
            "inactive" => "暂停收发",
            _ => "双向收发",
        }
    } else if complete {
        "双向收发（默认）"
    } else {
        "方向待核实"
    };
    AudioReview {
        connection,
        multiple_connections,
        direction,
        direction_field,
    }
}

pub fn parse(input: &[u8], base: u64) -> Sdp {
    let mut result = Sdp::default();
    if input.is_empty() {
        issue(&mut result.issues, "missing_body");
        return result;
    }
    if input.len() > MAX_BYTES || base.checked_add(input.len() as u64).is_none() {
        issue(&mut result.issues, "sdp_limit");
        return result;
    }
    let mut offset = 0;
    for (index, raw) in input.split_inclusive(|b| *b == b'\n').enumerate() {
        if index == MAX_FIELDS {
            issue(&mut result.issues, "sdp_limit");
            break;
        }
        let start = base + offset;
        offset += raw.len() as u64;
        let line = raw.strip_suffix(b"\n").unwrap_or(raw);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.len() < 2 || !line[0].is_ascii_lowercase() || line[1] != b'=' {
            issue(&mut result.issues, "invalid_sdp");
            continue;
        }
        let value = String::from_utf8_lossy(&line[2..]);
        if matches!(value, std::borrow::Cow::Owned(_)) {
            issue(&mut result.issues, "invalid_encoding")
        }
        if value.is_empty() || (line[0] == b'c' && value.split_ascii_whitespace().count() != 3) {
            issue(&mut result.issues, "invalid_sdp")
        }
        let field = Field {
            name: char::from(line[0]).to_string(),
            value: value.into_owned(),
            span: Span {
                start,
                end: base + offset,
            },
        };
        if field.name == "m" {
            result.media.push(media(field, &mut result.issues));
        } else if let Some(section) = result.media.last_mut() {
            section.fields.push(field);
        } else {
            result.session.push(field);
        }
    }
    if !result
        .session
        .first()
        .is_some_and(|f| f.name == "v" && f.value == "0")
        || ["o", "s", "t"]
            .iter()
            .any(|name| !result.session.iter().any(|f| f.name == *name))
    {
        issue(&mut result.issues, "invalid_sdp")
    }
    for section in &mut result.media {
        if section.kind == "audio" {
            section.audio = Some(review(
                &result.session,
                &section.fields,
                result.issues.is_empty(),
            ));
        }
    }
    result
}
