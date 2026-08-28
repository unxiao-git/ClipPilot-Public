export type ClipboardItemKind = "text" | "image";

export interface ClipboardItem {
  id: number;
  kind: ClipboardItemKind;
  preview: string;
  content?: string | null;
  imagePath?: string | null;
  contentHash: string;
  createdAt: string;
}

export interface AppConfig {
  maxHistoryItems: number;
  showWindowShortcut: string;
  startOnBoot: boolean;
}

export interface ListClipboardItemsRequest {
  query?: string;
  limit?: number;
}

export interface FavoriteTag {
  id: number;
  name: string;
  createdAt: string;
  updatedAt: string;
}

export interface FavoriteItem {
  id: number;
  content: string;
  preview: string;
  sourceHistoryId?: number | null;
  tags: FavoriteTag[];
  createdAt: string;
  updatedAt: string;
  lastUsedAt?: string | null;
}

export interface ListFavoritesRequest {
  query?: string;
  tagId?: number | null;
}

export interface BlackboardItem {
  id: number;
  content: string;
  preview: string;
  boardDate: string;
  status: "active" | "expired";
  createdAt: string;
  updatedAt: string;
  lastUsedAt?: string | null;
}

export interface BlackboardWorkspace {
  boardDate: string;
  content: string;
  createdAt: string;
  updatedAt: string;
}

export type BlackboardStreamSource = "clipboard" | "history" | "favorite" | "manual";

export interface BlackboardStreamItem {
  id: number;
  content: string;
  preview: string;
  contentHash: string;
  source: BlackboardStreamSource;
  boardDate: string;
  createdAt: string;
  updatedAt: string;
  lastUsedAt?: string | null;
}
