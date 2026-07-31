use std::path::PathBuf;

use rusqlite::Connection;
use tauri::State;

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) db_path: PathBuf,
    pub(crate) knowledge_index_path: PathBuf,
    pub(crate) knowledge_source_root: PathBuf,
    pub(crate) knowledge_cache_root: PathBuf,
}

pub(crate) fn open_db(state: &State<AppState>) -> Result<Connection, String> {
    Connection::open(&state.db_path).map_err(|error| error.to_string())
}
