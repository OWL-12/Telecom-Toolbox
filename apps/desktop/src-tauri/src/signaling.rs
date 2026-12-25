use crate::Workspace;
use domain::{
    Result,
    signaling::{Mode, Signaling},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::State;

#[derive(Default)]
pub struct Viewer(Mutex<Option<(u32, Arc<AtomicBool>)>>);

#[tauri::command]
pub fn cancel_signaling(viewer: State<'_, Viewer>, request: u32) -> Result<()> {
    let mut active = viewer.0.lock().map_err(|_| "worker")?;
    if let Some((id, cancel)) = active.as_ref()
        && *id == request
    {
        cancel.store(true, Ordering::Relaxed);
        *active = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn read_signaling(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    request: u32,
    case_id: i64,
    artifact: i64,
    offset: String,
    mode: Mode,
) -> Result<Signaling> {
    let offset = offset.parse().map_err(|_| "offset")?;
    let cancelled = Arc::new(AtomicBool::new(false));
    if let Some((_, previous)) = viewer
        .0
        .lock()
        .map_err(|_| "worker")?
        .replace((request, cancelled.clone()))
    {
        previous.store(true, Ordering::Relaxed);
    }
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let check = |_| {
            if cancelled.load(Ordering::Relaxed) {
                Err("cancelled")
            } else {
                Ok(())
            }
        };
        check(0)?;
        let result = store.with_verified(case_id, artifact, check, |file, size| {
            check(0)?;
            application::signaling::read_message(
                file,
                size,
                offset,
                mode,
                parser_sip::parse,
                parser_sdp::parse,
            )
        })?;
        check(0)?;
        if serde_json::to_vec(&result).map_err(|_| "worker")?.len() > 1024 * 1024 {
            return Err("response_limit");
        }
        Ok(result)
    })
    .await
    .map_err(|_| "worker")?
}
