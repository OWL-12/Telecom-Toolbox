use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogQuery {
    pub level: String,
    pub uuid: String,
    pub keyword: String,
    pub phone: String,
    pub merge: bool,
    pub gbk: bool,
    pub offset_minutes: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEvent {
    #[serde(skip)]
    pub body_numbers: std::collections::BTreeSet<String>,
    pub line: u64,
    pub last_line: u64,
    pub start: String,
    pub end: String,
    pub timestamp: Option<String>,
    pub utc_ns: Option<String>,
    pub uuid: Option<String>,
    pub level: Option<String>,
    pub location: Option<String>,
    pub message: String,
    pub shortened: bool,
    pub issues: Vec<&'static str>,
}

#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct Position {
    pub offset: u64,
    pub lines: u64,
    pub issues: u64,
    pub recognized: u64,
}

#[derive(Debug, Serialize)]
pub struct LogPage {
    pub events: Vec<LogEvent>,
    #[serde(skip)]
    pub position: Position,
    pub scanned: String,
    pub lines: u64,
    pub issues: u64,
    pub recognized: u64,
    pub more: bool,
    pub version: &'static str,
    pub coverage: &'static str,
}
