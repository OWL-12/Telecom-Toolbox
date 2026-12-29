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

impl Viewer {
    fn start(&self, request: u32) -> Result<Arc<AtomicBool>> {
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Some((_, previous)) = self
            .0
            .lock()
            .map_err(|_| "worker")?
            .replace((request, cancelled.clone()))
        {
            previous.store(true, Ordering::Relaxed);
        }
        Ok(cancelled)
    }
}

#[tauri::command]
pub async fn sip_flow(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    request: u32,
    case_id: i64,
    artifact: i64,
    mode: Mode,
    call_id: String,
) -> Result<correlation::sip_flow::Flow> {
    let cancelled = viewer.start(request)?;
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let check = || {
            if cancelled.load(Ordering::Relaxed) {
                Err("cancelled")
            } else {
                Ok(())
            }
        };
        store.with_verified(
            case_id,
            artifact,
            |_| check(),
            |file, size| crate::flow_scan::scan(file, size, mode, &call_id, check),
        )
    })
    .await
    .map_err(|_| "worker")?
}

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
    let cancelled = viewer.start(request)?;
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
            if mode == Mode::Trace {
                let frame = parser_freeswitch::trace::extract(file, size, offset, || check(0))?;
                let mut result = application::signaling::read_message(
                    &mut std::io::Cursor::new(&frame.bytes),
                    frame.bytes.len() as u64,
                    0,
                    if frame.delimited {
                        Mode::Single
                    } else {
                        Mode::Stream
                    },
                    parser_sip::parse,
                    parser_sdp::parse,
                )?;
                frame.restore(&mut result);
                return Ok(result);
            }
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
