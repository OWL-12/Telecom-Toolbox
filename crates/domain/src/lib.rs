use serde::Serialize;

pub mod logs;

#[derive(Debug, serde::Deserialize, Serialize)]
pub struct Experience {
    pub id: Option<i64>,
    pub revision: i64,
    pub topic: String,
    pub symptom: String,
    pub cause: String,
    pub solution: String,
    pub updated: i64,
}

impl Experience {
    pub fn validate(&self) -> Result<()> {
        for (field, max) in [
            (&self.symptom, 240),
            (&self.cause, 2000),
            (&self.solution, 4000),
        ] {
            if field.trim().is_empty() || field.chars().count() > max || field.contains('\0') {
                return Err("experience_invalid");
            }
        }
        if self.topic.chars().count() > 160 || self.topic.contains('\0') {
            return Err("experience_invalid");
        }
        Ok(())
    }
}
pub mod signaling;

#[derive(Debug, Serialize)]
pub struct Case {
    pub id: i64,
    pub title: String,
    pub archived: bool,
    pub files: i64,
}

#[derive(Debug, Serialize)]
pub struct Job {
    pub id: i64,
    pub name: String,
    pub state: String,
    pub size: String,
    pub progress: String,
    pub error: Option<String>,
    pub artifact: Option<i64>,
    pub sha256: Option<String>,
    pub created: i64,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub offset: String,
    pub end: String,
    pub text: String,
    pub hex: String,
}

pub type Result<T> = std::result::Result<T, &'static str>;
pub const PAGE_BYTES: usize = 16 * 1024;
pub const PAGE_ROWS: i64 = 100;
