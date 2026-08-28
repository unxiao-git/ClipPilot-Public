use serde::Deserialize;
use tauri::{image::Image, ipc::Response, AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::{
    app::AppState,
    autostart,
    config::{self, AppConfig},
    storage::{
        self, BlackboardItem, BlackboardStreamItem, BlackboardWorkspace, ClipboardHistoryItem,
        FavoriteItem, FavoriteTag,
    },
    window,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListClipboardItemsRequest {
    pub query: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTextClipboardItemRequest {
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTagRequest {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameTagRequest {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListFavoritesRequest {
    pub query: Option<String>,
    pub tag_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFavoriteFromHistoryRequest {
    pub history_id: i64,
    pub tag_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFavoriteRequest {
    pub content: String,
    pub tag_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFavoriteRequest {
    pub id: i64,
    pub content: String,
    pub tag_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBlackboardItemRequest {
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBlackboardItemRequest {
    pub id: i64,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackboardIdsRequest {
    pub ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBlackboardWorkspaceRequest {
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddBlackboardStreamItemRequest {
    pub content: String,
    pub source: Option<String>,
}

#[tauri::command]
pub fn health_check() -> &'static str {
    "ClipPilot backend is ready"
}

#[tauri::command]
pub fn get_app_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|config| config.clone())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn check_show_window_shortcut(
    app: AppHandle,
    state: State<'_, AppState>,
    shortcut: String,
) -> window::ShortcutCheckResult {
    let current_shortcut = match state.config.lock() {
        Ok(config) => config.show_window_shortcut.clone(),
        Err(_error) => {
            return window::ShortcutCheckResult {
                status: "error",
                message: "快捷键检测未完成，请稍后重试",
            };
        }
    };

    window::check_show_window_shortcut(&app, &current_shortcut, &shortcut)
}

#[tauri::command]
pub fn update_app_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let mut current_config = state
        .config
        .lock()
        .map_err(|error| error.to_string())?;
    let previous_config = current_config.clone();
    let requested_shortcut = config.show_window_shortcut.trim().to_string();
    let shortcut_changed = previous_config.show_window_shortcut != requested_shortcut;
    let normalized = config.normalized();
    let autostart_changed = previous_config.start_on_boot != normalized.start_on_boot;

    if shortcut_changed {
        let check = window::check_show_window_shortcut(
            &app,
            &previous_config.show_window_shortcut,
            &requested_shortcut,
        );
        if check.status != "available" {
            return Err(check.message.to_string());
        }
    }

    let startup_snapshot = if autostart_changed {
        Some(autostart::sync(normalized.start_on_boot).map_err(|error| error.to_string())?)
    } else {
        None
    };

    if shortcut_changed {
        if let Err(error) = window::replace_show_window_shortcut(
            &app,
            &previous_config.show_window_shortcut,
            &normalized.show_window_shortcut,
        ) {
            if let Some(snapshot) = startup_snapshot.as_ref() {
                if let Err(rollback) = autostart::restore(snapshot) {
                    return Err(format!("{error}; autostart rollback failed: {rollback}"));
                }
            }
            return Err(error.to_string());
        }
    }

    if let Err(error) = config::settings::save(&state.paths.config_path, &normalized) {
        let mut rollback_errors = Vec::new();
        if shortcut_changed {
            if let Err(rollback) = window::replace_show_window_shortcut(
                &app,
                &normalized.show_window_shortcut,
                &previous_config.show_window_shortcut,
            ) {
                rollback_errors.push(format!("shortcut: {rollback}"));
            }
        }
        if let Some(snapshot) = startup_snapshot.as_ref() {
            if let Err(rollback) = autostart::restore(snapshot) {
                rollback_errors.push(format!("autostart: {rollback}"));
            }
        }

        let original = error.to_string();
        return if rollback_errors.is_empty() {
            Err(original)
        } else {
            Err(format!(
                "{original}; configuration rollback failed: {}",
                rollback_errors.join("; ")
            ))
        };
    }

    *current_config = normalized.clone();

    let removed_image_paths =
        storage::history::enforce_limit(&state.paths.database_path, normalized.max_history_items)
            .map_err(|error| error.to_string())?;
    storage::files::remove_unreferenced_images(
        &removed_image_paths,
        &state.paths.clipboard_images_dir,
    );

    Ok(normalized)
}

#[tauri::command]
pub fn list_clipboard_items(
    state: State<'_, AppState>,
    request: Option<ListClipboardItemsRequest>,
) -> Result<Vec<ClipboardHistoryItem>, String> {
    let default_limit = state
        .config
        .lock()
        .map_err(|error| error.to_string())?
        .max_history_items;
    let request = request.unwrap_or(ListClipboardItemsRequest {
        query: None,
        limit: None,
    });
    let limit = request.limit.unwrap_or(default_limit).min(default_limit);

    storage::history::list(&state.paths.database_path, request.query.as_deref(), limit)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_text_clipboard_item(
    state: State<'_, AppState>,
    request: SaveTextClipboardItemRequest,
) -> Result<i64, String> {
    let content = request.content;

    if content.trim().is_empty() {
        return Err("clipboard text is empty".to_string());
    }

    let max_history_items = state
        .config
        .lock()
        .map_err(|error| error.to_string())?
        .max_history_items;
    let item = storage::history::new_text_item(content);
    let result = storage::history::insert(&state.paths.database_path, &item, max_history_items)
        .map_err(|error| error.to_string())?;

    storage::files::remove_unreferenced_images(
        &result.removed_image_paths,
        &state.paths.clipboard_images_dir,
    );

    Ok(result.id)
}

#[tauri::command]
pub fn copy_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let item = storage::history::get(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "clipboard item not found".to_string())?;

    if item.kind.is_text() {
        let content = item
            .content
            .ok_or_else(|| "text clipboard item has no content".to_string())?;
        write_text_to_clipboard(&app, content)?;
    } else {
        let image_path = item
            .image_path
            .ok_or_else(|| "image clipboard item has no image path".to_string())?;
        let image = load_clipboard_image(&image_path, &state.paths.clipboard_images_dir)?;
        app.clipboard()
            .write_image(&image)
            .map_err(|error| error.to_string())?;
    }

    storage::history::touch(&state.paths.database_path, id).map_err(|error| error.to_string())?;
    hide_after_copy_if_needed(&app, &state)?;

    Ok(())
}

#[tauri::command]
pub fn get_clipboard_image_data(state: State<'_, AppState>, id: i64) -> Result<Response, String> {
    let item = storage::history::get(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "clipboard item not found".to_string())?;

    if item.kind.is_text() {
        return Err("clipboard item is not an image".to_string());
    }

    let image_path = item
        .image_path
        .ok_or_else(|| "image clipboard item has no image path".to_string())?;
    let bytes =
        storage::files::read_clipboard_image(&image_path, &state.paths.clipboard_images_dir)
            .map_err(|error| error.to_string())?;

    Ok(Response::new(bytes))
}

#[tauri::command]
pub fn delete_clipboard_item(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let result = storage::history::delete(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?;

    storage::files::remove_unreferenced_images(
        &result.removed_image_paths,
        &state.paths.clipboard_images_dir,
    );

    Ok(result.deleted)
}

#[tauri::command]
pub fn clear_clipboard_items(state: State<'_, AppState>) -> Result<usize, String> {
    let result =
        storage::history::clear(&state.paths.database_path).map_err(|error| error.to_string())?;

    storage::files::remove_unreferenced_images(
        &result.removed_image_paths,
        &state.paths.clipboard_images_dir,
    );

    Ok(result.deleted_count)
}

#[tauri::command]
pub fn list_favorite_tags(state: State<'_, AppState>) -> Result<Vec<FavoriteTag>, String> {
    storage::tags::list(&state.paths.database_path).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_favorite_tag(
    state: State<'_, AppState>,
    request: CreateTagRequest,
) -> Result<FavoriteTag, String> {
    storage::tags::create(&state.paths.database_path, &request.name)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn rename_favorite_tag(
    state: State<'_, AppState>,
    request: RenameTagRequest,
) -> Result<FavoriteTag, String> {
    storage::tags::rename(&state.paths.database_path, request.id, &request.name)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_favorite_tag(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    storage::tags::delete(&state.paths.database_path, id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_favorites(
    state: State<'_, AppState>,
    request: Option<ListFavoritesRequest>,
) -> Result<Vec<FavoriteItem>, String> {
    let request = request.unwrap_or(ListFavoritesRequest {
        query: None,
        tag_id: None,
    });
    storage::favorites::list(
        &state.paths.database_path,
        storage::favorites::FavoriteFilters {
            query: request.query.as_deref(),
            tag_id: request.tag_id,
        },
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_favorite_from_history(
    state: State<'_, AppState>,
    request: CreateFavoriteFromHistoryRequest,
) -> Result<FavoriteItem, String> {
    storage::favorites::create_from_history(
        &state.paths.database_path,
        request.history_id,
        &request.tag_ids,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_favorite(
    state: State<'_, AppState>,
    request: CreateFavoriteRequest,
) -> Result<FavoriteItem, String> {
    storage::favorites::create(
        &state.paths.database_path,
        &request.content,
        None,
        &request.tag_ids,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn update_favorite(
    state: State<'_, AppState>,
    request: UpdateFavoriteRequest,
) -> Result<FavoriteItem, String> {
    storage::favorites::update(
        &state.paths.database_path,
        request.id,
        &request.content,
        &request.tag_ids,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_favorite(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    storage::favorites::delete(&state.paths.database_path, id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn copy_favorite(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let content = storage::favorites::content(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "favorite not found".to_string())?;
    write_text_to_clipboard(&app, content)?;
    storage::favorites::touch(&state.paths.database_path, id).map_err(|error| error.to_string())?;
    hide_after_copy_if_needed(&app, &state)?;

    Ok(())
}

#[tauri::command]
pub fn list_blackboard_items(state: State<'_, AppState>) -> Result<Vec<BlackboardItem>, String> {
    storage::blackboard::list_active(&state.paths.database_path).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_expired_blackboard_items(
    state: State<'_, AppState>,
) -> Result<Vec<BlackboardItem>, String> {
    storage::blackboard::list_expired_candidates(&state.paths.database_path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_blackboard_item(
    state: State<'_, AppState>,
    request: SaveBlackboardItemRequest,
) -> Result<BlackboardItem, String> {
    storage::blackboard::create(&state.paths.database_path, &request.content)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn update_blackboard_item(
    state: State<'_, AppState>,
    request: UpdateBlackboardItemRequest,
) -> Result<BlackboardItem, String> {
    storage::blackboard::update(&state.paths.database_path, request.id, &request.content)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn expire_blackboard_item(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    storage::blackboard::expire(&state.paths.database_path, id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn expire_blackboard_items(
    state: State<'_, AppState>,
    request: BlackboardIdsRequest,
) -> Result<usize, String> {
    storage::blackboard::expire_many(&state.paths.database_path, &request.ids)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn keep_blackboard_items_today(
    state: State<'_, AppState>,
    request: BlackboardIdsRequest,
) -> Result<usize, String> {
    storage::blackboard::keep_today(&state.paths.database_path, &request.ids)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn copy_blackboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let content = storage::blackboard::content(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "blackboard item not found".to_string())?;
    write_text_to_clipboard(&app, content)?;
    storage::blackboard::touch(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?;
    hide_after_copy_if_needed(&app, &state)?;

    Ok(())
}

#[tauri::command]
pub fn get_today_blackboard_workspace(
    state: State<'_, AppState>,
) -> Result<BlackboardWorkspace, String> {
    storage::blackboard::today_workspace(&state.paths.database_path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_today_blackboard_workspace(
    state: State<'_, AppState>,
    request: SaveBlackboardWorkspaceRequest,
) -> Result<BlackboardWorkspace, String> {
    storage::blackboard::save_today_workspace(&state.paths.database_path, &request.content)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn clear_today_blackboard_workspace(
    state: State<'_, AppState>,
) -> Result<BlackboardWorkspace, String> {
    storage::blackboard::clear_today_workspace(&state.paths.database_path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn copy_today_blackboard_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let workspace = storage::blackboard::today_workspace(&state.paths.database_path)
        .map_err(|error| error.to_string())?;

    if workspace.content.trim().is_empty() {
        return Err("blackboard workspace is empty".to_string());
    }

    write_text_to_clipboard(&app, workspace.content)?;
    hide_after_copy_if_needed(&app, &state)?;

    Ok(())
}

#[tauri::command]
pub fn list_today_blackboard_stream(
    state: State<'_, AppState>,
) -> Result<Vec<BlackboardStreamItem>, String> {
    storage::blackboard::list_today_stream(&state.paths.database_path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn add_today_blackboard_stream_item(
    state: State<'_, AppState>,
    request: AddBlackboardStreamItemRequest,
) -> Result<BlackboardStreamItem, String> {
    storage::blackboard::add_today_stream_item(
        &state.paths.database_path,
        &request.content,
        request.source.as_deref().unwrap_or("manual"),
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn copy_today_blackboard_stream_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let content = storage::blackboard::stream_content(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "blackboard stream item not found".to_string())?;
    write_text_to_clipboard(&app, content)?;
    storage::blackboard::touch_stream_item(&state.paths.database_path, id)
        .map_err(|error| error.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn remove_today_blackboard_stream_item(
    state: State<'_, AppState>,
    id: i64,
) -> Result<bool, String> {
    storage::blackboard::remove_stream_item(&state.paths.database_path, id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_blackboard_capture_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    state
        .blackboard_capture
        .lock()
        .map(|enabled| *enabled)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_blackboard_capture_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    {
        let mut current = state
            .blackboard_capture
            .lock()
            .map_err(|error| error.to_string())?;
        *current = enabled;
    }

    Ok(enabled)
}

#[tauri::command]
pub fn get_continuous_copy_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    state
        .continuous_copy
        .lock()
        .map(|enabled| *enabled)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_continuous_copy_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    {
        let mut current = state
            .continuous_copy
            .lock()
            .map_err(|error| error.to_string())?;
        *current = enabled;
    }

    window::set_main_window_always_on_top(&app, enabled).map_err(|error| error.to_string())?;

    Ok(enabled)
}

fn hide_after_copy_if_needed(app: &AppHandle, state: &State<'_, AppState>) -> Result<(), String> {
    let continuous_copy = state
        .continuous_copy
        .lock()
        .map_err(|error| error.to_string())?;

    if !*continuous_copy {
        window::hide_main_window(app).map_err(|error| error.to_string())?;
    }

    Ok(())
}

fn write_text_to_clipboard(app: &AppHandle, content: String) -> Result<(), String> {
    app.clipboard()
        .write_text(content)
        .map_err(|error| error.to_string())
}

fn load_clipboard_image(
    image_path: &str,
    image_root: &std::path::Path,
) -> Result<Image<'static>, String> {
    let bytes = storage::files::read_clipboard_image(image_path, image_root)
        .map_err(|error| error.to_string())?;
    let decoded = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();

    Ok(Image::new_owned(rgba.into_raw(), width, height))
}
