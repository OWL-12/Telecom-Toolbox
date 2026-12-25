#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("failed to start Telecom Toolbox");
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
