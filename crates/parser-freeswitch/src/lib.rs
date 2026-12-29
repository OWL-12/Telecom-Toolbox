use domain::{
    PAGE_ROWS, Result,
    logs::{LogEvent, LogPage, LogQuery, Position},
};
use encoding_rs::{GBK, UTF_8};
use regex::Regex;
use std::{
    io::{BufRead, BufReader, Read},
    sync::LazyLock,
};
use time::{Date, Month, UtcOffset};
pub mod trace;

const LINE_LIMIT: usize = 1024 * 1024;
const DISPLAY_LIMIT: usize = 1024;
const HEADER_LIMIT: usize = 512;
const VERSION: &str = env!("CARGO_PKG_VERSION");

static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
    r"^(?:(?P<uuid>[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})\s+)?",
    r"(?P<stamp>[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9]{2}:[0-9]{2}:[0-9]{2}",
    r"(?:\.[0-9]{1,9})?(?P<zone>Z|[+-][0-9]{2}:?[0-9]{2})?)\s+",
    r"(?:[0-9]+(?:\.[0-9]+)?%\s+)?\[(?P<level>CONSOLE|ALERT|CRIT|ERR|WARNING|NOTICE|INFO|DEBUG)\]\s*",
    r"(?:(?P<location>[a-zA-Z0-9_.-]{1,128}:[0-9]{1,10})\s+)?"
)).expect("valid FreeSWITCH header")
});
static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").expect("valid SGR"));

fn instant(stamp: &str, zone: Option<&str>, fallback: Option<i16>) -> Option<Option<String>> {
    // The header grammar guarantees ASCII fields with fixed boundaries.
    let date = Date::from_calendar_date(
        stamp[..4].parse().ok()?,
        Month::try_from(stamp[5..7].parse::<u8>().ok()?).ok()?,
        stamp[8..10].parse().ok()?,
    )
    .ok()?;
    let fraction = &stamp[19..stamp.len() - zone.unwrap_or_default().len()];
    let nanos = if fraction.is_empty() {
        0
    } else {
        fraction[1..].parse::<u32>().ok()? * 10u32.pow(10 - fraction.len() as u32)
    };
    let local = date
        .with_hms_nano(
            stamp[11..13].parse().ok()?,
            stamp[14..16].parse().ok()?,
            stamp[17..19].parse().ok()?,
            nanos,
        )
        .ok()?;
    let minutes = match zone {
        Some("Z") => 0,
        Some(z) => {
            let hours = z[1..3].parse::<i32>().ok()?;
            let mins = z[z.len() - 2..].parse::<i32>().ok()?;
            if hours > 23 || mins > 59 {
                return None;
            }
            (hours * 60 + mins) * if z.starts_with('-') { -1 } else { 1 }
        }
        None => match fallback {
            Some(m) => i32::from(m),
            None => return Some(None),
        },
    };
    let offset = UtcOffset::from_whole_seconds(minutes * 60).ok()?;
    Some(Some(
        local
            .assume_offset(offset)
            .unix_timestamp_nanos()
            .to_string(),
    ))
}

fn parse_header(text: &str, fallback: Option<i16>, event: &mut LogEvent) -> usize {
    let head = &text[..text.floor_char_boundary(HEADER_LIMIT.min(text.len()))];
    let Some(fields) = HEADER.captures(head) else {
        // Dialplan, EXECUTE and SDP lines can carry only a channel prefix.
        if let Some(id) = head.get(..36)
            && head.as_bytes().get(36).is_some_and(u8::is_ascii_whitespace)
            && id.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
        {
            event.uuid = Some(id.to_ascii_lowercase());
            return 37;
        }
        event.issues.push("unrecognized");
        return 0;
    };
    let stamp = &fields["stamp"];
    event.timestamp = Some(stamp.to_owned());
    match instant(stamp, fields.name("zone").map(|v| v.as_str()), fallback) {
        Some(utc) => event.utc_ns = utc,
        None => event.issues.push("invalid_time"),
    }
    event.uuid = fields.name("uuid").map(|v| v.as_str().to_ascii_lowercase());
    event.level = Some(fields["level"].to_owned());
    event.location = fields.name("location").map(|v| v.as_str().to_owned());
    fields.get(0).unwrap().end()
}

// Consume up to the next LF even when the retained prefix is already full.
fn line(
    input: &mut impl BufRead,
    bytes: &mut Vec<u8>,
    check: &mut impl FnMut() -> Result<()>,
) -> Result<u64> {
    bytes.clear();
    let mut length = 0;
    loop {
        check()?;
        let buf = input.fill_buf().map_err(|_| "file_io")?;
        if buf.is_empty() {
            break;
        }
        let lf = memchr::memchr(b'\n', buf);
        let used = lf.unwrap_or(buf.len());
        let keep = used.min(LINE_LIMIT + 1 - bytes.len());
        bytes.extend_from_slice(&buf[..keep]);
        let consumed = used + usize::from(lf.is_some());
        input.consume(consumed);
        length += consumed as u64;
        if lf.is_some() {
            if bytes.last() == Some(&b'\r') && length <= LINE_LIMIT as u64 + 2 {
                bytes.pop();
            }
            break;
        }
    }
    Ok(length)
}

pub fn page(
    source: impl Read,
    size: u64,
    position: Position,
    query: &LogQuery,
    check: impl FnMut() -> Result<()>,
) -> Result<LogPage> {
    read_page(source, size, position, query, false, check)
}

pub fn index_page(
    source: impl Read,
    size: u64,
    position: Position,
    check: impl FnMut() -> Result<()>,
) -> Result<LogPage> {
    read_page(
        source,
        size,
        position,
        &LogQuery {
            merge: true,
            ..Default::default()
        },
        true,
        check,
    )
}

fn read_page(
    source: impl Read,
    size: u64,
    mut position: Position,
    query: &LogQuery,
    index_numbers: bool,
    mut check: impl FnMut() -> Result<()>,
) -> Result<LogPage> {
    let phone = query.phone.trim();
    let digits = phone.strip_prefix('+').unwrap_or(phone);
    if query.keyword.len() > 512
        || query.phone.len() > 33
        || (!phone.is_empty()
            && (digits.is_empty()
                || digits.len() > 32
                || !digits.bytes().all(|b| b.is_ascii_digit())))
        || query.uuid.len() > 36
        || query.level.len() > 10
        || query
            .offset_minutes
            .is_some_and(|v| !(-840..=840).contains(&v))
    {
        return Err("invalid_filter");
    }
    if position.offset > size {
        return Err("offset");
    }
    let mut reader = BufReader::with_capacity(64 * 1024, source);
    let mut bytes = Vec::new();
    let mut events = Vec::new();
    let encoding = if query.gbk { GBK } else { UTF_8 };
    let uuid = query.uuid.trim().to_ascii_lowercase();
    while position.offset < size && events.len() < PAGE_ROWS as usize {
        let mut event = LogEvent {
            body_numbers: Default::default(),
            line: position.lines + 1,
            last_line: position.lines + 1,
            start: position.offset.to_string(),
            end: String::new(),
            timestamp: None,
            utc_ns: None,
            uuid: None,
            level: None,
            location: None,
            message: String::new(),
            shortened: false,
            issues: Vec::new(),
        };
        let mut matched = query.keyword.is_empty();
        let mut phone_matched = digits.is_empty();
        loop {
            let length = line(&mut reader, &mut bytes, &mut check)?;
            if length == 0 || length > size - position.offset {
                return Err("size_changed");
            }
            if bytes.len() > LINE_LIMIT {
                bytes.truncate(LINE_LIMIT);
                event.shortened = true;
                if !event.issues.contains(&"limit_exceeded") {
                    event.issues.push("limit_exceeded")
                }
            }
            let (decoded, bad) = encoding.decode_without_bom_handling(&bytes);
            if bad && !event.issues.contains(&"invalid_encoding") {
                event.issues.push("invalid_encoding")
            }
            let text = COLOR.replace_all(decoded.trim_start_matches('\u{feff}'), "");
            let skip = if position.lines + 1 == event.line {
                parse_header(&text, query.offset_minutes, &mut event)
            } else {
                if event.message.len() < DISPLAY_LIMIT {
                    event.message.push('\n')
                }
                0
            };
            let body = &text[skip..];
            if index_numbers && event.uuid.is_some() {
                for digits in body
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|s| (3..=32).contains(&s.len()))
                {
                    if !event.body_numbers.contains(digits) {
                        if event.body_numbers.len() >= 4096 {
                            return Err("number_limit");
                        }
                        event.body_numbers.insert(digits.to_owned());
                    }
                }
            }
            matched |= body.contains(&query.keyword);
            if !phone_matched {
                phone_matched = body
                    .split(|c: char| !c.is_ascii_digit())
                    .any(|part| part == digits);
            }
            let take =
                body.floor_char_boundary((DISPLAY_LIMIT - event.message.len()).min(body.len()));
            event.message.push_str(&body[..take]);
            event.shortened |= take < body.len();
            position.offset += length;
            position.lines += 1;
            if !query.merge
                || event.level.is_none()
                || !matches!(
                    reader.fill_buf().map_err(|_| "file_io")?.first(),
                    Some(b' ' | b'\t')
                )
            {
                break;
            }
        }
        event.last_line = position.lines;
        event.end = position.offset.to_string();
        position.recognized += u64::from(event.level.is_some() || event.uuid.is_some());
        let detail_budget = 1_000u64.saturating_sub(position.issues);
        position.issues += event.issues.len() as u64;
        // The internal index needs invalid_time even after the UI detail budget runs out.
        if !index_numbers {
            event.issues.truncate(detail_budget as usize);
        }
        if matched
            && phone_matched
            && (query.level.is_empty()
                || query.level == event.level.as_deref().unwrap_or("UNKNOWN"))
            && (uuid.is_empty() || event.uuid.as_ref().is_some_and(|id| id.contains(&uuid)))
        {
            events.push(event);
        }
    }
    let more = position.offset < size;
    let coverage = if more {
        "scanning"
    } else if position.recognized == 0 {
        "empty"
    } else if position.issues > 0 {
        "partial"
    } else {
        "complete"
    };
    Ok(LogPage {
        events,
        position,
        scanned: position.offset.to_string(),
        lines: position.lines,
        issues: position.issues,
        recognized: position.recognized,
        more,
        version: VERSION,
        coverage,
    })
}
