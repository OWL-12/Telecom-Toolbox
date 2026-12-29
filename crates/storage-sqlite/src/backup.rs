use super::{ACTIVE, Store, db, io_code, key_path, open_stable, transfer};
use domain::Result;
use rusqlite::Connection;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};

const ACTIVE_FILE: &str = "active-workspace.txt";
const MANIFEST: &str = "toolbox-backup-v1.txt";
const DBS: [&str; 2] = ["workspace.sqlite", "experiences.sqlite"];

fn copy_checked(source: &Path, target: &Path, expected: &str) -> Result<()> {
    let file = open_stable(source)?;
    let size = file.metadata().map_err(io_code)?.len();
    let mut out = File::create_new(target).map_err(io_code)?;
    if transfer(file, &mut out, size, |_| Ok(()))? != expected {
        return Err("integrity");
    }
    out.sync_all().map_err(io_code)
}

fn snapshot(conn: &Connection, path: &Path) -> Result<String> {
    conn.execute("VACUUM INTO ?1", [path.to_str().ok_or("invalid_file")?])
        .map_err(db)?;
    let file = open_stable(path)?;
    let size = file.metadata().map_err(io_code)?.len();
    transfer(file, io::sink(), size, |_| Ok(()))
}

fn validate(conn: &Connection) -> Result<()> {
    let ok: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(db)?;
    if ok != "ok"
        || conn
            .prepare("PRAGMA foreign_key_check")
            .map_err(db)?
            .exists([])
            .map_err(db)?
    {
        return Err("integrity");
    }
    Ok(())
}

fn artifacts(conn: &Connection, source: &Path, target: &Path) -> Result<()> {
    let mut query = conn
        .prepare("SELECT managed_key,sha256,size_bytes FROM artifacts")
        .map_err(db)?;
    let mut rows = query.query([]).map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        let key: String = row.get(0).map_err(db)?;
        let digest: String = row.get(1).map_err(db)?;
        let size: u64 = row.get(2).map_err(db)?;
        let path = key_path(source, &key)?;
        if path.metadata().map_err(io_code)?.len() != size {
            return Err("size_changed");
        }
        copy_checked(&path, &key_path(target, &key)?, &digest)?;
    }
    Ok(())
}

impl Store {
    pub fn open_active(base: &Path) -> Result<Self> {
        let root = match fs::read_to_string(base.join(ACTIVE_FILE)) {
            Ok(name) => {
                let suffix = name.strip_prefix("restored-").ok_or("invalid_file")?;
                if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err("invalid_file");
                }
                let root = base.join(name);
                if !root.join(DBS[0]).is_file() {
                    return Err("missing");
                }
                root
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => base.join("workspace"),
            Err(e) => return Err(io_code(e)),
        };
        Self::open(&root)
    }

    pub fn backup(&self, parent: &Path) -> Result<PathBuf> {
        let conn = self.writer()?;
        if conn
            .query_row(ACTIVE, [], |r| r.get::<_, bool>(0))
            .map_err(db)?
        {
            return Err("busy");
        }
        let folder = Builder::new()
            .prefix("Telecom-Backup-")
            .tempdir_in(parent)
            .map_err(io_code)?;
        let path = folder.path();
        let cases = snapshot(&conn, &path.join(DBS[0]))?;
        let notes = snapshot(&self.experience_db()?, &path.join(DBS[1]))?;
        artifacts(&conn, &self.root, path)?;
        fs::write(path.join(MANIFEST), format!("{cases}\n{notes}\n")).map_err(io_code)?;
        Ok(folder.keep())
    }

    pub fn restore(&self, source: &Path) -> Result<()> {
        let conn = self.writer()?;
        if conn
            .query_row(ACTIVE, [], |r| r.get::<_, bool>(0))
            .map_err(db)?
        {
            return Err("busy");
        }
        let manifest = source.join(MANIFEST);
        if manifest.metadata().map_err(|_| "backup_invalid")?.len() > 256 {
            return Err("backup_invalid");
        }
        let hashes = fs::read_to_string(manifest).map_err(io_code)?;
        let mut lines = hashes.lines();
        let base = self.root.parent().ok_or("invalid_file")?;
        let folder = Builder::new()
            .prefix("restored-")
            .tempdir_in(base)
            .map_err(io_code)?;
        for db_name in DBS {
            copy_checked(
                &source.join(db_name),
                &folder.path().join(db_name),
                lines.next().ok_or("backup_invalid")?,
            )?;
        }
        {
            let restored = Self::open(folder.path())?;
            let database = restored.writer()?;
            validate(&database)?;
            validate(&restored.experience_db()?)?;
            artifacts(&database, source, folder.path())?;
        }
        let mut pointer = NamedTempFile::new_in(base).map_err(io_code)?;
        let name = folder
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid_file")?;
        pointer.write_all(name.as_bytes()).map_err(io_code)?;
        pointer.as_file().sync_all().map_err(io_code)?;
        let _restored = folder.keep();
        pointer
            .persist(base.join(ACTIVE_FILE))
            .map_err(|e| io_code(e.error))?;
        Ok(())
    }
}
