use domain::{Result, logs::LogEvent};
use regex::Regex;
use serde::Serialize;
pub mod diagnostics;
mod execution;
pub mod health;
mod search;
pub mod sip_flow;
mod stages;
mod system;
pub use search::Search;
use std::{collections::HashMap, sync::LazyLock};

static CALL_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)(?:^|[\s\[(,])(?:variable_sip_call_id|sip_call_id|call-id)\s*[:=]\s*([a-z0-9!%*+_.~@/-]{1,256})(?:[\s\]),;]|$)"
).unwrap()
});

static SIGNAL_STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"entering state \[([a-zA-Z_]{1,24})\]\[([1-6][0-9]{2})\]").unwrap()
});

static ROUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Processing .*?<([^<>]{1,64})>\s*->\s*([^\s]{1,64})").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Originate Resulted in Success: \[.*?\]\s+Peer UUID: ([a-fA-F0-9]{8}(?:-[a-fA-F0-9]{4}){3}-[a-fA-F0-9]{12})(?:\s|$)")
        .unwrap()
});
static CAUSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Hangup .*?\[CS_\w+\]\s+\[([A-Z_0-9]{1,64})\]").unwrap());

#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Anchor {
    pub line: u64,
    pub page: usize,
    pub time: Option<String>,
    #[serde(skip)]
    pub utc_ns: Option<i128>,
}

impl Anchor {
    fn at(event: &LogEvent) -> Self {
        Self {
            line: event.line,
            page: 0,
            time: event
                .timestamp
                .clone()
                .filter(|_| !event.issues.contains(&"invalid_time")),
            utc_ns: event.utc_ns.as_deref().and_then(|s| s.parse().ok()),
        }
    }
}

#[derive(Default, Serialize, serde::Deserialize, Clone)]
pub struct Leg {
    pub execution: Vec<execution::Step>,
    pub execution_total: usize,
    pub first_hangup: Option<execution::Step>,
    #[serde(skip)]
    pub numbers: std::collections::BTreeMap<String, u64>,
    pub sip_ids: Vec<(String, Anchor, usize)>,
    pub more_sip_ids: bool,
    pub answered_ms: Option<u64>,
    pub stages: Vec<stages::Stage>,
    pub route: Option<Anchor>,
    pub ring: Option<Anchor>,
    pub bridge: Option<Anchor>,
    pub bridged: Option<Anchor>,
    pub attempt: Option<Anchor>,
    pub bridge_failed: Option<Anchor>,
    #[serde(skip)]
    pending_bridge: Option<Anchor>,
    failed_attempt: Option<Anchor>,
    success_after_failure: Option<Anchor>,
    pub status_408: Option<Anchor>,
    pub answer: Option<Anchor>,
    pub hangup: Option<Anchor>,
    pub warning: Option<Anchor>,
    pub uuid: String,
    pub channel: String,
    pub caller: String,
    pub target: String,
    pub first: String,
    pub last: String,
    pub cause: String,
    pub warnings: usize,
    pub answered: bool,
    pub closed: bool,
    pub linked_at: Option<u64>,
    pub ambiguous: bool,
    #[serde(skip)]
    peers: Vec<String>,
}
#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Summary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_hit: Option<Anchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_hit: Option<search::IssueHit>,
    #[serde(skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<diagnostics::Finding>,
    pub id: usize,
    pub legs: Vec<Leg>,
    pub count: usize,
    pub keys: usize,
}
#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Row {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<[usize; 2]>,
    pub line: u64,
    pub start: u64,
    pub end: u64,
    pub kind: std::borrow::Cow<'static, str>,
}
struct Call {
    summary: Summary,
    rows: Vec<Row>,
}
#[derive(Default)]
pub struct Index {
    pub health: health::Health,
    calls: Vec<Call>,
    pub skipped: usize,
    pub issues: u64,
}
#[derive(Serialize, Clone)]
pub struct List {
    pub total: usize,
    pub skipped: usize,
    pub issues: u64,
    pub items: Vec<Summary>,
}
#[derive(Default)]
pub struct Builder {
    health: health::Accumulator,
    number_count: usize,
    ids: HashMap<String, usize>,
    legs: Vec<(Leg, Vec<Row>)>,
    skipped: usize,
    count: usize,
}

fn observe(leg: &mut Leg, e: &LogEvent) -> &'static str {
    let msg = e.message.trim_start();
    if let Some(t) = &e.timestamp
        && !e.issues.contains(&"invalid_time")
    {
        if leg.first.is_empty() {
            leg.first = t.clone()
        }
        leg.last = t.clone();
    }
    let warning = matches!(
        e.level.as_deref(),
        Some("WARNING" | "ERR" | "CRIT" | "ALERT")
    );
    leg.warnings += usize::from(warning);
    if warning && leg.warning.is_none() {
        leg.warning = Some(Anchor::at(e));
    }
    if e.uuid.is_none() {
        return "对端引用";
    }
    let kind = classify(leg, e, msg, warning);
    execution::record(leg, e, msg, kind);
    kind
}

fn classify(leg: &mut Leg, e: &LogEvent, msg: &str, warning: bool) -> &'static str {
    let app = msg
        .starts_with("EXECUTE")
        .then(|| execution::application(msg))
        .flatten();
    if let Some(rest) = msg.strip_prefix("New Channel ") {
        if !leg.channel.is_empty() {
            leg.ambiguous = true
        }
        leg.channel = rest
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .chars()
            .take(128)
            .collect();
        "创建通道"
    } else if let Some(m) = ROUTE.captures(msg) {
        leg.attempt.get_or_insert_with(|| Anchor::at(e));
        leg.route.get_or_insert_with(|| Anchor::at(e));
        if leg.target.is_empty() {
            leg.caller = m[1].into();
            leg.target = m[2].into()
        }
        "呼叫路由"
    } else if let Some(m) = LINK.captures(msg) {
        let id = m[1].to_ascii_lowercase();
        if leg.peers.last() != Some(&id) {
            leg.peers.push(id);
        }
        leg.linked_at = Some(e.line);
        "呼出成功"
    } else if msg.starts_with("Hangup ") {
        leg.hangup = Some(Anchor::at(e));
        leg.cause.clear();
        if let Some(m) = CAUSE.captures(msg) {
            leg.cause = m[1].into()
        }
        "挂断"
    } else if msg.starts_with("Close Channel ") {
        leg.closed = true;
        "关闭通道"
    } else if msg.contains("has been answered") || msg.contains("entering state [ready][200]") {
        leg.answered = true;
        leg.answer.get_or_insert_with(|| Anchor::at(e));
        "应答"
    } else if msg.contains("entering state [proceeding][180]") || msg.contains("Ring-Ready") {
        leg.ring.get_or_insert_with(|| Anchor::at(e));
        "振铃"
    } else if msg.contains("entering state [early][183]") {
        "早期响应"
    } else if matches!(app, Some("transfer" | "attended_transfer")) {
        "发起转接"
    } else if app == Some("bridge") {
        leg.attempt.get_or_insert_with(|| Anchor::at(e));
        leg.pending_bridge = Some(Anchor::at(e));
        leg.bridge.get_or_insert_with(|| Anchor::at(e));
        "发起桥接"
    } else if matches!(
        msg.lines().next(),
        Some("CHANNEL_BRIDGE" | "Event-Name: CHANNEL_BRIDGE")
    ) {
        leg.pending_bridge = None;
        if leg.bridge_failed.is_some() {
            leg.success_after_failure
                .get_or_insert_with(|| Anchor::at(e));
        }
        leg.bridged.get_or_insert_with(|| Anchor::at(e));
        "桥接成功"
    } else if msg.starts_with("Bridge Failed ") {
        leg.failed_attempt = leg.pending_bridge.take();
        leg.success_after_failure = None;
        leg.bridge_failed = Some(Anchor::at(e));
        "桥接失败"
    } else if msg.contains("receiving invite") || msg.contains("sending invite") {
        leg.attempt.get_or_insert_with(|| Anchor::at(e));
        "INVITE"
    } else if msg.starts_with("Channel ")
        && msg.contains(" entering state [")
        && msg.contains("][408]")
    {
        leg.status_408 = Some(Anchor::at(e));
        "信令状态 408"
    } else if msg.contains("entering state [") {
        "信令状态"
    } else if warning {
        "告警 / 错误"
    } else if msg.starts_with("EXECUTE") {
        "执行应用"
    } else if msg.starts_with("Dialplan:") {
        "拨号计划"
    } else if msg.contains("State Change ") {
        "状态变更"
    } else if msg.starts_with("m=") || msg.starts_with("a=") || msg.contains("SDP") {
        "媒体描述"
    } else {
        "日志"
    }
}

fn signal_label(kind: &'static str, msg: &str, has_id: bool) -> std::borrow::Cow<'static, str> {
    if msg.starts_with("Channel ")
        && let Some(fields) = SIGNAL_STATE.captures(msg)
    {
        let state = match &fields[1] {
            "received" => "收到呼叫",
            "calling" => "呼出",
            "proceeding" => "呼叫进行中",
            "early" => "早期响应",
            "ready" => "就绪",
            "completing" => "等待确认",
            "completed" => "已完成",
            "terminated" => "终止",
            _ => "信令状态",
        };
        let label = match kind {
            "振铃" | "应答" => kind,
            _ => state,
        };
        return format!("{} · {}", label, &fields[2]).into();
    }
    let label = if msg.starts_with("m=audio ") {
        "SDP 音频"
    } else if msg.starts_with("c=IN ") {
        "SDP 连接"
    } else if matches!(
        msg.trim(),
        "a=sendonly" | "a=recvonly" | "a=inactive" | "a=sendrecv"
    ) {
        "SDP 方向"
    } else if kind == "INVITE" && msg.contains("receiving invite") {
        "收到 INVITE"
    } else if kind == "INVITE" && msg.contains("sending invite") {
        "发送 INVITE"
    } else if has_id
        && matches!(
            kind,
            "日志" | "拨号计划" | "执行应用" | "媒体描述" | "状态变更"
        )
    {
        "Call-ID 记录"
    } else {
        kind
    };
    label.into()
}

impl Row {
    pub fn key(&self) -> bool {
        !matches!(
            self.kind.as_ref(),
            "日志" | "拨号计划" | "状态变更" | "执行应用" | "媒体描述"
        )
    }
}
impl Builder {
    pub fn push(&mut self, e: LogEvent) -> Result<()> {
        self.health.observe(&e);
        let reference = if e.uuid.is_none() {
            LINK.captures(e.message.trim_start())
                .map(|m| m[1].to_ascii_lowercase())
        } else {
            None
        };
        let Some(id) = e.uuid.as_ref().or(reference.as_ref()) else {
            self.skipped += 1;
            return Ok(());
        };
        let reused = self.ids.get(id).copied().filter(|&i| {
            self.legs[i].0.closed && e.message.trim_start().starts_with("New Channel ")
        });
        if let Some(i) = reused {
            self.legs[i].0.ambiguous = true;
            self.ids.remove(id);
        }
        if self.count >= 2_000_000 || (self.legs.len() >= 50000 && !self.ids.contains_key(id)) {
            return Err("call_limit");
        }
        self.count += 1;
        let i = *self.ids.entry(id.clone()).or_insert_with(|| {
            self.legs.push((
                Leg {
                    uuid: id.clone(),
                    ambiguous: reused.is_some(),
                    ..Default::default()
                },
                Vec::new(),
            ));
            self.legs.len() - 1
        });
        let (leg, rows) = &mut self.legs[i];
        let kind = observe(leg, &e);
        let mut has_id = false;
        if e.uuid.is_some() && !leg.more_sip_ids {
            for matched in CALL_ID.captures_iter(&e.message) {
                let value = &matched[1];
                if e.shortened && matched.get(1).is_some_and(|m| m.end() == e.message.len()) {
                    continue;
                }
                has_id = true;
                if !leg.sip_ids.iter().any(|(id, ..)| id == value) {
                    if leg.sip_ids.len() == 4 {
                        leg.more_sip_ids = true;
                        break;
                    }
                    leg.sip_ids.push((value.into(), Anchor::at(&e), 0));
                }
            }
        }
        let before = leg.numbers.len();
        for number in e.body_numbers {
            leg.numbers.entry(number).or_insert(e.line);
        }
        self.number_count += leg.numbers.len() - before;
        if self.number_count > 1_000_000 {
            return Err("number_limit");
        }
        rows.push(Row {
            pages: None,
            line: e.line,
            start: e.start.parse().map_err(|_| "offset")?,
            end: e.end.parse().map_err(|_| "offset")?,
            kind: signal_label(kind, e.message.trim_start(), has_id),
        });
        Ok(())
    }
    pub fn finish(mut self, issues: u64) -> Index {
        let mut index = Index {
            skipped: self.skipped,
            issues,
            ..Default::default()
        };
        let mut neighbors = vec![Vec::new(); self.legs.len()];
        for (i, (leg, _)) in self.legs.iter_mut().enumerate() {
            for peer in std::mem::take(&mut leg.peers) {
                if let Some(&j) = self.ids.get(&peer).filter(|&&j| j != i) {
                    neighbors[i].push(j);
                    neighbors[j].push(i);
                } else {
                    leg.ambiguous = true
                }
            }
        }
        for links in &mut neighbors {
            links.sort_unstable();
            links.dedup()
        }
        for (i, links) in neighbors.iter().enumerate() {
            if self.legs[i].1.is_empty() {
                continue;
            }
            let (mut leg, mut rows) = std::mem::take(&mut self.legs[i]);
            let mut legs = Vec::new();
            if let [j] = links.as_slice()
                && neighbors[*j].len() == 1
                && !leg.ambiguous
                && !self.legs[*j].0.ambiguous
            {
                let (other, more) = std::mem::take(&mut self.legs[*j]);
                legs.push(other);
                rows.extend(more);
                rows.sort_unstable_by_key(|r| r.line);
            } else if !links.is_empty() {
                leg.ambiguous = true
            }
            legs.insert(0, leg);
            let mut keys = 0;
            let mut anchors: Vec<_> = legs
                .iter_mut()
                .flat_map(|leg| {
                    [
                        &mut leg.route,
                        &mut leg.ring,
                        &mut leg.bridge,
                        &mut leg.bridged,
                        &mut leg.answer,
                        &mut leg.hangup,
                        &mut leg.warning,
                        &mut leg.attempt,
                        &mut leg.bridge_failed,
                        &mut leg.failed_attempt,
                        &mut leg.success_after_failure,
                        &mut leg.status_408,
                    ]
                })
                .flatten()
                .collect();
            let mut flow_starts = Vec::new();
            // Derive both positions after the final merge, in original file order.
            for (position, row) in rows.iter_mut().enumerate().filter(|(_, r)| r.key()) {
                if keys > 0 && keys % 50 == 0 {
                    flow_starts.push(row.line);
                }
                row.pages = Some([position / 50, keys / 50]);
                for anchor in &mut anchors {
                    if anchor.line == row.line {
                        anchor.page = keys / 50;
                    }
                }
                keys += 1;
            }
            for leg in &mut legs {
                for step in leg.execution.iter_mut().chain(&mut leg.first_hangup) {
                    step.flow_page = flow_starts.partition_point(|&line| line <= step.anchor.line);
                    step.anchor.page = body_anchor(&rows, step.anchor.line).page;
                }
                for (_, anchor, flow_page) in &mut leg.sip_ids {
                    let position = rows.partition_point(|r| r.line < anchor.line);
                    anchor.page = position / 50;
                    if let Some(pages) = rows[position].pages {
                        *flow_page = pages[1];
                    }
                }
                leg.build_stages();
            }
            let summary = Summary {
                body_hit: None,
                issue_hit: None,
                findings: Vec::new(),
                id: index.calls.len(),
                legs,
                count: rows.len(),
                keys,
            };
            self.health.group(&summary, &rows);
            index.calls.push(Call { summary, rows });
        }
        index.health = self.health.finish();
        index
    }
}
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub struct Filter {
    pub issue: String,
    pub date: String,
    pub until: String,
    #[serde(default)]
    pub rebuild: bool,
    pub number: String,
    pub minute: String,
}

impl Index {
    pub fn entries(&self) -> impl Iterator<Item = (&Summary, &[Row])> {
        self.calls.iter().map(|c| (&c.summary, c.rows.as_slice()))
    }
    pub fn list(&self, query: &str, page: usize) -> Result<List> {
        self.search(query, "", page)
    }
    pub fn search(&self, query: &str, minute: &str, page: usize) -> Result<List> {
        self.filtered(
            &Filter {
                number: query.into(),
                minute: minute.into(),
                ..Default::default()
            }
            .search()?,
            page,
        )
    }
    pub fn filtered(&self, search: &Search, page: usize) -> Result<List> {
        let q = &search.token;
        let mut ranked = Vec::new();
        for call in &self.calls {
            if !search.issue.is_empty() && call.summary.issue_match(&search.issue).is_none() {
                continue;
            }
            let direct = q.is_empty() || call.summary.matches_identity(q);
            let hit = if direct {
                None
            } else {
                call.summary
                    .legs
                    .iter()
                    .filter_map(|leg| leg.numbers.get(q))
                    .min()
                    .copied()
            };
            if !direct && hit.is_none() {
                continue;
            }
            if let Some(time) = call
                .summary
                .legs
                .iter()
                .filter_map(|leg| search.rank(leg.window()))
                .max()
            {
                ranked.push((!direct, std::cmp::Reverse(time), call.summary.id, hit));
            }
        }
        ranked.sort_unstable();
        let total = ranked.len();
        let items = ranked
            .into_iter()
            .skip(page.saturating_mul(25))
            .take(25)
            .map(|(_, _, id, hit)| {
                let call = &self.calls[id];
                let mut summary = call.summary.clone();
                summary.issue_hit = summary.issue_match(&search.issue);
                summary.body_hit = hit.map(|line| body_anchor(&call.rows, line));
                summary
            })
            .collect();
        Ok(List {
            total,
            items,
            skipped: self.skipped,
            issues: self.issues,
        })
    }
    pub fn rows(&self, id: usize, keys: bool, page: usize) -> Result<impl Iterator<Item = &Row>> {
        Ok(self
            .calls
            .get(id)
            .ok_or("offset")?
            .rows
            .iter()
            .filter(move |r| !keys || r.key())
            .skip(page.saturating_mul(50))
            .take(50))
    }
}

pub fn normalize(query: &str, minute: &str) -> Result<String> {
    let input = query.trim();
    let q = if input.len() == 36 && input.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
        input.to_ascii_lowercase()
    } else if input
        .strip_prefix('+')
        .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    {
        input[1..].into()
    } else {
        input.into()
    };
    if query.len() > 256
        || !(minute.is_empty()
            || (minute.len() == 5
                && minute.as_bytes()[2] == b':'
                && minute
                    .bytes()
                    .enumerate()
                    .all(|(i, b)| i == 2 || b.is_ascii_digit())
                && &minute[..2] <= "23"
                && &minute[3..] <= "59"))
    {
        return Err("invalid_filter");
    }
    Ok(q)
}
pub fn body_anchor(rows: &[Row], line: u64) -> Anchor {
    Anchor {
        line,
        page: rows.partition_point(|r| r.line < line) / 50,
        time: None,
        utc_ns: None,
    }
}
impl Summary {
    pub fn matches_identity(&self, token: &str) -> bool {
        self.legs.iter().any(|leg| leg.tokens().any(|n| n == token))
    }
}
impl Leg {
    pub fn tokens(&self) -> impl Iterator<Item = &str> {
        let user = self
            .channel
            .split('@')
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default();
        std::iter::once(self.uuid.as_str())
            .chain(self.sip_ids.iter().map(|(id, ..)| id.as_str()))
            .chain(
                [self.caller.as_str(), self.target.as_str(), user]
                    .into_iter()
                    .flat_map(|s| s.split(|c: char| !c.is_ascii_digit()))
                    .filter(|n| !n.is_empty()),
            )
    }
}
