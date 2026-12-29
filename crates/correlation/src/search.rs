use crate::{Anchor, Filter, Leg, Summary, normalize};
use domain::Result;
use time::{Date, Month};

fn date(s: &str) -> Option<Date> {
    if s.len() != 10 || !s.is_ascii() || &s[4..5] != "-" || &s[7..8] != "-" {
        return None;
    }
    Date::from_calendar_date(
        s[..4].parse().ok()?,
        Month::try_from(s[5..7].parse::<u8>().ok()?).ok()?,
        s[8..].parse().ok()?,
    )
    .ok()
}

fn minutes(s: &str) -> Option<i64> {
    Some(s.get(..2)?.parse::<i64>().ok()? * 60 + s.get(3..5)?.parse::<i64>().ok()?)
}

fn day(d: Date) -> i64 {
    i64::from(d.to_julian_day()) * 1440
}

pub(crate) fn stamp(s: &str) -> Option<i64> {
    Some(day(date(s.get(..10)?)?) + minutes(s.get(11..)?)?)
}

const MINUTE_MS: i64 = 60000;
fn wall_ms(s: &str) -> Option<i64> {
    let seconds = s.get(17..19)?.parse::<i64>().ok()?;
    let fraction = s.get(19..)?.strip_prefix('.').unwrap_or("");
    let millis = fraction
        .bytes()
        .take(3)
        .take_while(u8::is_ascii_digit)
        .zip([100, 10, 1])
        .map(|(d, w)| i64::from(d - b'0') * w)
        .sum::<i64>();
    Some(stamp(s)? * MINUTE_MS + seconds * 1000 + millis)
}

impl Leg {
    pub fn window(&self) -> Option<(i64, i64)> {
        let lo = wall_ms(&self.first)?;
        let hi = wall_ms(&self.last)?;
        (lo <= hi).then_some((lo, hi))
    }
}

pub struct Search {
    pub token: String,
    pub issue: String,
    period: Option<(i64, i64)>,
    daily: bool,
}

impl Filter {
    pub fn search(&self) -> Result<Search> {
        if !(matches!(
            self.issue.as_str(),
            "" | "bridge" | "timeout" | "status_408" | "warning" | "unknown" | "non_normal"
        ) || self.issue.len() <= 64
            && self
                .issue
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_'))
        {
            return Err("invalid_filter");
        }
        let token = normalize(&self.number, &self.minute)?;
        normalize("", &self.until)?;
        let daily = self.date.is_empty();
        let base = if daily {
            0
        } else {
            day(date(&self.date).ok_or("invalid_filter")?)
        };
        let start = minutes(&self.minute).unwrap_or(0);
        let mut end =
            minutes(&self.until).unwrap_or(if self.minute.is_empty() { 1439 } else { start });
        if end < start {
            end += 1440;
        }
        let period = (!daily || !self.minute.is_empty() || !self.until.is_empty())
            .then_some((base + start, base + end));
        Ok(Search {
            issue: self.issue.clone(),
            token,
            period,
            daily,
        })
    }
}

impl Search {
    pub fn rank(&self, window: Option<(i64, i64)>) -> Option<i64> {
        if let Some((from, to)) = self.period {
            let (start, end) = window?;
            let (lo, hi) = (start / MINUTE_MS, end / MINUTE_MS);
            // Latest daily interval starting on or before the last log minute.
            let offset = if self.daily {
                (hi - from).div_euclid(1440) * 1440
            } else {
                0
            };
            if lo > to + offset || hi < from + offset {
                return None;
            }
        }
        Some(if self.token.is_empty() && self.period.is_none() {
            0
        } else {
            window.map_or(-1, |w| w.0)
        })
    }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct IssueHit {
    pub leg: usize,
    pub anchor: Anchor,
    pub label: String,
    pub later_success: bool,
}

impl Leg {
    fn issues(&self) -> impl Iterator<Item = (&str, &Anchor, &str)> {
        let mut items = Vec::with_capacity(7);
        if let Some(a) = &self.hangup {
            let (key, label) = if self.cause.is_empty() {
                ("unknown", "原因未识别")
            } else {
                (self.cause.as_str(), self.cause.as_str())
            };
            items.push((key, a, label));
            if !self.cause.is_empty() && self.cause != "NORMAL_CLEARING" {
                items.push(("non_normal", a, label));
            }
            if matches!(
                key,
                "NO_ANSWER" | "NO_USER_RESPONSE" | "RECOVERY_ON_TIMER_EXPIRE"
            ) {
                items.push(("timeout", a, label));
            }
        }
        if let Some(a) = &self.status_408 {
            items.push(("status_408", a, "通道状态 408"));
            items.push(("timeout", a, "通道状态 408"));
        }
        if let Some(a) = &self.bridge_failed {
            items.push(("bridge", a, "桥接失败"));
        }
        if let Some(a) = &self.warning {
            items.push(("warning", a, "告警或错误"));
        }
        items.into_iter()
    }
}

impl Summary {
    pub fn issue_keys(&self) -> std::collections::BTreeSet<&str> {
        self.legs
            .iter()
            .flat_map(Leg::issues)
            .map(|(key, _, _)| key)
            .collect()
    }
    pub fn issue_match(&self, key: &str) -> Option<IssueHit> {
        if key.is_empty() {
            return None;
        }
        self.legs
            .iter()
            .enumerate()
            .flat_map(|(leg, l)| {
                l.issues()
                    .filter(move |(k, _, _)| *k == key)
                    .map(move |(_, a, label)| IssueHit {
                        leg,
                        anchor: a.clone(),
                        label: label.to_owned(),
                        later_success: key == "bridge"
                            && !l.ambiguous
                            && l.success_after_failure.is_some(),
                    })
            })
            .min_by_key(|hit| hit.anchor.line)
    }
}
