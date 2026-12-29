use crate::Workspace;
use crate::call_store::{self, Events, Reader};
use correlation::List;
use domain::Result;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::State;

struct Session {
    id: u32,
    case_id: i64,
    artifact: i64,
    cancelled: AtomicBool,
    index: Mutex<Option<Reader>>,
    published: Mutex<Option<List>>,
    preview: Mutex<Option<(usize, String)>>,
}
impl Session {
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err("cancelled")
        } else {
            Ok(())
        }
    }
}
#[derive(Default)]
pub struct Viewer(Mutex<Option<Arc<Session>>>);
#[tauri::command]
pub fn close_calls(viewer: State<'_, Viewer>, id: u32) -> Result<()> {
    let mut slot = viewer.0.lock().map_err(|_| "worker")?;
    if slot.as_ref().is_some_and(|s| s.id == id)
        && let Some(old) = slot.take()
    {
        old.cancelled.store(true, Ordering::Relaxed)
    }
    Ok(())
}

#[tauri::command]
pub async fn call_list(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    id: u32,
    case_id: i64,
    artifact: i64,
    query: correlation::Filter,
    page: usize,
) -> Result<(List, &'static str, correlation::health::Health)> {
    let session = {
        let mut slot = viewer.0.lock().map_err(|_| "worker")?;
        if slot
            .as_ref()
            .is_some_and(|s| s.id != id || s.case_id != case_id || s.artifact != artifact)
            && let Some(old) = slot.take()
        {
            old.cancelled.store(true, Ordering::Relaxed)
        }
        slot.get_or_insert_with(|| {
            Arc::new(Session {
                id,
                case_id,
                artifact,
                cancelled: AtomicBool::new(false),
                index: Mutex::default(),
                published: Mutex::default(),
                preview: Mutex::default(),
            })
        })
        .clone()
    };
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = session.index.lock().map_err(|_| "worker")?;
        session.check()?;
        if cache.is_none() || query.rebuild {
            *cache = Some(call_store::open(
                &store,
                case_id,
                artifact,
                query.rebuild,
                || session.check(),
            )?);
        }
        let index = cache.as_ref().ok_or("worker")?;
        let mut list = index.filtered(&query, page)?;
        for call in &mut list.items {
            call.findings = correlation::diagnostics::evaluate(call);
        }
        session.check()?;
        *session.published.lock().map_err(|_| "worker")? = Some(list.clone());
        *session.preview.lock().map_err(|_| "worker")? = None;
        Ok((list, index.status, index.health()?))
    })
    .await
    .map_err(|_| "worker")?
}
#[tauri::command]
pub async fn call_events(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    id: u32,
    call: usize,
    keys: bool,
    page: usize,
) -> Result<Events> {
    let session = viewer
        .0
        .lock()
        .map_err(|_| "worker")?
        .as_ref()
        .filter(|s| s.id == id)
        .cloned()
        .ok_or("cancelled")?;
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = session.index.lock().map_err(|_| "worker")?;
        let index = cache.as_mut().ok_or("cancelled")?;
        session.check()?;
        store.with_verified(
            session.case_id,
            session.artifact,
            |_| session.check(),
            |file, _| index.events(file, call, keys, page, || session.check()),
        )
    })
    .await
    .map_err(|_| "worker")?
}
impl Viewer {
    fn active(&self, id: u32) -> Result<Arc<Session>> {
        self.0
            .lock()
            .map_err(|_| "worker")?
            .as_ref()
            .filter(|s| s.id == id)
            .cloned()
            .ok_or("cancelled")
    }
}

#[tauri::command]
pub async fn preview_report(
    viewer: State<'_, Viewer>,
    store: Workspace<'_>,
    id: u32,
    call: usize,
    personal: bool,
) -> Result<String> {
    let session = viewer.active(id)?;
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let index = session.index.lock().map_err(|_| "worker")?;
        let reader = index.as_ref().ok_or("cancelled")?;
        let published = session.published.lock().map_err(|_| "worker")?;
        let list = published.as_ref().ok_or("report_stale")?;
        session.check()?;
        let digest = store.artifact_digest(session.case_id, session.artifact)?;
        let text = store.with_verified(
            session.case_id,
            session.artifact,
            |_| session.check(),
            |_, size| {
                crate::report::render(
                    list,
                    call,
                    &digest,
                    size,
                    |keys, page| reader.report_page(call, keys, page),
                    |topic| Ok(store.experiences(topic, "", 0)?.into_iter().next()),
                    personal,
                )
            },
        )?;
        session.check()?;
        *session.preview.lock().map_err(|_| "worker")? = Some((call, text.clone()));
        Ok(text)
    })
    .await
    .map_err(|_| "worker")?
}

#[tauri::command]
pub async fn export_report(
    viewer: State<'_, Viewer>,
    id: u32,
    call: usize,
    preview: String,
) -> Result<bool> {
    let session = viewer.active(id)?;
    let snapshot = (call, preview);
    if session.preview.lock().map_err(|_| "worker")?.as_ref() != Some(&snapshot) {
        return Err("report_stale");
    }
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("另存为新文件（不覆盖已有报告）")
        .add_filter("UTF-8 文本", &["txt"])
        .set_file_name("Telecom-Report.txt")
        .save_file()
        .await
    else {
        return Ok(false);
    };
    tauri::async_runtime::spawn_blocking(move || {
        session.check()?;
        if session.preview.lock().map_err(|_| "worker")?.as_ref() != Some(&snapshot) {
            return Err("report_stale");
        }
        crate::report::save(file.path(), &snapshot.1)?;
        Ok(true)
    })
    .await
    .map_err(|_| "worker")?
}
