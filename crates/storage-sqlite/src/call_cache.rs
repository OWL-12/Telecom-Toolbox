use super::{Store, db, io_code, key_path};
use domain::Result;
use rusqlite::{Connection, OptionalExtension, params};

pub struct Cache {
    conn: Connection,
    fingerprint: String,
}
pub struct Publisher<'a>(&'a Connection);

impl Store {
    // Serialize expensive builds, but release the preview handle before parsing.
    pub fn with_call_source<T>(
        &self,
        case: i64,
        artifact: i64,
        check: impl Fn() -> Result<()>,
        run: impl FnOnce(&mut std::fs::File, u64) -> Result<T>,
    ) -> Result<T> {
        let _guard = self.building.lock().map_err(|_| "worker")?;
        check()?;
        let (mut file, size) = self.with_verified(
            case,
            artifact,
            |_| check(),
            |source, size| {
                // try_clone shares the seek pointer. Reopen while the Windows share lock is held.
                #[cfg(windows)]
                let file = {
                    let _ = source;
                    let key: String = Self::connect(&self.root)?
                        .query_row(
                            "SELECT managed_key FROM artifacts WHERE case_id=? AND id=?",
                            params![case, artifact],
                            |r| r.get(0),
                        )
                        .map_err(db)?;
                    application::open_stable(&key_path(&self.root, &key)?)?
                };
                #[cfg(not(windows))]
                let file = source.try_clone().map_err(io_code)?;
                Ok((file, size))
            },
        )?;
        run(&mut file, size)
    }
    pub fn artifact_digest(&self, case_id: i64, artifact: i64) -> Result<String> {
        Self::connect(&self.root)?
            .query_row(
                "SELECT sha256 FROM artifacts WHERE case_id=? AND id=?",
                params![case_id, artifact],
                |row| row.get(0),
            )
            .map_err(db)
    }
    pub fn imported_artifact(&self, case_id: i64, job: i64) -> Result<i64> {
        Self::connect(&self.root)?
            .query_row(
                "SELECT artifact_id FROM artifact_imports WHERE case_id=? AND job_id=?",
                params![case_id, job],
                |r| r.get(0),
            )
            .map_err(db)
    }

    // Separate derived data from the authoritative case database.
    pub fn call_cache(&self, case_id: i64, artifact: i64, version: &str) -> Result<Cache> {
        let (key, hash, size): (String, String, i64) = Self::connect(&self.root)?
            .query_row(
                "SELECT managed_key,sha256,size_bytes FROM artifacts WHERE case_id=? AND id=?",
                params![case_id, artifact],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or("missing")?;
        let dir = self.root.join("call-cache-v1");
        std::fs::create_dir_all(&dir).map_err(io_code)?;
        let conn = Connection::open(key_path(&dir, &key)?.with_extension("sqlite")).map_err(db)?;
        conn.pragma_update(None, "foreign_keys", true).map_err(db)?;
        conn.execute_batch(include_str!("call_cache.sql"))
            .map_err(db)?;
        Ok(Cache {
            conn,
            fingerprint: format!("{case_id}/{artifact}/{hash}/{size}/{version}"),
        })
    }
}

impl Cache {
    pub fn health(&self) -> Result<String> {
        self.conn.query_row("SELECT h.payload FROM health h JOIN manifest m USING(singleton) WHERE m.fingerprint=?", [&self.fingerprint],|row|row.get(0)).map_err(|_|"cache_invalid")
    }
    pub fn metadata(&self) -> Result<Option<(usize, u64)>> {
        self.conn
            .query_row(
                "SELECT skipped,issues FROM manifest WHERE fingerprint=?",
                [&self.fingerprint],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)
    }
    pub fn publish(
        &mut self,
        skipped: usize,
        issues: u64,
        fill: impl FnOnce(&Publisher<'_>) -> Result<()>,
    ) -> Result<()> {
        let tx = self.conn.transaction().map_err(db)?;
        tx.execute_batch("DELETE FROM manifest; DELETE FROM health; DELETE FROM spans; DELETE FROM windows; DELETE FROM body_hits; DELETE FROM lookup; DELETE FROM call_issues; DELETE FROM summaries;").map_err(db)?;
        fill(&Publisher(&tx))?;
        tx.execute(
            "INSERT INTO manifest VALUES(1,?,?,?)",
            params![self.fingerprint, skipped, issues],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }
    pub fn search(
        &self,
        token: &str,
        issue: &str,
        page: usize,
        rank: impl Fn(Option<(i64, i64)>) -> Option<i64>,
    ) -> Result<(usize, Vec<String>)> {
        let offset = page.checked_mul(25).ok_or("offset")?;
        if token.is_empty() && rank(None).is_some() && issue.is_empty() {
            let total = self
                .conn
                .query_row("SELECT count(*) FROM summaries", [], |r| r.get(0))
                .map_err(db)?;
            let mut stmt = self
                .conn
                .prepare("SELECT payload FROM summaries ORDER BY id LIMIT 25 OFFSET ?")
                .map_err(db)?;
            let items = stmt
                .query_map([offset], |r| r.get(0))
                .map_err(db)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db)?;
            return Ok((total, items));
        }
        // Keep payloads on disk until after ranking. Each group may have two channel windows.
        let sql = if token.is_empty() && !issue.is_empty() {
            "SELECT i.id,0,w.lo,w.hi FROM call_issues i LEFT JOIN windows w ON w.id=i.id WHERE i.issue=?2"
        } else if token.is_empty() {
            "SELECT s.id,0,w.lo,w.hi FROM summaries s LEFT JOIN windows w ON w.id=s.id WHERE ?1='' AND ?2=''"
        } else {
            "SELECT l.id,b.id IS NOT NULL,w.lo,w.hi FROM lookup l
             LEFT JOIN body_hits b ON b.token=l.token AND b.id=l.id
             LEFT JOIN windows w ON w.id=l.id WHERE l.token=?1
             AND (?2='' OR EXISTS(SELECT 1 FROM call_issues i WHERE i.issue=?2 AND i.id=l.id))"
        };
        let mut stmt = self.conn.prepare(sql).map_err(db)?;
        let mut rows = stmt.query([token, issue]).map_err(db)?;
        let mut candidates = std::collections::HashMap::new();
        while let Some(row) = rows.next().map_err(db)? {
            let id: usize = row.get(0).map_err(db)?;
            let body: bool = row.get(1).map_err(db)?;
            let window = match row.get::<_, Option<String>>(2).map_err(db)? {
                Some(lo) => Some((
                    lo.parse().map_err(|_| "cache_invalid")?,
                    row.get::<_, String>(3)
                        .map_err(db)?
                        .parse()
                        .map_err(|_| "cache_invalid")?,
                )),
                None => None,
            };
            if let Some(time) = rank(window) {
                let entry = candidates.entry((body, id)).or_insert(time);
                *entry = (*entry).max(time);
            }
        }
        let mut ranked: Vec<_> = candidates
            .into_iter()
            .map(|((body, id), time)| (body, std::cmp::Reverse(time), id))
            .collect();
        ranked.sort_unstable();
        let total = ranked.len();
        let mut fetch = self
            .conn
            .prepare("SELECT payload FROM summaries WHERE id=?")
            .map_err(db)?;
        let items = ranked
            .into_iter()
            .skip(offset)
            .take(25)
            .map(|(_, _, id)| fetch.query_row([id], |r| r.get(0)).map_err(db))
            .collect::<Result<Vec<_>>>()?;
        Ok((total, items))
    }
    pub fn body_hit(&self, id: usize, token: &str) -> Result<(u64, usize)> {
        self.conn
            .query_row(
                "SELECT line,page FROM body_hits WHERE token=? AND id=?",
                params![token, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db)
    }
    pub fn spans(&self, id: usize, keys: bool, page: usize) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT payload FROM spans WHERE id=? AND highlights=? AND page=?",
                params![id, keys, page],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)
    }
}

impl Publisher<'_> {
    pub fn issue(&self, id: usize, key: &str) -> Result<()> {
        self.0
            .prepare_cached("INSERT INTO call_issues(issue,id) VALUES(?,?)")
            .map_err(db)?
            .execute(params![key, id])
            .map_err(db)?;
        Ok(())
    }
    pub fn health(&self, payload: &str) -> Result<()> {
        self.0
            .execute("INSERT INTO health VALUES(1,?)", [payload])
            .map_err(db)?;
        Ok(())
    }
    fn insert(&self, sql: &str, values: impl rusqlite::Params) -> Result<()> {
        self.0
            .prepare_cached(sql)
            .map_err(db)?
            .execute(values)
            .map_err(db)?;
        Ok(())
    }
    pub fn summary(&self, id: usize, payload: &str) -> Result<()> {
        self.insert("INSERT INTO summaries VALUES(?,?)", params![id, payload])
    }
    pub fn token(&self, id: usize, token: &str) -> Result<()> {
        self.insert(
            "INSERT OR IGNORE INTO lookup VALUES(?,?)",
            params![token, id],
        )
    }
    pub fn body_hit(&self, id: usize, token: &str, line: u64, page: usize) -> Result<()> {
        self.token(id, token)?;
        self.insert("INSERT INTO body_hits VALUES(?,?,?,?) ON CONFLICT(token,id) DO UPDATE SET line=excluded.line,page=excluded.page WHERE excluded.line<body_hits.line",params![token,id,line,page])
    }
    pub fn window(&self, id: usize, start: &str, end: &str) -> Result<()> {
        self.insert(
            "INSERT OR IGNORE INTO windows VALUES(?,?,?)",
            params![id, start, end],
        )
    }
    pub fn spans(&self, id: usize, keys: bool, page: usize, payload: &str) -> Result<()> {
        self.insert(
            "INSERT INTO spans VALUES(?,?,?,?)",
            params![id, keys, page, payload],
        )
    }
}
