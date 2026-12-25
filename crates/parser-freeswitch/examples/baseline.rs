use domain::logs::{LogQuery, Position};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    time::Instant,
};

fn main() {
    const SIZE: u64 = 2 * 1024 * 1024 * 1024;
    let mut file = tempfile::tempfile().unwrap();
    let mut record = [b'x'; 1024];
    let prefix=b"aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa 2026-01-01 10:00:00.123456 99.00% [INFO] switch_channel.c:123 synthetic ";
    record[..prefix.len()].copy_from_slice(prefix);
    record[1023] = b'\n';
    let block = record.repeat(256);
    let mut hash = Sha256::new();
    for _ in 0..SIZE / block.len() as u64 {
        file.write_all(&block).unwrap();
        hash.update(&block);
    }
    let started = Instant::now();
    file.rewind().unwrap();
    let mut buffer = vec![0; 256 * 1024];
    let mut verified = Sha256::new();
    loop {
        let n = file.read(&mut buffer).unwrap();
        if n == 0 {
            break;
        }
        verified.update(&buffer[..n]);
    }
    assert_eq!(hash.finalize(), verified.finalize());
    let scan = Instant::now();
    let mut position = Position::default();
    let mut count = 0;
    let query = LogQuery {
        merge: true,
        ..Default::default()
    };
    loop {
        file.seek(SeekFrom::Start(position.offset)).unwrap();
        let page = parser_freeswitch::page(&file, SIZE, position, &query, || Ok(())).unwrap();
        if count == 0 {
            let json = serde_json::to_vec(&page).unwrap();
            println!(
                "first_with_hash={:?} first_scan={:?} first_bytes={}",
                started.elapsed(),
                scan.elapsed(),
                json.len()
            );
        }
        count += page.events.len();
        position = page.position;
        if !page.more {
            break;
        }
    }
    assert_eq!(count, 2097152);
    assert_eq!(position.issues, 0);
    println!(
        "rows={count} elapsed={:?} MiB/s={:.2}",
        scan.elapsed(),
        2048.0 / scan.elapsed().as_secs_f64()
    );
}
