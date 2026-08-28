pub mod app;
pub mod autostart;
pub mod clipboard;
pub mod commands;
pub mod config;
pub mod features;
pub mod storage;
pub mod window;

pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(app::setup)
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::get_app_config,
            commands::check_show_window_shortcut,
            commands::update_app_config,
            commands::list_clipboard_items,
            commands::save_text_clipboard_item,
            commands::copy_clipboard_item,
            commands::get_clipboard_image_data,
            commands::delete_clipboard_item,
            commands::clear_clipboard_items,
            commands::list_favorite_tags,
            commands::create_favorite_tag,
            commands::rename_favorite_tag,
            commands::delete_favorite_tag,
            commands::list_favorites,
            commands::create_favorite_from_history,
            commands::create_favorite,
            commands::update_favorite,
            commands::delete_favorite,
            commands::copy_favorite,
            commands::list_blackboard_items,
            commands::list_expired_blackboard_items,
            commands::create_blackboard_item,
            commands::update_blackboard_item,
            commands::expire_blackboard_item,
            commands::expire_blackboard_items,
            commands::keep_blackboard_items_today,
            commands::copy_blackboard_item,
            commands::get_today_blackboard_workspace,
            commands::save_today_blackboard_workspace,
            commands::clear_today_blackboard_workspace,
            commands::copy_today_blackboard_workspace,
            commands::list_today_blackboard_stream,
            commands::add_today_blackboard_stream_item,
            commands::copy_today_blackboard_stream_item,
            commands::remove_today_blackboard_stream_item,
            commands::get_blackboard_capture_enabled,
            commands::set_blackboard_capture_enabled,
            commands::get_continuous_copy_enabled,
            commands::set_continuous_copy_enabled,
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        app::startup::report_startup_failure(&error.to_string());
    }
}
