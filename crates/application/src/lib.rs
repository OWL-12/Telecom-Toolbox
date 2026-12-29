use domain::Result;
pub mod signaling;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

pub const BUFFER: usize = 256 * 1024;

pub fn title(input: &str) -> Result<&str> {
    let title = input.trim();
    if title.is_empty() || title.chars().count() > 80 || title.chars().any(char::is_control) {
        return Err("invalid_title");
    }
    Ok(title)
}

pub fn io_code(error: std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::StorageFull => "disk_full",
        std::io::ErrorKind::NotFound => "missing",
        std::io::ErrorKind::PermissionDenied => "permission",
        _ => "file_io",
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(result, "{byte:02x}").expect("writing to a string");
    }
    result
}
pub fn checksum(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub fn transfer(
    mut source: impl Read,
    mut dest: impl Write,
    size: u64,
    mut checkpoint: impl FnMut(u64) -> Result<()>,
) -> Result<String> {
    let mut digest = Sha256::new();
    let mut buf = vec![0; BUFFER];
    let mut copied = 0;
    loop {
        checkpoint(copied)?;
        let n = source.read(&mut buf).map_err(io_code)?;
        if n == 0 {
            break;
        }
        copied += n as u64;
        if copied > size {
            return Err("size_changed");
        }
        dest.write_all(&buf[..n]).map_err(io_code)?;
        digest.update(&buf[..n]);
    }
    if copied != size {
        return Err("size_changed");
    }
    dest.flush().map_err(io_code)?;
    Ok(hex(&digest.finalize()))
}

pub trait ImportRepository {
    fn begin(&self, case_id: i64, name: &str, size: u64) -> Result<i64>;
    fn copy(&self, id: i64, file: std::fs::File, size: u64) -> Result<()>;
    fn fail(&self, id: i64, code: &str) -> Result<()>;
}

pub fn open_stable(path: &std::path::Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let file = options.open(path).map_err(io_code)?;
    if !file.metadata().map_err(io_code)?.is_file() {
        return Err("invalid_file");
    }
    Ok(file)
}

pub fn enqueue(
    repo: std::sync::Arc<impl ImportRepository + Send + Sync + 'static>,
    case_id: i64,
    path: &std::path::Path,
) -> Result<i64> {
    enqueue_then(repo, case_id, path, |_| {})
}

pub fn enqueue_then(
    repo: std::sync::Arc<impl ImportRepository + Send + Sync + 'static>,
    case_id: i64,
    path: &std::path::Path,
    imported: impl FnOnce(i64) + Send + 'static,
) -> Result<i64> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid_file")?;
    let file = open_stable(path)?;
    let size = file.metadata().map_err(io_code)?.len();
    let id = repo.begin(case_id, name, size)?;
    let worker = repo.clone();
    let result = std::thread::Builder::new().spawn(move || {
        if let Err(code) = worker.copy(id, file, size) {
            let _ = worker.fail(id, code);
        } else {
            imported(id);
        }
    });
    if result.is_err() {
        repo.fail(id, "worker")?;
        return Err("worker");
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct FullDisk;
    impl Write for FullDisk {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn disk_full_and_short_source() {
        assert_eq!(
            transfer(&b"log"[..], FullDisk, 3, |_| Ok(())),
            Err("disk_full")
        );
        assert_eq!(
            transfer(&b"log"[..], std::io::sink(), 4, |_| Ok(())),
            Err("size_changed")
        );
    }
    #[test]
    fn bounded_copy_and_cancel() {
        let size = 64 * 1024 * 1024;
        let mut calls = 0;
        let source = std::io::repeat(17).take(size);
        transfer(source, std::io::sink(), size, |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 257);
        let source = std::io::repeat(17).take(size);
        assert_eq!(
            transfer(source, std::io::sink(), size, |bytes| {
                if bytes >= BUFFER as u64 {
                    Err("cancelled")
                } else {
                    Ok(())
                }
            }),
            Err("cancelled")
        );
    }
}
