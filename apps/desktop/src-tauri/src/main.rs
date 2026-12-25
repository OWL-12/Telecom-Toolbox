#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use domain::{Case, Job, Preview, Result};
use std::sync::Arc;
use storage_sqlite::Store;
use tauri::{Manager, State};
mod logs;
mod signaling;

type Workspace<'a> = State<'a, Arc<Store>>;

#[tauri::command]
fn create_case(store: Workspace<'_>, title: String) -> Result<i64> {
    store.create_case(&title)
}
#[tauri::command]
fn list_cases(store: Workspace<'_>, archived: bool, before: Option<i64>) -> Result<Vec<Case>> {
    store.cases(archived, before)
}
#[tauri::command]
fn archive_case(store: Workspace<'_>, id: i64, archived: bool) -> Result<()> {
    store.archive(id, archived)
}
#[tauri::command]
fn list_jobs(store: Workspace<'_>, case_id: i64, before: Option<i64>) -> Result<Vec<Job>> {
    store.jobs(case_id, before)
}
#[tauri::command]
fn cancel_job(store: Workspace<'_>, id: i64) -> Result<()> {
    store.cancel(id)
}
#[tauri::command]
async fn enqueue_import(store: Workspace<'_>, case_id: i64) -> Result<Option<i64>> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("选择本地文件")
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path();
    if path.to_string_lossy().starts_with(r"\\") {
        return Err("invalid_file");
    }
    application::enqueue(store.inner().clone(), case_id, path).map(Some)
}
#[tauri::command]
async fn read_evidence(
    store: Workspace<'_>,
    case_id: i64,
    id: i64,
    offset: String,
    end: Option<String>,
) -> Result<Preview> {
    let store = store.inner().clone();
    let offset = offset.parse().map_err(|_| "offset")?;
    let end = end.map(|s| s.parse()).transpose().map_err(|_| "offset")?;
    tauri::async_runtime::spawn_blocking(move || store.preview_range(case_id, id, offset, end))
        .await
        .map_err(|_| "worker")?
}

fn main() {
    tauri::Builder::default()
        .manage(logs::Viewer::default())
        .manage(signaling::Viewer::default())
        .setup(|app| {
            let root = app.path().app_local_data_dir()?.join("workspace");
            let store = Store::open(&root).map_err(std::io::Error::other)?;
            app.manage(Arc::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_case,
            list_cases,
            archive_case,
            list_jobs,
            enqueue_import,
            cancel_job,
            logs::open_logs,
            logs::log_page,
            logs::close_logs,
            signaling::read_signaling,
            signaling::cancel_signaling,
            read_evidence
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Telecom Toolbox")
                .set_description(format!(
                    "无法打开本地工作区。请检查程序是否已启动、数据库版本及磁盘权限。\n{error}"
                ))
                .show();
            std::process::exit(1);
        });
}

#[cfg(test)]
mod tests {
    use tauri::utils::config::{FrontendDist, WebviewUrl};

    #[test]
    fn desktop_loads_local_assets_only() {
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let config = context.config();
        assert!(matches!(
            config.build.frontend_dist,
            Some(FrontendDist::Directory(_))
        ));
        assert!(!config.app.windows.is_empty());
        for window in &config.app.windows {
            assert!(matches!(window.url, WebviewUrl::App(_)));
        }
        if let Some(url) = &config.build.dev_url {
            assert_eq!(url.host_str(), Some("127.0.0.1"));
        }
    }
}
