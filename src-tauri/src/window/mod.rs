use serde::Serialize;
use tauri::{
    menu::{MenuBuilder, MenuEvent, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const TRAY_SHOW_ID: &str = "show-main-window";
const TRAY_QUIT_ID: &str = "quit-app";
const SHOW_WINDOW_SHORTCUT_FALLBACKS: &[&str] = &["Ctrl+Shift+V", "Ctrl+Alt+C", "Ctrl+Alt+V"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutCheckResult {
    pub status: &'static str,
    pub message: &'static str,
}

pub fn register_show_window_shortcut(app: &tauri::AppHandle, shortcut: &str) -> Option<String> {
    let mut candidates = vec![shortcut.trim()];
    candidates.extend(SHOW_WINDOW_SHORTCUT_FALLBACKS);

    let mut tried_shortcuts = Vec::new();

    for candidate in candidates {
        if candidate.is_empty() || tried_shortcuts.contains(&candidate) {
            continue;
        }

        tried_shortcuts.push(candidate);

        match register_single_show_window_shortcut(app, candidate) {
            Ok(()) => return Some(candidate.to_string()),
            Err(_error) => {}
        }
    }

    None
}

fn register_single_show_window_shortcut(
    app: &tauri::AppHandle,
    shortcut: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let shortcut = shortcut.parse::<Shortcut>()?;

    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = show_main_window(app);
            }
        })?;

    Ok(())
}

pub fn check_show_window_shortcut(
    app: &tauri::AppHandle,
    current_shortcut: &str,
    candidate_shortcut: &str,
) -> ShortcutCheckResult {
    let candidate_shortcut = candidate_shortcut.trim();

    if candidate_shortcut.is_empty() {
        return ShortcutCheckResult {
            status: "invalid",
            message: "请先按下快捷键组合",
        };
    }

    let candidate = match candidate_shortcut.parse::<Shortcut>() {
        Ok(candidate) => candidate,
        Err(_error) => {
            return ShortcutCheckResult {
                status: "invalid",
                message: "快捷键格式不受支持，请重新录入",
            };
        }
    };

    if current_shortcut
        .trim()
        .parse::<Shortcut>()
        .map(|current| current == candidate)
        .unwrap_or(false)
    {
        return ShortcutCheckResult {
            status: "available",
            message: "当前快捷键可继续使用",
        };
    }

    match app
        .global_shortcut()
        .on_shortcut(candidate, |_app, _shortcut, _event| {})
    {
        Ok(()) => match app.global_shortcut().unregister(candidate) {
            Ok(()) => ShortcutCheckResult {
                status: "available",
                message: "快捷键可用",
            },
            Err(_error) => ShortcutCheckResult {
                status: "error",
                message: "快捷键检测未完成，请稍后重试",
            },
        },
        Err(_error) => ShortcutCheckResult {
            status: "occupied",
            message: "该快捷键已被其他程序占用",
        },
    }
}
pub fn replace_show_window_shortcut(
    app: &tauri::AppHandle,
    previous_shortcut: &str,
    next_shortcut: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let previous_shortcut = previous_shortcut.trim();
    let next_shortcut = next_shortcut.trim();

    if previous_shortcut == next_shortcut {
        return Ok(());
    }

    let next = next_shortcut.parse::<Shortcut>()?;
    let mut previous = None;
    let mut previous_was_registered = false;

    if !previous_shortcut.is_empty() {
        let parsed_previous = previous_shortcut.parse::<Shortcut>()?;
        previous_was_registered = app.global_shortcut().is_registered(parsed_previous);

        if previous_was_registered {
            app.global_shortcut().unregister(parsed_previous)?;
        }

        previous = Some(parsed_previous);
    }

    if let Err(error) = app
        .global_shortcut()
        .on_shortcut(next, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = show_main_window(app);
            }
        })
    {
        if previous_was_registered {
            if let Some(previous) = previous {
                let _ = app
                    .global_shortcut()
                    .on_shortcut(previous, |app, _shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            let _ = show_main_window(app);
                        }
                    });
            }
        }

        return Err(Box::new(error));
    }

    Ok(())
}

pub fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show_item = MenuItemBuilder::with_id(TRAY_SHOW_ID, "显示 ClipPilot").build(app)?;
    let quit_item = MenuItemBuilder::with_id(TRAY_QUIT_ID, "退出").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&show_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let mut builder = TrayIconBuilder::new()
        .tooltip("ClipPilot")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_tray_menu_event)
        .on_tray_icon_event(handle_tray_icon_event);

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;

    Ok(())
}

pub fn setup_window_close_behavior(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let app_handle = app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = hide_main_window(&app_handle);
            }
        });
    }
}

pub fn show_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    }

    Ok(())
}

pub fn hide_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide()?;
    }

    Ok(())
}

pub fn set_main_window_always_on_top(
    app: &tauri::AppHandle,
    always_on_top: bool,
) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.set_always_on_top(always_on_top)?;
    }

    Ok(())
}

fn handle_tray_menu_event(app: &tauri::AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        TRAY_SHOW_ID => {
            let _ = show_main_window(app);
        }
        TRAY_QUIT_ID => {
            app.exit(0);
        }
        _ => {}
    }
}

fn handle_tray_icon_event(tray: &tauri::tray::TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        let _ = show_main_window(tray.app_handle());
    }
}
