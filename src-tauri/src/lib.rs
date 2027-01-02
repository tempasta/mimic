#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app_state;
pub mod commands;
pub mod error;
pub mod input;
pub mod logging;
pub mod models;
pub mod paths;
pub mod runner;
pub mod storage;
pub mod vision;

use tauri::Manager;

pub fn run() {
    vision::dpi::set_dpi_awareness();
    let Some(listener) = app_state::acquire_single_instance() else {
        app_state::show_already_running();
        return;
    };
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = app_state::AppState::new(Some(handle.clone()))?;
            state.set_single_instance(listener);
            let hotkeys = state.hotkeys.clone();
            app.manage(state);
            {
                let loaded = app.state::<app_state::AppState>();
                let profile = loaded.active_profile();
                logging::log(
                    &loaded,
                    format!(
                        "Loaded profile '{}' with {} macro(s).",
                        profile.name,
                        profile.macros.len()
                    ),
                    None,
                );
            }
            hotkeys.start(handle.clone());
            storage::recovery::start_autosave(handle.clone());
            runner::updater::start_startup_update(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::get_settings,
            commands::update_settings,
            commands::get_themes,
            commands::get_active_theme,
            commands::get_action_catalog,
            commands::read_text_file,
            commands::write_text_file,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::request_close,
            commands::resolve_close,
            commands::create_profile,
            commands::rename_profile,
            commands::delete_profile,
            commands::select_profile,
            commands::export_profile,
            commands::export_macro,
            commands::preview_import,
            commands::apply_import,
            commands::preview_clean_unused_images,
            commands::clean_unused_images,
            commands::create_macro,
            commands::duplicate_macro,
            commands::delete_macro,
            commands::rename_macro,
            commands::update_macro,
            commands::set_macro_enabled,
            commands::reorder_macros,
            commands::update_macro_advanced,
            commands::clear_trigger_image,
            commands::normalize_action,
            commands::validate_hotkey,
            commands::save_all,
            commands::undo,
            commands::redo,
            commands::get_recovery_info,
            commands::recover_unsaved,
            commands::discard_recovery,
            commands::list_windows,
            commands::list_windows_detailed,
            commands::list_targets,
            commands::get_target_status,
            commands::get_window_origin,
            commands::get_window_client_size,
            commands::test_match,
            commands::health_check,
            vision::health_check_proposals,
            vision::apply_health_proposal,
            commands::pick_window_interactive,
            commands::pick_point_interactive,
            commands::pick_region_interactive,
            commands::submit_overlay_result,
            commands::get_overlay_background,
            commands::add_template_image,
            commands::read_template_preview,
            commands::set_scan_visualizer,
            commands::get_scan_visualizer_enabled,
            commands::prepare_start_all,
            commands::start_macro,
            commands::stop_macro,
            commands::toggle_macro,
            commands::run_once,
            commands::start_all,
            commands::stop_all,
            commands::set_pause_all,
            commands::toggle_pause_all,
            commands::get_runner_snapshot,
            commands::get_stats,
            commands::reset_stats,
            commands::get_log_entries,
            commands::clear_log,
            commands::save_log,
            commands::get_updater_state,
            commands::start_update,
            commands::skip_update,
            commands::restart_app
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("Mimic failed to start: {}", error);
    }
}
