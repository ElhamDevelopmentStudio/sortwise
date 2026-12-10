pub mod ai;
pub mod commands;
pub mod db;
pub mod dedupe;
pub mod error;
pub mod extractor;
pub mod jobs;
pub mod ops;
pub mod scanner;
pub mod search;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;

use crate::ai::{OsKeychainStore, SecretStore};
use crate::db::Database;
use crate::jobs::JobRunner;
use crate::ops::OrganizationRunManager;
use crate::scanner::FolderWatcher;

pub struct AppState {
    pub db: Database,
    pub jobs: JobRunner,
    pub watcher: FolderWatcher,
    pub secrets: Arc<dyn SecretStore>,
    pub org_runs: OrganizationRunManager,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let db_path = app_data_dir.join("sortwise.db");

            let db = Database::open(&db_path)
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
            let secrets: Arc<dyn SecretStore> = Arc::new(OsKeychainStore);
            let jobs = JobRunner::with_secrets(db.clone(), secrets.clone())
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
            let watcher = FolderWatcher::new(db.clone())
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;

            // Start watching all enabled folders on boot
            if let Ok(folders) = db.list_folders() {
                for folder in folders.into_iter().filter(|f| f.enabled) {
                    let _ = watcher.watch_folder(&PathBuf::from(&folder.path));
                }
            }

            jobs.spawn_background_loop();

            // Register user-configured global shortcut ONLY if explicitly enabled (OFF by default)
            if let Ok(Some(saved_shortcut)) = db.get_app_setting("global_shortcut") {
                if !saved_shortcut.trim().is_empty() {
                    let _ = commands::settings::apply_global_shortcut_binding(
                        app.handle(),
                        Some(saved_shortcut.trim()),
                    );
                }
            }

            // Minimal system tray (Open Sortwise / Quick Search / Quit)
            if let (Ok(open_i), Ok(qs_i), Ok(quit_i)) = (
                MenuItem::with_id(app, "open", "Open Sortwise", true, None::<&str>),
                MenuItem::with_id(app, "quicksearch", "Quick Search", true, None::<&str>),
                MenuItem::with_id(app, "quit", "Quit", true, None::<&str>),
            ) {
                if let Ok(menu) = Menu::with_items(app, &[&open_i, &qs_i, &quit_i]) {
                    let mut tray = TrayIconBuilder::new()
                        .menu(&menu)
                        .tooltip("Sortwise")
                        .on_menu_event(|app_handle, event| match event.id.as_ref() {
                            "open" => {
                                if let Some(w) = app_handle.get_webview_window("main") {
                                    let _ = w.unminimize();
                                    let _ = w.show();
                                    let _ = w.set_focus();
                                }
                            }
                            "quicksearch" => {
                                commands::settings::toggle_quicksearch_window(app_handle);
                            }
                            "quit" => {
                                app_handle.exit(0);
                            }
                            _ => {}
                        });
                    if let Some(icon) = app.default_window_icon() {
                        tray = tray.icon(icon.clone());
                    }
                    let _ = tray.build(app);
                }
            }

            app.manage(AppState {
                db,
                jobs,
                watcher,
                secrets,
                org_runs: OrganizationRunManager::new(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::folders::list_folders,
            commands::folders::add_folder,
            commands::folders::remove_folder,
            commands::folders::update_folder_exclusions,
            commands::folders::trigger_rescan,
            commands::folders::pause_indexing,
            commands::folders::resume_indexing,
            commands::folders::cancel_indexing,
            commands::folders::get_indexing_status,
            commands::search::search_files,
            commands::search::list_files,
            commands::search::get_file_details,
            commands::search::exclude_file,
            commands::search::get_dashboard_summary,
            commands::search::open_file_in_os,
            commands::search::reveal_file_in_os,
            commands::search::list_saved_views,
            commands::search::create_saved_view,
            commands::search::delete_saved_view,
            commands::search::batch_add_tag,
            commands::search::batch_exclude_files,
            commands::search::focus_main_file,
            commands::settings::list_providers_overview,
            commands::settings::set_ai_enabled,
            commands::settings::upsert_provider,
            commands::settings::set_active_provider,
            commands::settings::delete_provider,
            commands::settings::delete_provider_key,
            commands::settings::get_provider_config,
            commands::settings::save_provider_config,
            commands::settings::delete_provider_api_key,
            commands::settings::test_ai_connection,
            commands::settings::trigger_ai_enrichment,
            commands::settings::analyze_single_file,
            commands::settings::list_categories,
            commands::settings::add_category,
            commands::settings::delete_category,
            commands::settings::add_file_tag,
            commands::settings::remove_file_tag,
            commands::settings::discover_local_models,
            commands::settings::get_ocr_settings,
            commands::settings::set_ocr_enabled,
            commands::settings::get_global_shortcut,
            commands::settings::set_global_shortcut,
            commands::duplicates::run_duplicate_scan,
            commands::duplicates::list_duplicate_groups,
            commands::duplicates::dismiss_duplicate_group,
            commands::duplicates::compare_files,
            commands::duplicates::trash_duplicate_file,
            commands::duplicates::archive_duplicate_file,
            commands::organization::generate_suggestions,
            commands::organization::plan_folder_by_instruction,
            commands::organization::start_organization_plan,
            commands::organization::start_organization_refinement,
            commands::organization::start_rename_plan,
            commands::organization::list_playbooks,
            commands::organization::save_playbook,
            commands::organization::delete_playbook,
            commands::organization::run_playbook,
            commands::organization::list_folder_aliases,
            commands::organization::save_folder_alias,
            commands::organization::delete_folder_alias,
            commands::organization::cancel_organization_plan,
            commands::organization::get_organization_plan_status,
            commands::organization::list_suggestions,
            commands::organization::update_suggestion,
            commands::organization::preview_operations,
            commands::organization::apply_operations,
            commands::organization::list_operation_history,
            commands::organization::undo_operation_batch,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sortwise");
}
