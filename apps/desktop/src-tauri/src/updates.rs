use tauri::{async_runtime::Mutex, AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub(crate) struct Installation(Mutex<()>);

async fn available_update(app: &AppHandle) -> Result<Option<Update>, String> {
    app.updater()
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn check_app_update(app: AppHandle) -> Result<Option<String>, String> {
    Ok(available_update(&app).await?.map(|update| update.version))
}

#[tauri::command]
pub(crate) async fn install_app_update(
    app: AppHandle,
    installation: State<'_, Installation>,
    version: String,
) -> Result<(), String> {
    let _installing = installation
        .0
        .try_lock()
        .map_err(|_| "应用正在安装更新。".to_owned())?;
    let update = available_update(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("可用版本已变化，请重新检查更新。")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| error.to_string())?;
    app.request_restart();
    Ok(())
}
