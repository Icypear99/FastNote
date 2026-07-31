use tauri::{LogicalSize, Manager, Size};

use crate::database::{app_db_path, init_db};
use crate::features::{
    chat, essays, knowledge, profile, projects, providers, settings, tasks, workspace,
};
use crate::state::AppState;

pub(crate) fn run() {
    register_sqlite_vec();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            configure_main_window(app)?;
            let db_path = app_db_path(app.handle())?;
            init_db(&db_path)?;
            providers::migrate_legacy_settings(&db_path)?;
            let app_data_dir = db_path
                .parent()
                .ok_or_else(|| "无法确定应用数据目录".to_string())?;
            let knowledge_source_root = app_data_dir.join("knowledge").join("sources");
            let knowledge_cache_root = app_data_dir.join("knowledge").join("cache");
            std::fs::create_dir_all(&knowledge_source_root).map_err(|error| error.to_string())?;
            std::fs::create_dir_all(&knowledge_cache_root).map_err(|error| error.to_string())?;
            let knowledge_index_path = app_data_dir.join("knowledge-index.sqlite");
            knowledge::init_index_db(&knowledge_index_path)?;
            let state = AppState {
                db_path,
                knowledge_index_path,
                knowledge_source_root,
                knowledge_cache_root,
            };
            app.manage(state.clone());
            knowledge::start_index_workers(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workspace::workspace_snapshot,
            workspace::workspace_path,
            profile::profile_update,
            projects::project_create,
            projects::project_update,
            projects::project_archive,
            projects::project_restore,
            tasks::task_create,
            tasks::task_update,
            tasks::task_move,
            tasks::tasks_reorder,
            tasks::task_archive,
            tasks::task_restore,
            essays::essay_category_create,
            essays::essay_category_update,
            essays::essay_category_archive,
            essays::essay_attachment_import,
            essays::essay_create,
            essays::essay_update,
            essays::essay_archive,
            essays::essay_restore,
            essays::essay_delete_permanently,
            essays::essay_trash_empty,
            settings::settings_update,
            chat::chat_send,
            providers::provider_list,
            providers::provider_create,
            providers::provider_update,
            providers::provider_archive,
            providers::provider_secret_set,
            providers::provider_test,
            providers::provider_sync_models,
            providers::model_upsert,
            providers::model_set_default,
            providers::model_defaults,
            knowledge::knowledge_base_list,
            knowledge::knowledge_base_create,
            knowledge::knowledge_base_update,
            knowledge::knowledge_base_archive,
            knowledge::knowledge_source_list,
            knowledge::knowledge_document_list,
            knowledge::knowledge_jobs,
            knowledge::knowledge_add_files,
            knowledge::knowledge_add_directory,
            knowledge::knowledge_rescan,
            knowledge::knowledge_archive_source,
            knowledge::knowledge_job_retry,
            knowledge::knowledge_job_cancel,
            knowledge::knowledge_search,
            knowledge::knowledge_chat_send
        ])
        .run(tauri::generate_context!())
        .expect("failed to run app");
}

pub(crate) fn register_sqlite_vec() {
    unsafe {
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
    }
}

fn configure_main_window(app: &tauri::App) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let monitor = window
        .primary_monitor()
        .map_err(|error| error.to_string())?
        .or(window
            .current_monitor()
            .map_err(|error| error.to_string())?);

    if let Some(monitor) = monitor {
        let scale_factor = window.scale_factor().map_err(|error| error.to_string())?;
        let monitor_size = monitor.size();
        let screen_width = f64::from(monitor_size.width) / scale_factor;
        let target_width = (screen_width * 0.75).round().max(960.0);

        window
            .set_size(Size::Logical(LogicalSize {
                width: target_width,
                height: 820.0,
            }))
            .map_err(|error| error.to_string())?;
    }

    window.center().map_err(|error| error.to_string())
}
