mod backup;
pub mod call_cache;
mod experiences;
use application::{ImportRepository, checksum, io_code, open_stable, transfer};
use domain::{Case, Job, PAGE_BYTES, PAGE_ROWS, Preview, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

const INITIAL: &str = include_str!("../migrations/001_initial.sql");
const ACTIVE: &str =
    "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('copying','verifying','cancelling'))";

fn db(error: rusqlite::Error) -> &'static str {
    if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
        "disk_full"
    } else {
        "database"
    }
}

fn key_path(root: &Path, key: &str) -> Result<PathBuf> {
    if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid_key");
    }
    Ok(root.join(key))
}

pub struct Store {
    building: Mutex<()>,
    writer: Mutex<Connection>,
    verified: Mutex<Option<(String, File)>>,
    root: PathBuf,
    _lock: File,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root).map_err(io_code)?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("workspace.lock"))
            .map_err(io_code)?;
        lock.try_lock().map_err(|_| "workspace_busy")?;
        let mut conn = Self::connect(root)?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        let hash = checksum(INITIAL.as_bytes());
        match version {
            0 => {
                let tx = conn.transaction().map_err(db)?;
                tx.execute_batch(INITIAL).map_err(db)?;
                tx.execute(
                    "INSERT INTO schema_migrations(version,name,checksum) VALUES(1,'initial',?1)",
                    [&hash],
                )
                .map_err(db)?;
                tx.pragma_update(None, "user_version", 1).map_err(db)?;
                tx.commit().map_err(db)?;
            }
            1 => {
                let valid: bool = conn.query_row(
                    "SELECT count(*)=1 AND max(version)=1 AND max(checksum)=?1 FROM schema_migrations",
                    [hash], |row| row.get(0),
                ).map_err(db)?;
                if !valid {
                    return Err("schema_mismatch");
                }
            }
            _ => return Err("schema_version"),
        }
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(db)?;
        conn.execute("UPDATE jobs SET state='failed',error_code='interrupted' WHERE state IN ('copying','verifying','cancelling')",[]).map_err(db)?;
        // A final file can survive a crash between publication and the SQLite commit.
        let mut stmt = conn
            .prepare("SELECT id,file_key FROM jobs WHERE state IN ('failed','cancelled')")
            .map_err(db)?;
        let pending = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db)?;
        drop(stmt);
        for (id, key) in pending {
            let path = key_path(root, &key)?;
            if path.exists() {
                conn.execute("UPDATE jobs SET error_code='orphan' WHERE id=?1", [id])
                    .map_err(db)?;
            }
            let part = path.with_extension("part");
            if part.is_file() {
                fs::remove_file(part).map_err(io_code)?;
            }
        }
        Ok(Self {
            building: Mutex::new(()),
            writer: Mutex::new(conn),
            verified: Mutex::new(None),
            root: root.to_owned(),
            _lock: lock,
        })
    }

    fn connect(root: &Path) -> Result<Connection> {
        let conn = Connection::open(root.join("workspace.sqlite")).map_err(db)?;
        conn.pragma_update(None, "foreign_keys", true).map_err(db)?;
        conn.busy_timeout(Duration::from_secs(3)).map_err(db)?;
        Ok(conn)
    }
    fn writer(&self) -> Result<MutexGuard<'_, Connection>> {
        self.writer.lock().map_err(|_| "database")
    }
    pub fn create_case(&self, title: &str) -> Result<i64> {
        let title = application::title(title)?;
        let conn = self.writer()?;
        conn.execute("INSERT INTO cases(title) VALUES(?1)", [title])
            .map_err(db)?;
        Ok(conn.last_insert_rowid())
    }
    pub fn archive(&self, id: i64, archived: bool) -> Result<()> {
        let conn = self.writer()?;
        if conn.query_row(ACTIVE, [], |r| r.get(0)).map_err(db)? {
            return Err("busy");
        }
        if conn
            .execute(
                "UPDATE cases SET archived=?2,updated_at=unixepoch() WHERE id=?1",
                params![id, archived],
            )
            .map_err(db)?
            == 0
        {
            return Err("missing");
        }
        Ok(())
    }
    pub fn cases(&self, archived: bool, before: Option<i64>) -> Result<Vec<Case>> {
        let conn = Self::connect(&self.root)?;
        let mut stmt = conn
            .prepare(
                "SELECT id,title,archived,(SELECT count(*) FROM artifacts WHERE case_id=cases.id)
             FROM cases WHERE archived=?1 AND id<?2 ORDER BY id DESC LIMIT ?3",
            )
            .map_err(db)?;
        stmt.query_map(
            params![archived, before.unwrap_or(i64::MAX), PAGE_ROWS],
            |r| {
                Ok(Case {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    archived: r.get(2)?,
                    files: r.get(3)?,
                })
            },
        )
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
    }
    pub fn jobs(&self, case_id: i64, before: Option<i64>) -> Result<Vec<Job>> {
        let conn = Self::connect(&self.root)?;
        let mut stmt=conn.prepare("SELECT j.id,j.name,j.state,j.size_bytes,j.progress,j.error_code,a.id,a.sha256,j.created_at,a.managed_key
        FROM jobs j LEFT JOIN artifact_imports i ON i.job_id=j.id LEFT JOIN artifacts a ON a.id=i.artifact_id
        WHERE j.case_id=?1 AND j.id<?2 ORDER BY j.id DESC LIMIT ?3").map_err(db)?;
        stmt.query_map(
            params![case_id, before.unwrap_or(i64::MAX), PAGE_ROWS],
            |r| {
                let key: Option<String> = r.get(9)?;
                let mut error = r.get(5)?;
                if let Some(key) = key
                    && !key_path(&self.root, &key).is_ok_and(|path| path.is_file())
                {
                    error = Some("missing".to_string())
                }
                Ok(Job {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    state: r.get(2)?,
                    size: r.get::<_, u64>(3)?.to_string(),
                    progress: r.get::<_, u64>(4)?.to_string(),
                    error,
                    artifact: r.get(6)?,
                    sha256: r.get(7)?,
                    created: r.get(8)?,
                })
            },
        )
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
    }
    pub fn cancel(&self, id: i64) -> Result<()> {
        self.writer()?.execute("UPDATE jobs SET state='cancelling' WHERE id=?1 AND state IN ('copying','verifying')",[id]).map_err(db)?;
        Ok(())
    }
    fn checkpoint(&self, id: i64) -> Result<()> {
        let running: bool = self
            .writer()?
            .query_row(
                "SELECT state IN ('copying','verifying') FROM jobs WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(db)?;
        if running { Ok(()) } else { Err("cancelled") }
    }

    pub fn with_verified<T>(
        &self,
        case_id: i64,
        id: i64,
        check: impl FnMut(u64) -> Result<()>,
        read: impl FnOnce(&mut File, u64) -> Result<T>,
    ) -> Result<T> {
        let (key, size, expected): (String, u64, String) = Self::connect(&self.root)?
            .query_row(
                "SELECT managed_key,size_bytes,sha256 FROM artifacts WHERE case_id=?1 AND id=?2",
                params![case_id, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or("missing")?;
        // Windows FILE_SHARE_READ keeps the verified handle immutable across pages.
        let mut cached = self.verified.lock().map_err(|_| "file_io")?;
        if !cfg!(windows) || cached.as_ref().is_none_or(|(current, _)| current != &key) {
            let mut file = open_stable(&key_path(&self.root, &key)?)?;
            if transfer(&mut file, std::io::sink(), size, check)? != expected {
                return Err("integrity");
            }
            *cached = Some((key, file));
        }
        let (_, file) = cached.as_mut().ok_or("file_io")?;
        read(file, size)
    }

    pub fn preview(&self, case_id: i64, id: i64, offset: u64) -> Result<Preview> {
        self.preview_range(case_id, id, offset, None)
    }
    pub fn preview_range(
        &self,
        case_id: i64,
        id: i64,
        offset: u64,
        end: Option<u64>,
    ) -> Result<Preview> {
        self.with_verified(
            case_id,
            id,
            |_| Ok(()),
            |file, size| {
                let end = end.unwrap_or(size);
                if offset > end || end > size {
                    return Err("offset");
                }
                file.seek(SeekFrom::Start(offset)).map_err(io_code)?;
                let mut data = vec![0; (end - offset).min(PAGE_BYTES as u64) as usize];
                file.read_exact(&mut data).map_err(io_code)?;
                let hex = data
                    .chunks(16)
                    .map(|line| {
                        line.iter()
                            .map(|byte| format!("{byte:02X}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(Preview {
                    offset: offset.to_string(),
                    end: (offset + data.len() as u64).to_string(),
                    text: String::from_utf8_lossy(&data).into_owned(),
                    hex,
                })
            },
        )
    }
}

impl ImportRepository for Store {
    fn begin(&self, case_id: i64, name: &str, size: u64) -> Result<i64> {
        let conn = self.writer()?;
        if conn.query_row(ACTIVE, [], |r| r.get(0)).map_err(db)? {
            return Err("busy");
        }
        let inserted = conn
            .execute(
                "INSERT INTO jobs(case_id,name,size_bytes,state)
             SELECT id,?2,?3,'copying' FROM cases WHERE id=?1 AND archived=0",
                params![case_id, name, size],
            )
            .map_err(db)?;
        if inserted == 0 {
            return Err("inactive");
        }
        Ok(conn.last_insert_rowid())
    }
    fn copy(&self, id: i64, file: File, size: u64) -> Result<()> {
        let (case_id, key): (i64, String) = self
            .writer()?
            .query_row("SELECT case_id,file_key FROM jobs WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db)?;
        let dest = key_path(&self.root, &key)?;
        let part = dest.with_extension("part");
        let mut output = File::create_new(&part).map_err(io_code)?;
        let temp = tempfile::TempPath::try_from_path(&part).map_err(io_code)?;
        let mut tick = Instant::now();
        let copied = transfer(file, &mut output, size, |bytes| {
            self.checkpoint(id)?;
            if tick.elapsed() >= Duration::from_millis(250) {
                self.writer()?
                    .execute(
                        "UPDATE jobs SET progress=?2 WHERE id=?1",
                        params![id, bytes],
                    )
                    .map_err(db)?;
                tick = Instant::now();
            }
            Ok(())
        })
        .and_then(|hash| output.sync_all().map(|_| hash).map_err(io_code));
        drop(output);
        let hash = copied?;
        self.writer()?.execute("UPDATE jobs SET state='verifying',progress=size_bytes WHERE id=?1 AND state='copying'",[id]).map_err(db)?;
        let existing: Option<(i64, String)> = self.writer()?.query_row(
            "SELECT id,managed_key FROM artifacts WHERE case_id=?1 AND size_bytes=?2 AND sha256=?3",
            params![case_id,size,hash], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional().map_err(db)?;
        let check_path = match &existing {
            Some((_, key)) => key_path(&self.root, key)?,
            None => part,
        };
        if transfer(open_stable(&check_path)?, std::io::sink(), size, |_| {
            self.checkpoint(id)
        })? != hash
        {
            return Err("integrity");
        }
        let mut conn = self.writer()?;
        let tx = conn.transaction().map_err(db)?;
        if tx
            .execute(
                "UPDATE jobs SET state=?2 WHERE id=?1 AND state='verifying'",
                params![
                    id,
                    if existing.is_some() {
                        "duplicate"
                    } else {
                        "completed"
                    }
                ],
            )
            .map_err(db)?
            == 0
        {
            return Err("cancelled");
        }
        let artifact = if let Some((artifact, _)) = existing {
            artifact
        } else {
            temp.persist_noclobber(dest).map_err(|e| io_code(e.error))?;
            tx.execute(
                "INSERT INTO artifacts(case_id,size_bytes,sha256,managed_key) VALUES(?1,?2,?3,?4)",
                params![case_id, size, hash, key],
            )
            .map_err(db)?;
            tx.last_insert_rowid()
        };
        tx.execute(
            "INSERT INTO artifact_imports(case_id,job_id,artifact_id) VALUES(?1,?2,?3)",
            params![case_id, id, artifact],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE cases SET updated_at=unixepoch() WHERE id=?1",
            [case_id],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }
    fn fail(&self, id: i64, code: &str) -> Result<()> {
        let state = if code == "cancelled" {
            "cancelled"
        } else {
            "failed"
        };
        self.writer()?.execute(
            "UPDATE jobs SET state=?2,error_code=?3 WHERE id=?1 AND state IN ('copying','verifying','cancelling')",
            params![id,state,code],
        ).map_err(db)?;
        Ok(())
    }
}
