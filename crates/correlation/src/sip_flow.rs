use domain::signaling::Sip;
use serde::Serialize;
use std::collections::HashMap;

pub const LIMIT: usize = 512;

#[derive(Serialize)]
pub struct Event {
    pub ordinal: usize,
    pub offset: String,
    pub start: String,
    pub method: String,
    pub status: Option<u16>,
    pub cseq: Option<u32>,
    pub transaction: Option<usize>,
    pub dialog: Option<usize>,
    pub repeat_of: Option<usize>,
    pub uncertain: bool,
}

#[derive(Default, Serialize)]
pub struct Flow {
    pub events: Vec<Event>,
    pub scanned: usize,
    pub skipped: usize,
    pub stopped: Option<&'static str>,
}

#[derive(Hash, PartialEq, Eq)]
struct Key {
    branch: String,
    sent_by: String,
    sequence: u32,
    method: String,
    from: String,
}

#[derive(Default)]
pub struct Builder {
    pub flow: Flow,
    transactions: HashMap<Key, usize>,
    dialogs: HashMap<(String, String), usize>,
    seen: HashMap<String, usize>,
}

fn identifier(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .filter(|v| !v.is_empty() && v.len() <= 256 && !v.contains(char::is_whitespace))
}

fn sequence(sip: &Sip) -> Option<(u32, &str)> {
    let mut parts = sip.cseq.as_deref()?.split_ascii_whitespace();
    let digits = parts.next()?;
    let method = parts.next()?;
    if parts.next().is_some()
        || method.len() > 32
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || sip.method.as_deref().is_some_and(|m| m != method)
    {
        return None;
    }
    let n = digits.parse::<u32>().ok()?;
    (n <= i32::MAX as u32).then_some((n, method))
}

fn key(sip: &Sip) -> Option<Key> {
    let branch = identifier(&sip.branch)?.strip_prefix("z9hG4bK")?;
    let from = identifier(&sip.from_tag)?;
    let (sequence, method) = sequence(sip)?;
    // ACK handling depends on the final response. Keep it as independent evidence.
    if method == "ACK" || branch.is_empty() {
        return None;
    }
    let via = sip
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("via") || h.name.eq_ignore_ascii_case("v"))?;
    let mut words = via.value.split([';', ',']).next()?.split_ascii_whitespace();
    let protocol = words.next()?;
    let sent_by = words.next()?;
    if !protocol.starts_with("SIP/2.0/") || sent_by.len() > 256 || words.next().is_some() {
        return None;
    }
    Some(Key {
        branch: branch.into(),
        sent_by: sent_by.into(),
        sequence,
        method: method.into(),
        from: from.into(),
    })
}

impl Builder {
    // A builder is scoped to one file and one exact, case-sensitive Call-ID.
    pub fn observe(
        &mut self,
        sip: &Sip,
        target: &str,
        offset: u64,
        start: u64,
        hash: impl FnOnce() -> String,
    ) {
        self.flow.scanned += 1;
        let count = |long: &str, short: &str| {
            sip.headers
                .iter()
                .filter(|f| f.name.eq_ignore_ascii_case(long) || f.name.eq_ignore_ascii_case(short))
                .count()
        };
        if count("Call-ID", "i") != 1
            || sip.call_id.as_deref().is_none_or(str::is_empty)
            || sip.issues.contains(&"invalid_encoding")
        {
            self.flow.skipped += 1;
            return;
        }
        if sip.call_id.as_deref() != Some(target) {
            return;
        }
        let valid = count("From", "f") == 1
            && count("To", "t") == 1
            && count("CSeq", "cseq") == 1
            && !sip.issues.contains(&"invalid_header");
        let transaction = if valid {
            key(sip).map(|k| {
                let next = self.transactions.len() + 1;
                *self.transactions.entry(k).or_insert(next)
            })
        } else {
            None
        };
        let dialog = match (identifier(&sip.from_tag), identifier(&sip.to_tag)) {
            (Some(a), Some(b)) if valid && a != b => {
                let pair = if a < b {
                    (a.into(), b.into())
                } else {
                    (b.into(), a.into())
                };
                let next = self.dialogs.len() + 1;
                Some(*self.dialogs.entry(pair).or_insert(next))
            }
            _ => None,
        };
        let (cseq, method) = sequence(sip)
            .map_or((None, sip.method.as_deref().unwrap_or("?")), |(n, m)| {
                (Some(n), m)
            });
        let repeat_of = if valid && sip.body.is_some() && sip.issues.is_empty() {
            let first = *self.seen.entry(hash()).or_insert(self.flow.scanned);
            (first != self.flow.scanned).then_some(first)
        } else {
            None
        };
        self.flow.events.push(Event {
            ordinal: self.flow.scanned,
            offset: offset.to_string(),
            start: start.to_string(),
            method: method.chars().take(32).collect(),
            status: sip.status,
            cseq,
            transaction,
            dialog,
            repeat_of,
            uncertain: !valid
                || !sip.issues.is_empty()
                || cseq.is_none()
                || (transaction.is_none() && method != "ACK")
                || (sip.to_tag.is_some() && dialog.is_none()),
        });
    }
}
