use correlation::{Builder, Index};
use domain::{
    Result,
    logs::{LogEvent, LogQuery, Position},
};
use std::io::{Read, Seek, SeekFrom};

pub type Events = Vec<(String, LogEvent, Option<[usize; 2]>)>;

pub fn scan(
    file: &mut (impl Read + Seek),
    size: u64,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Index> {
    let mut position = Position::default();
    let mut builder = Builder::default();
    while position.offset < size {
        file.seek(SeekFrom::Start(position.offset))
            .map_err(|_| "file_io")?;
        let part = parser_freeswitch::index_page(&mut *file, size, position, &mut check)?;
        position = part.position;
        for e in part.events {
            builder.push(e)?
        }
    }
    Ok(builder.finish(position.issues))
}

pub fn events(
    file: &mut (impl Read + Seek),
    index: &Index,
    call: usize,
    keys: bool,
    page: usize,
    check: impl FnMut() -> Result<()>,
) -> Result<Events> {
    read_rows(file, index.rows(call, keys, page)?, check)
}

pub fn read_rows<'a>(
    file: &mut (impl Read + Seek),
    rows: impl Iterator<Item = &'a correlation::Row>,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Events> {
    let mut result = vec![];
    for row in rows {
        if row.line == 0 || row.start >= row.end || row.kind.len() > 64 {
            return Err("cache_invalid");
        }
        file.seek(SeekFrom::Start(row.start))
            .map_err(|_| "file_io")?;
        let pos = Position {
            offset: row.start,
            lines: row.line - 1,
            ..Default::default()
        };
        let part = parser_freeswitch::page(
            (&mut *file).take(row.end - row.start),
            row.end,
            pos,
            &LogQuery {
                merge: true,
                ..Default::default()
            },
            &mut check,
        )?;
        let event = part.events.into_iter().next().ok_or("offset")?;
        if event.end != row.end.to_string() {
            return Err("cache_invalid");
        }
        result.push((row.kind.to_string(), event, row.pages));
    }
    Ok(result)
}
