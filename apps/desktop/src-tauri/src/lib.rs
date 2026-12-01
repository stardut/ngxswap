mod advanced;
pub mod distribution;
pub mod lifecycle;
mod logs;
pub mod model;
pub mod nginx;
mod render;
mod runtime;
mod updates;
pub mod workspace;

use std::{fs, path::PathBuf};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{Emitter, Manager};

#[tauri::command]
fn watch_config(app: tauri::AppHandle) -> Result<(), String> {
    if app.try_state::<RecommendedWatcher>().is_some() {
        return Ok(());
    }

    let model = workspace::Workspace::local()
        .map_err(|error| error.to_string())?
        .model_path();
    // The CLI replaces config.json atomically, so watch its parent, not the old inode.
    let directory = model
        .parent()
        .expect("configuration has a workspace directory");
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let directory = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let model = directory.join(model.file_name().expect("configuration has a file name"));

    let handle = app.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let error = match event {
            Ok(event)
                if event.need_rescan()
                    || (!matches!(event.kind, EventKind::Access(_))
                        && event.paths.contains(&model)) =>
            {
                None
            }
            Ok(_) => return,
            Err(error) => Some(error.to_string()),
        };
        if let Err(error) = handle.emit_to("main", "workspace-config-change", error) {
            eprintln!("Could not send workspace configuration notification: {error}");
        }
    })
    .map_err(|error| error.to_string())?;
    watcher
        .watch(&directory, RecursiveMode::NonRecursive)
        .map_err(|error| error.to_string())?;
    app.manage(watcher);
    Ok(())
}

#[tauri::command]
fn detect_installation() -> Result<nginx::Installation, String> {
    nginx::detect_installation().map_err(|error| error.to_string())
}

#[tauri::command]
async fn read_config() -> Result<model::Configuration, String> {
    tauri::async_runtime::spawn_blocking(|| {
        workspace::Workspace::local()
            .and_then(|workspace| workspace.load())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn edit_config(revision: u64, edit: lifecycle::Edit) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        workspace::Workspace::local()
            .and_then(|workspace| workspace.apply_edit(Some(revision), edit))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn service_status() -> Result<runtime::ServiceStatus, String> {
    workspace::Workspace::local()
        .and_then(|workspace| workspace.service_status(None))
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn change_service(action: ServiceAction) -> Result<runtime::ServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        workspace::Workspace::local()
            .and_then(|workspace| match action {
                ServiceAction::Start => workspace.start(None),
                ServiceAction::Stop => workspace.stop(None),
            })
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServiceAction {
    Start,
    Stop,
}

#[tauri::command]
fn read_nginx_logs(lines: usize, level: logs::LogLevel) -> Result<logs::LogTail, String> {
    workspace::Workspace::local()
        .and_then(|workspace| workspace.filtered_logs(lines, level))
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn configure_tools(action: ToolAction) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let workspace = workspace::Workspace::local()?;
        let path = match action {
            ToolAction::SelectNginx { path } => {
                workspace.select_nginx(&path)?;
                path
            }
            ToolAction::InstallNginx => {
                let path = nginx::install_homebrew_nginx()?;
                workspace.select_nginx(&path)?;
                path
            }
            ToolAction::InstallCli => distribution::install_cli(None)?,
        };
        Ok::<_, std::io::Error>(path.display().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ToolAction {
    SelectNginx { path: PathBuf },
    InstallNginx,
    InstallCli,
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Installation::default())
        .invoke_handler(tauri::generate_handler![
            detect_installation,
            updates::check_app_update,
            updates::install_app_update,
            watch_config,
            read_config,
            edit_config,
            service_status,
            change_service,
            read_nginx_logs,
            configure_tools
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Err(error) = window.hide() {
                        eprintln!("Could not hide the main window: {error}");
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("NgxSwap failed to start")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(error) = window.show().and_then(|()| window.set_focus()) {
                        eprintln!("Could not reopen the main window: {error}");
                    }
                }
            }
        });
}
