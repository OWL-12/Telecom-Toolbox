use super::{Store, db};
use application::checksum;
use domain::{Experience, Result};
use rusqlite::{Connection, TransactionBehavior, params};

const SCHEMA: &str = include_str!("../migrations/experiences_001.sql");

impl Store {
    pub(super) fn experience_db(&self) -> Result<Connection> {
        let mut conn = Connection::open(self.root.join("experiences.sqlite")).map_err(db)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))
            .map_err(db)?;
        let hash = checksum(SCHEMA.as_bytes());
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let version: i64 = tx
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        match version {
            0 => {
                tx.execute_batch(SCHEMA).map_err(db)?;
                tx.execute("INSERT INTO experience_schema VALUES(?)", [hash])
                    .map_err(db)?;
                tx.pragma_update(None, "user_version", 1).map_err(db)?;
            }
            1 => {
                let valid: bool = tx
                    .query_row(
                        "SELECT count(*)=1 AND max(checksum)=? FROM experience_schema",
                        [hash],
                        |r| r.get(0),
                    )
                    .map_err(db)?;
                if !valid {
                    return Err("schema_mismatch");
                }
            }
            _ => return Err("schema_version"),
        }
        tx.commit().map_err(db)?;
        Ok(conn)
    }

    pub fn save_experience(&self, item: &Experience) -> Result<i64> {
        item.validate()?;
        let conn = self.experience_db()?;
        let symptom = item.symptom.trim();
        let cause = item.cause.trim();
        let solution = item.solution.trim();
        if let Some(id) = item.id {
            let changed=conn.execute("UPDATE experiences SET topic=?,symptom=?,cause=?,solution=?,updated=unixepoch(),revision=revision+1 WHERE id=? AND revision=?",
                params![item.topic.trim(),symptom,cause,solution,id,item.revision]).map_err(db)?;
            if changed == 0 {
                return Err("experience_changed");
            }
            Ok(id)
        } else {
            conn.execute(
                "INSERT INTO experiences(topic,symptom,cause,solution) VALUES(?,?,?,?)",
                params![item.topic.trim(), symptom, cause, solution],
            )
            .map_err(db)?;
            Ok(conn.last_insert_rowid())
        }
    }

    pub fn experiences(&self, topic: &str, keyword: &str, page: usize) -> Result<Vec<Experience>> {
        if keyword.chars().count() > 120 || topic.chars().count() > 160 {
            return Err("invalid_filter");
        }
        let offset = page.checked_mul(10).ok_or("offset")?;
        let conn = self.experience_db()?;
        let clause = if topic.is_empty() {
            "?1=''"
        } else {
            "topic=?1"
        };
        let mut stmt=conn.prepare(&format!("SELECT id,revision,topic,symptom,cause,solution,updated
            FROM experiences WHERE {clause} AND (?2='' OR instr(lower(topic||char(10)||symptom||char(10)||cause||char(10)||solution),lower(?2))>0)
            ORDER BY updated DESC,id DESC LIMIT 11 OFFSET ?3")).map_err(db)?;
        stmt.query_map(params![topic, keyword.trim(), offset], |r| {
            Ok(Experience {
                id: r.get(0)?,
                revision: r.get(1)?,
                topic: r.get(2)?,
                symptom: r.get(3)?,
                cause: r.get(4)?,
                solution: r.get(5)?,
                updated: r.get(6)?,
            })
        })
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
    }
}
