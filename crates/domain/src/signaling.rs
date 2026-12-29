use serde::{Deserialize, Serialize, Serializer};

pub const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Trace,
    Stream,
    Single,
    Sdp,
}

fn decimal<S: Serializer>(value: &u64, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

#[derive(Debug, Serialize, Clone, Copy)]
pub struct Span {
    #[serde(serialize_with = "decimal")]
    pub start: u64,
    #[serde(serialize_with = "decimal")]
    pub end: u64,
}

#[derive(Debug, Serialize)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub span: Span,
}

#[derive(Debug, Default, Serialize)]
pub struct Sip {
    pub start_line: String,
    pub method: Option<String>,
    pub status: Option<u16>,
    pub headers: Vec<Field>,
    pub call_id: Option<String>,
    pub cseq: Option<String>,
    pub branch: Option<String>,
    pub from_tag: Option<String>,
    pub to_tag: Option<String>,
    pub content_type: Option<String>,
    pub body: Option<Span>,
    pub issues: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct FieldRef {
    pub session: bool,
    pub index: usize,
}

#[derive(Debug, Serialize)]
pub struct AudioReview {
    pub direction: &'static str,
    pub direction_field: Option<FieldRef>,
    pub connection: Option<FieldRef>,
    pub multiple_connections: bool,
}

#[derive(Debug, Serialize)]
pub struct Media {
    pub audio: Option<AudioReview>,
    pub declaration: Field,
    pub kind: String,
    pub port: Option<u16>,
    pub protocol: String,
    pub formats: Vec<String>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Default, Serialize)]
pub struct Sdp {
    pub session: Vec<Field>,
    pub media: Vec<Media>,
    pub issues: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Signaling {
    pub span: Span,
    pub sip: Option<Sip>,
    pub sdp: Option<Sdp>,
    pub more: bool,
    pub version: &'static str,
}

pub fn issue(list: &mut Vec<&'static str>, code: &'static str) {
    if !list.contains(&code) {
        list.push(code)
    }
}
