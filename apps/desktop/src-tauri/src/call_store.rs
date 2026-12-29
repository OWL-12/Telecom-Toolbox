use crate::call_index;
use correlation::{Filter, Index, List, Row};
use domain::Result;
use std::{
    collections::VecDeque,
    io::{Read, Seek},
};
use storage_sqlite::{Store, call_cache::Cache};

// Bump when parsing, grouping, projection, or page layout changes.
pub(crate) const FORMAT: &str = "fs-utf8-merge-v2/relations-v3/pages-v2/numbers-v1/stages-v3/sip-ids-v2/execution-v3/health-v1/issues-v1/system-v2";
pub use crate::call_index::Events;
type PageKey = (usize, bool, usize);
enum Source {
    Disk(Cache, usize, u64),
    Memory(Index),
}
pub struct Reader {
    source: Source,
    pub status: &'static str,
    recent: VecDeque<(PageKey, Events)>,
}

fn publish(db: &mut Cache, index: &Index, check: &impl Fn() -> Result<()>) -> Result<()> {
    db.publish(index.skipped, index.issues, |writer| {
        writer.health(&serde_json::to_string(&index.health).map_err(|_| "cache_invalid")?)?;
        for (call, rows) in index.entries() {
            check()?;
            let id = call.id;
            writer.summary(
                id,
                &serde_json::to_string(call).map_err(|_| "cache_invalid")?,
            )?;
            for issue in call.issue_keys() {
                writer.issue(id, issue)?;
            }
            for leg in &call.legs {
                for (token, &line) in &leg.numbers {
                    if call.matches_identity(token) {
                        continue;
                    }
                    let anchor = correlation::body_anchor(rows, line);
                    writer.body_hit(id, token, line, anchor.page)?;
                }
                for token in leg.tokens() {
                    writer.token(id, token)?
                }
                if let Some((start, end)) = leg.window() {
                    writer.window(id, &start.to_string(), &end.to_string())?;
                }
            }
            for keys in [false, true] {
                let mut iter = rows.iter().filter(|r| !keys || r.key());
                for page in 0.. {
                    check()?;
                    let chunk = iter.by_ref().take(50).collect::<Vec<_>>();
                    if chunk.is_empty() {
                        break;
                    }
                    let json = serde_json::to_string(&chunk).map_err(|_| "cache_invalid")?;
                    writer.spans(id, keys, page, &json)?;
                }
            }
        }
        check()
    })
}

pub fn open(
    store: &Store,
    case: i64,
    artifact: i64,
    rebuild: bool,
    check: impl Fn() -> Result<()>,
) -> Result<Reader> {
    // Ready indexes on other artifacts must not wait for a background scan.
    if !rebuild
        && let Ok(db) = store.call_cache(case, artifact, FORMAT)
        && let Ok(Some((skipped, issues))) = db.metadata()
    {
        store.with_verified(case, artifact, |_| check(), |_, _| check())?;
        return Ok(Reader {
            source: Source::Disk(db, skipped, issues),
            status: "reused",
            recent: VecDeque::new(),
        });
    }
    let (source, status) = store.with_call_source(case, artifact, &check, |file, size| {
        check()?;
        let mut cache = store.call_cache(case, artifact, FORMAT);
        if !rebuild
            && let Ok(db) = cache.as_ref()
            && let Ok(Some((skipped, issues))) = db.metadata()
        {
            return Ok((Source::Disk(cache?, skipped, issues), "reused"));
        }
        let index = call_index::scan(file, size, &check)?;
        if let Ok(db) = cache.as_mut() {
            match publish(db, &index, &check) {
                Ok(()) => {
                    return Ok((Source::Disk(cache?, index.skipped, index.issues), "built"));
                }
                Err("cancelled") => return Err("cancelled"),
                Err(_) => {}
            }
        }
        Ok((Source::Memory(index), "memory"))
    })?;
    Ok(Reader {
        source,
        status,
        recent: VecDeque::new(),
    })
}

impl Reader {
    pub fn health(&self) -> Result<correlation::health::Health> {
        match &self.source {
            Source::Memory(index) => Ok(index.health.clone()),
            Source::Disk(db, ..) => {
                serde_json::from_str(&db.health()?).map_err(|_| "cache_invalid")
            }
        }
    }
    pub fn filtered(&self, filter: &Filter, page: usize) -> Result<List> {
        let search = filter.search()?;
        match &self.source {
            Source::Memory(index) => index.filtered(&search, page),
            Source::Disk(db, skipped, issues) => {
                let token = &search.token;
                let (total, items) =
                    db.search(token, &search.issue, page, |window| search.rank(window))?;
                let items = items
                    .iter()
                    .map(|s| {
                        let mut call: correlation::Summary =
                            serde_json::from_str(s).map_err(|_| "cache_invalid")?;
                        if !token.is_empty() && !call.matches_identity(token) {
                            let (line, page) = db.body_hit(call.id, token)?;
                            call.body_hit = Some(correlation::Anchor {
                                line,
                                page,
                                time: None,
                                utc_ns: None,
                            });
                        }
                        if !search.issue.is_empty() {
                            call.issue_hit =
                                Some(call.issue_match(&search.issue).ok_or("cache_invalid")?);
                        }
                        Ok(call)
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(List {
                    items,
                    total,
                    skipped: *skipped,
                    issues: *issues,
                })
            }
        }
    }
    pub fn report_page(&self, call: usize, keys: bool, page: usize) -> Result<Vec<Row>> {
        match &self.source {
            Source::Memory(index) => Ok(index.rows(call, keys, page)?.cloned().collect()),
            Source::Disk(db, ..) => {
                let json = db.spans(call, keys, page)?.ok_or("cache_invalid")?;
                let rows: Vec<Row> = serde_json::from_str(&json).map_err(|_| "cache_invalid")?;
                if rows.len() > 50 {
                    return Err("cache_invalid");
                }
                Ok(rows)
            }
        }
    }

    pub fn events(
        &mut self,
        file: &mut (impl Read + Seek),
        call: usize,
        keys: bool,
        page: usize,
        check: impl FnMut() -> Result<()>,
    ) -> Result<Events> {
        let key = (call, keys, page);
        let events = if let Some(pos) = self.recent.iter().position(|(k, _)| *k == key) {
            self.recent.remove(pos).ok_or("offset")?.1
        } else {
            match &self.source {
                Source::Memory(idx) => call_index::events(file, idx, call, keys, page, check)?,
                Source::Disk(db, ..) => {
                    let Some(json) = db.spans(call, keys, page)? else {
                        return Ok(vec![]);
                    };
                    let rows: Vec<Row> =
                        serde_json::from_str(&json).map_err(|_| "cache_invalid")?;
                    if rows.len() > 50 {
                        return Err("cache_invalid");
                    }
                    call_index::read_rows(file, rows.iter(), check)?
                }
            }
        };
        self.recent.push_front((key, events.clone()));
        self.recent.truncate(8);
        Ok(events)
    }
}
