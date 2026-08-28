export type ShortcutCheckStatus = "available" | "occupied" | "invalid" | "error";

export type ShortcutCheckResult = {
  status: ShortcutCheckStatus;
  message: string;
};
import { invoke } from "@tauri-apps/api/core";

import type {
  AppConfig,
  BlackboardItem,
  BlackboardStreamItem,
  BlackboardStreamSource,
  BlackboardWorkspace,
  ClipboardItem,
  FavoriteItem,
  FavoriteTag,
  ListClipboardItemsRequest,
  ListFavoritesRequest,
} from "../types/clipboard";

export async function getAppConfig() {
  return invoke<AppConfig>("get_app_config");
}

export async function updateAppConfig(config: AppConfig) {
  return invoke<AppConfig>("update_app_config", { config });
}
export async function checkShowWindowShortcut(shortcut: string) {
  return invoke<ShortcutCheckResult>("check_show_window_shortcut", { shortcut });
}

export async function listClipboardItems(request?: ListClipboardItemsRequest) {
  return invoke<ClipboardItem[]>("list_clipboard_items", { request: request ?? null });
}

export async function saveTextClipboardItem(content: string) {
  return invoke<number>("save_text_clipboard_item", { request: { content } });
}

export async function copyClipboardItem(id: number) {
  return invoke<void>("copy_clipboard_item", { id });
}

export async function getClipboardImageData(id: number) {
  return invoke<ArrayBuffer>("get_clipboard_image_data", { id });
}

export async function deleteClipboardItem(id: number) {
  return invoke<boolean>("delete_clipboard_item", { id });
}

export async function clearClipboardItems() {
  return invoke<number>("clear_clipboard_items");
}

export async function listFavoriteTags() {
  return invoke<FavoriteTag[]>("list_favorite_tags");
}

export async function createFavoriteTag(name: string) {
  return invoke<FavoriteTag>("create_favorite_tag", { request: { name } });
}

export async function renameFavoriteTag(id: number, name: string) {
  return invoke<FavoriteTag>("rename_favorite_tag", { request: { id, name } });
}

export async function deleteFavoriteTag(id: number) {
  return invoke<boolean>("delete_favorite_tag", { id });
}

export async function listFavorites(request?: ListFavoritesRequest) {
  return invoke<FavoriteItem[]>("list_favorites", { request: request ?? null });
}

export async function createFavoriteFromHistory(historyId: number, tagIds: number[]) {
  return invoke<FavoriteItem>("create_favorite_from_history", {
    request: { historyId, tagIds },
  });
}

export async function createFavorite(content: string, tagIds: number[]) {
  return invoke<FavoriteItem>("create_favorite", { request: { content, tagIds } });
}

export async function updateFavorite(id: number, content: string, tagIds: number[]) {
  return invoke<FavoriteItem>("update_favorite", { request: { id, content, tagIds } });
}

export async function deleteFavorite(id: number) {
  return invoke<boolean>("delete_favorite", { id });
}

export async function copyFavorite(id: number) {
  return invoke<void>("copy_favorite", { id });
}

export async function listBlackboardItems() {
  return invoke<BlackboardItem[]>("list_blackboard_items");
}

export async function listExpiredBlackboardItems() {
  return invoke<BlackboardItem[]>("list_expired_blackboard_items");
}

export async function createBlackboardItem(content: string) {
  return invoke<BlackboardItem>("create_blackboard_item", { request: { content } });
}

export async function updateBlackboardItem(id: number, content: string) {
  return invoke<BlackboardItem>("update_blackboard_item", { request: { id, content } });
}

export async function expireBlackboardItem(id: number) {
  return invoke<boolean>("expire_blackboard_item", { id });
}

export async function expireBlackboardItems(ids: number[]) {
  return invoke<number>("expire_blackboard_items", { request: { ids } });
}

export async function keepBlackboardItemsToday(ids: number[]) {
  return invoke<number>("keep_blackboard_items_today", { request: { ids } });
}

export async function copyBlackboardItem(id: number) {
  return invoke<void>("copy_blackboard_item", { id });
}

export async function getTodayBlackboardWorkspace() {
  return invoke<BlackboardWorkspace>("get_today_blackboard_workspace");
}

export async function saveTodayBlackboardWorkspace(content: string) {
  return invoke<BlackboardWorkspace>("save_today_blackboard_workspace", { request: { content } });
}

export async function clearTodayBlackboardWorkspace() {
  return invoke<BlackboardWorkspace>("clear_today_blackboard_workspace");
}

export async function copyTodayBlackboardWorkspace() {
  return invoke<void>("copy_today_blackboard_workspace");
}

export async function listTodayBlackboardStream() {
  return invoke<BlackboardStreamItem[]>("list_today_blackboard_stream");
}

export async function addTodayBlackboardStreamItem(content: string, source: BlackboardStreamSource) {
  return invoke<BlackboardStreamItem>("add_today_blackboard_stream_item", {
    request: { content, source },
  });
}

export async function copyTodayBlackboardStreamItem(id: number) {
  return invoke<void>("copy_today_blackboard_stream_item", { id });
}

export async function removeTodayBlackboardStreamItem(id: number) {
  return invoke<boolean>("remove_today_blackboard_stream_item", { id });
}

export async function getBlackboardCaptureEnabled() {
  return invoke<boolean>("get_blackboard_capture_enabled");
}

export async function setBlackboardCaptureEnabled(enabled: boolean) {
  return invoke<boolean>("set_blackboard_capture_enabled", { enabled });
}

export async function getContinuousCopyEnabled() {
  return invoke<boolean>("get_continuous_copy_enabled");
}

export async function setContinuousCopyEnabled(enabled: boolean) {
  return invoke<boolean>("set_continuous_copy_enabled", { enabled });
}
