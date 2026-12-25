pub mod capture;
pub mod export;
pub mod history;
pub mod popups;
pub mod recording;
pub mod screen_tools;
pub mod settings;
pub mod windows;

async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| format!("Something went wrong: {}", e))?
}
