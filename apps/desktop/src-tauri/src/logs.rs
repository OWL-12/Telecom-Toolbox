use crate::Workspace;
use domain::{
    Result,
    logs::{LogPage, LogQuery, Position},
};
use std::{
    io::{Seek, SeekFrom},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::State;

struct Session {
    id: u32,
    case_id: i64,
    artifact: i64,
    query: LogQuery,
    pages: Vec<Position>,
    cancelled: Arc<AtomicBool>,
    reading: bool,
}

#[derive(Default)]
pub struct Viewer(Mutex<Option<Session>>);

#[tauri::command]
pub fn open_logs(
    viewer: State<'_, Viewer>,
    id: u32,
    case_id: i64,
    artifact: i64,
    query: LogQuery,
) -> Result<()> {
    let mut current = viewer.0.lock().map_err(|_| "worker")?;
    if let Some(old) = current.take() {
        old.cancelled.store(true, Ordering::Relaxed)
    }
    *current = Some(Session {
        id,
        case_id,
        artifact,
        query,
        pages: vec![Position::default()],
        cancelled: Arc::default(),
        reading: false,
    });
    Ok(())
}

#[tauri::command]
pub fn close_logs(viewer: State<'_, Viewer>, id: u32) -> Result<()> {
    let mut current = viewer.0.lock().map_err(|_| "worker")?;
    if let Some(session) = current.as_ref()
        && session.id == id
    {
        session.cancelled.store(true, Ordering::Relaxed);
        *current = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn log_page(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    id: u32,
    index: usize,
) -> Result<LogPage> {
    let (case_id, artifact, query, position, cancelled) = {
        let mut current = viewer.0.lock().map_err(|_| "worker")?;
        let session = current.as_mut().filter(|s| s.id == id).ok_or("cancelled")?;
        if session.reading {
            return Err("reading");
        }
        let position = *session.pages.get(index).ok_or("offset")?;
        session.reading = true;
        (
            session.case_id,
            session.artifact,
            session.query.clone(),
            position,
            session.cancelled.clone(),
        )
    };
    let store = store.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let check = || {
            if cancelled.load(Ordering::Relaxed) {
                Err("cancelled")
            } else {
                Ok(())
            }
        };
        check()?;
        store.with_verified(
            case_id,
            artifact,
            |_| check(),
            |file, size| {
                file.seek(SeekFrom::Start(position.offset))
                    .map_err(application::io_code)?;
                parser_freeswitch::page(file, size, position, &query, check)
            },
        )
    })
    .await
    .unwrap_or(Err("worker"));
    let mut current = viewer.0.lock().map_err(|_| "worker")?;
    let session = current
        .as_mut()
        .filter(|s| s.id == id && !s.cancelled.load(Ordering::Relaxed))
        .ok_or("cancelled")?;
    session.reading = false;
    let page = result?;
    if page.more && session.pages.len() == index + 1 {
        session.pages.push(page.position);
    }
    Ok(page)
}
