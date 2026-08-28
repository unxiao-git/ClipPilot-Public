use std::sync::Mutex;

use tauri::Manager;

use crate::{clipboard, config, storage, window};

pub mod startup;

pub struct AppState {
    pub paths: config::PortablePaths,
    pub config: Mutex<config::AppConfig>,
    pub continuous_copy: Mutex<bool>,
    pub blackboard_capture: Mutex<bool>,
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let paths = config::portable_paths::ensure_portable_dirs(app.handle())?;
    storage::database::initialize(&paths.database_path)?;
    let mut app_config = config::settings::load_or_create(&paths.config_path)?;
    if let Err(error) = crate::autostart::sync(app_config.start_on_boot) {
        startup::append_log(
            &paths.logs_dir,
            "autostart",
            &format!("startup entry synchronization failed: {error}"),
        );
    }

    match window::register_show_window_shortcut(app.handle(), &app_config.show_window_shortcut) {
        Some(registered_shortcut) => {
            if registered_shortcut != app_config.show_window_shortcut {
                app_config.show_window_shortcut = registered_shortcut;
                if let Err(error) = config::settings::save(&paths.config_path, &app_config) {
                    eprintln!("Failed to save fallback shortcut: {error}");
                }
            }
        }
        None => eprintln!("No global shortcut could be registered; tray menu remains available."),
    }
    window::setup_tray(app.handle())?;
    window::setup_window_close_behavior(app.handle());

    app.manage(AppState {
        paths,
        config: Mutex::new(app_config),
        continuous_copy: Mutex::new(false),
        blackboard_capture: Mutex::new(false),
    });

    clipboard::listener::start_listener(app.handle().clone());

    Ok(())
}
