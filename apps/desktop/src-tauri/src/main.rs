#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use domain::{Case, Experience, Job, Preview, Result};
use std::sync::Arc;
use storage_sqlite::Store;
use tauri::{Manager, State};
mod call_index;
mod call_store;
mod calls;
mod flow_scan;
mod logs;
mod report;
mod signaling;

type Workspace<'a> = State<'a, Arc<Store>>;

#[tauri::command]
async fn manage_data(
    app: tauri::AppHandle,
    store: Workspace<'_>,
    restore: bool,
) -> Result<Option<String>> {
    let Some(folder) = rfd::AsyncFileDialog::new()
        .set_title(if restore {
            "选择 Telecom-Backup- 备份目录"
        } else {
            "选择本地备份存放位置"
        })
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let path = folder.path().to_owned();
    if path.to_string_lossy().starts_with(r"\\") {
        return Err("invalid_file");
    }
    if restore && rfd::AsyncMessageDialog::new().set_title("确认恢复工作区")
        .set_description("请仅使用可信备份。恢复成功后程序将关闭，重新打开时使用备份副本。当前工作区保留在本机，不合并数据。")
        .set_buttons(rfd::MessageButtons::OkCancel).show().await!=rfd::MessageDialogResult::Ok{return Ok(None);}
    let repo = store.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if restore {
            repo.restore(&path).map(|_| None)
        } else {
            repo.backup(&path).map(|p| Some(p.display().to_string()))
        }
    })
    .await
    .map_err(|_| "file_io")??;
    if restore {
        app.exit(0);
    }
    Ok(result)
}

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
    let file_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let warm = file_name.ends_with(".log")
        || file_name.contains(".log.")
        || file_name.contains(".log-")
        || file_name.contains(".log_");
    let repo = store.inner().clone();
    application::enqueue_then(repo.clone(), case_id, path, move |job| {
        if warm && let Ok(artifact) = repo.imported_artifact(case_id, job) {
            // A derived index failure never changes the outcome of an import.
            let _ = call_store::open(&repo, case_id, artifact, false, || Ok(()));
        }
    })
    .map(Some)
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

#[tauri::command]
async fn save_experience(store: Workspace<'_>, item: Experience) -> Result<i64> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.save_experience(&item))
        .await
        .map_err(|_| "worker")?
}

#[tauri::command]
async fn list_experiences(
    store: Workspace<'_>,
    topic: String,
    keyword: String,
    page: usize,
) -> Result<Vec<Experience>> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.experiences(&topic, &keyword, page))
        .await
        .map_err(|_| "worker")?
}

#[tauri::command]
fn list_guides(
    topic: String,
    keyword: String,
) -> Result<(&'static str, Vec<&'static correlation::diagnostics::Guide>)> {
    correlation::diagnostics::guides(&topic, &keyword)
}

fn main() {
    tauri::Builder::default()
        .manage(logs::Viewer::default())
        .manage(calls::Viewer::default())
        .manage(signaling::Viewer::default())
        .setup(|app| {
            let store = Store::open_active(&app.path().app_local_data_dir()?)
                .map_err(std::io::Error::other)?;
            app.manage(Arc::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            manage_data,
            list_guides,
            list_experiences,
            save_experience,
            create_case,
            list_cases,
            archive_case,
            list_jobs,
            enqueue_import,
            cancel_job,
            logs::open_logs,
            logs::log_page,
            logs::close_logs,
            calls::call_list,
            calls::call_events,
            calls::preview_report,
            calls::export_report,
            calls::close_calls,
            signaling::read_signaling,
            signaling::sip_flow,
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
