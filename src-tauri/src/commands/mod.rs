pub mod decisions;
pub mod ingest;
pub mod library;
pub mod sessions;
pub mod tools;

pub(crate) async fn run_blocking<T, F>(task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| "背景工作意外中止".to_string())?
}
