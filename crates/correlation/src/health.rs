use crate::{LogEvent, Row, Summary};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Bucket {
    pub label: String,
    pub count: u64,
    pub line: u64,
    pub start: String,
    pub end: String,
    pub uuid: Option<String>,
}

#[derive(Default, Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Health {
    pub system: Vec<crate::system::SystemIssue>,
    pub records: u64,
    pub recognized: u64,
    pub groups: usize,
    pub answered: usize,
    pub bridge_failed: usize,
    pub ambiguous: usize,
    pub channels: usize,
    pub hangups: usize,
    pub errors: u64,
    pub warnings: u64,
    pub untimed: u64,
    pub causes: Vec<Bucket>,
    pub error_sources: Vec<Bucket>,
    pub warning_sources: Vec<Bucket>,
    pub periods: Vec<Bucket>,
    pub limited: bool,
}

#[derive(Default)]
struct Counts(HashMap<String, Bucket>, bool);
impl Counts {
    fn add(&mut self, label: String, line: u64, start: &str, end: &str, uuid: Option<&str>) {
        if let Some(b) = self.0.get_mut(&label) {
            b.count += 1;
            if line < b.line {
                b.line = line;
                b.start = start.into();
                b.end = end.into();
                b.uuid = uuid.map(String::from);
            }
        } else if self.0.len() < 16384 {
            self.0.insert(
                label.clone(),
                Bucket {
                    label,
                    count: 1,
                    line,
                    start: start.into(),
                    end: end.into(),
                    uuid: uuid.map(String::from),
                },
            );
        } else {
            self.1 = true;
        }
    }
    fn top(self) -> Vec<Bucket> {
        let mut items = self.0.into_values().collect::<Vec<_>>();
        items.sort_unstable_by_key(|b| (std::cmp::Reverse(b.count), b.line));
        items.truncate(10);
        items
    }
}

#[derive(Default)]
pub(super) struct Accumulator {
    health: Health,
    causes: Counts,
    errors: Counts,
    warnings: Counts,
    periods: Counts,
}

impl Accumulator {
    pub fn observe(&mut self, e: &LogEvent) {
        crate::system::observe(&mut self.health.system, e);
        self.health.records += 1;
        self.health.recognized += u64::from(e.level.is_some() || e.uuid.is_some());
        let level = e.level.as_deref().unwrap_or_default();
        let sources = match level {
            "ERR" | "CRIT" | "ALERT" => {
                self.health.errors += 1;
                &mut self.errors
            }
            "WARNING" => {
                self.health.warnings += 1;
                &mut self.warnings
            }
            _ => return,
        };
        let location = e.location.as_deref().unwrap_or("源码位置未知");
        sources.add(
            format!("{level} · {location}"),
            e.line,
            &e.start,
            &e.end,
            e.uuid.as_deref(),
        );
        if let Some(ts) = e
            .timestamp
            .as_deref()
            .filter(|_| !e.issues.contains(&"invalid_time"))
            && let Some(prefix) = ts.get(..14)
            && let Some(minute) = ts.get(14..16).and_then(|v| v.parse::<u8>().ok())
        {
            self.periods.add(
                format!("{}{:02}", prefix.replace('T', " "), minute / 5 * 5),
                e.line,
                &e.start,
                &e.end,
                e.uuid.as_deref(),
            );
        } else {
            self.health.untimed += 1;
        }
    }
    pub fn group(&mut self, call: &Summary, rows: &[Row]) {
        let h = &mut self.health;
        h.groups += 1;
        h.answered += usize::from(call.legs.iter().any(|l| l.answered));
        h.bridge_failed += usize::from(call.legs.iter().any(|l| l.bridge_failed.is_some()));
        h.ambiguous += usize::from(call.legs.iter().any(|l| l.ambiguous));
        h.channels += call.legs.len();
        for leg in &call.legs {
            if let Some(end) = &leg.hangup
                && let Ok(i) = rows.binary_search_by_key(&end.line, |r| r.line)
            {
                let row = &rows[i];
                h.hangups += 1;
                let cause = if leg.cause.is_empty() {
                    "原因未识别"
                } else {
                    &leg.cause
                };
                self.causes.add(
                    cause.to_owned(),
                    row.line,
                    &row.start.to_string(),
                    &row.end.to_string(),
                    Some(&leg.uuid),
                );
            }
        }
    }
    pub fn finish(mut self) -> Health {
        self.health
            .system
            .sort_by_key(|s| std::cmp::Reverse(s.count));
        Health {
            limited: self.causes.1 || self.errors.1 || self.warnings.1 || self.periods.1,
            causes: self.causes.top(),
            error_sources: self.errors.top(),
            warning_sources: self.warnings.top(),
            periods: self.periods.top(),
            ..self.health
        }
    }
}
