import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { ErrorBoundary } from "../app/ErrorBoundary";
import { ClipboardHistoryItem } from "../components/ClipboardHistoryItem";
import {
  clearClipboardItems,
  copyClipboardItem,
  copyFavorite,
  createFavorite,
  createFavoriteFromHistory,
  createFavoriteTag,
  deleteClipboardItem,
  deleteFavorite,
  deleteFavoriteTag,
  addTodayBlackboardStreamItem,
  getAppConfig,
  getBlackboardCaptureEnabled,
  getContinuousCopyEnabled,
  getTodayBlackboardWorkspace,
  listClipboardItems,
  listFavorites,
  listFavoriteTags,
  listTodayBlackboardStream,
  renameFavoriteTag,
  clearTodayBlackboardWorkspace,
  copyTodayBlackboardStreamItem,
  copyTodayBlackboardWorkspace,
  checkShowWindowShortcut,
  removeTodayBlackboardStreamItem,
  saveTodayBlackboardWorkspace,
  setBlackboardCaptureEnabled,
  setContinuousCopyEnabled,
  updateAppConfig,
  updateFavorite,
} from "../services/clipboardApi";
import type { AppConfig, BlackboardStreamItem, ClipboardItem, FavoriteItem, FavoriteTag } from "../types/clipboard";
import type { ShortcutCheckStatus } from "../services/clipboardApi";
import { captureShortcut } from "../utils/shortcutCapture";
import { getTabFromShortcut, type AppTab } from "../utils/tabShortcuts";


type QuickTagPrompt =
  | { mode: "existing"; tag: FavoriteTag; name: string }
  | { mode: "new"; name: string };
type MaxHistoryConfirm = {
  currentCount: number;
  nextLimit: number;
};
type ShortcutValidation = {
  status: ShortcutCheckStatus | "capturing" | "checking";
  message: string;
};

type SafeBlackboardStreamItem = {
  id: number;
  key: string;
  source: BlackboardStreamItem["source"];
  content: string;
  preview: string;
  updatedAtLabel: string;
};

type DiagnosticEntry = {
  action: string;
  detail?: string;
  timestamp: string;
};

type BlackboardStreamPanelProps = {
  items: BlackboardStreamItem[];
  isBlackboardCapture: boolean;
  onCopy: (id: number) => Promise<void>;
  onRemove: (id: number) => Promise<void>;
  onSearchChange: (query: string) => void;
};

const HISTORY_CHANGED_EVENT = "clipboard-history-changed";
const MIN_HISTORY_ITEMS = 10;
const MAX_HISTORY_ITEMS = 10000;
const LAST_UI_ERROR_KEY = "clippilot:last-ui-error";

function safeSearchText(value: unknown) {
  return typeof value === "string" ? value : "";
}

function storeLastUiError(source: string, reason: unknown) {
  const message = reason instanceof Error ? reason.message : String(reason);
  const stack = reason instanceof Error ? reason.stack : undefined;

  try {
    window.localStorage.setItem(LAST_UI_ERROR_KEY, JSON.stringify({ message, source, stack, timestamp: new Date().toISOString() }));
  } catch (error) {
    console.error("Failed to store UI error", error);
  }
}

function readLastUiError() {
  try {
    return window.localStorage.getItem(LAST_UI_ERROR_KEY);
  } catch {
    return null;
  }
}

function safeDateLabel(value: unknown) {
  const dateText = safeSearchText(value);

  if (!dateText) {
    return "时间未知";
  }

  const timestamp = new Date(dateText).getTime();

  if (!Number.isFinite(timestamp)) {
    return "时间未知";
  }

  return new Date(timestamp).toLocaleString();
}

function normalizeBlackboardStreamItem(item: BlackboardStreamItem, index: number): SafeBlackboardStreamItem {
  const content = safeSearchText(item.content);
  const rawPreview = safeSearchText(item.preview).trim();
  const previewSource = rawPreview || content.trim();
  const preview = previewSource ? (previewSource.length > 160 ? `${previewSource.slice(0, 160)}…` : previewSource) : "（空内容）";
  const id = Number.isFinite(item.id) ? item.id : -1;

  return {
    id,
    key: id >= 0 ? String(id) : `blackboard-stream-${index}`,
    source: item.source || "manual",
    content,
    preview,
    updatedAtLabel: safeDateLabel(item.updatedAt),
  };
}

function selectedTagIds(tags: FavoriteTag[]) {
  return tags.map((tag) => tag.id);
}

function uniqueTagIds(tagIds: number[]) {
  return [...new Set(tagIds)];
}

function blackboardStreamSourceLabel(source: BlackboardStreamItem["source"]) {
  switch (source) {
    case "history":
      return "历史";
    case "favorite":
      return "常用";
    case "manual":
      return "手动";
    default:
      return "剪贴板";
  }
}

function isEditableTarget(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) {
    return false;
  }

  return target.isContentEditable || target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement;
}

export function ClipboardPage() {
  const historyScrollTopRef = useRef(0);
  const blackboardWorkspaceRef = useRef<HTMLElement | null>(null);
  const [activeTab, setActiveTab] = useState<AppTab>("history");
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [favorites, setFavorites] = useState<FavoriteItem[]>([]);
  const [tags, setTags] = useState<FavoriteTag[]>([]);
  const [blackboardStreamItems, setBlackboardStreamItems] = useState<BlackboardStreamItem[]>([]);
  const [blackboardWorkspace, setBlackboardWorkspace] = useState("");
  const [savedBlackboardWorkspace, setSavedBlackboardWorkspace] = useState("");
  const [blackboardWorkspaceDate, setBlackboardWorkspaceDate] = useState("");
  const [isBlackboardCapture, setIsBlackboardCapture] = useState(false);
  const [isSavingBlackboardWorkspace, setIsSavingBlackboardWorkspace] = useState(false);
  const [isClearBlackboardWorkspaceConfirmVisible, setIsClearBlackboardWorkspaceConfirmVisible] = useState(false);
  const [historySearch, setHistorySearch] = useState("");
  const [favoriteSearch, setFavoriteSearch] = useState("");
  const [selectedTagId, setSelectedTagId] = useState<number | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [maxHistoryDraft, setMaxHistoryDraft] = useState("");
  const [startOnBootDraft, setStartOnBootDraft] = useState(false);
  const [shortcutDraft, setShortcutDraft] = useState("");
  const [shortcutValidation, setShortcutValidation] = useState<ShortcutValidation>({ status: "available", message: "当前快捷键可用" });
  const [isCapturingShortcut, setIsCapturingShortcut] = useState(false);
  const [maxHistoryConfirm, setMaxHistoryConfirm] = useState<MaxHistoryConfirm | null>(null);
  const [newTagName, setNewTagName] = useState("");
  const [newFavoriteContent, setNewFavoriteContent] = useState("");
  const [editingFavoriteId, setEditingFavoriteId] = useState<number | null>(null);
  const [editingFavoriteContent, setEditingFavoriteContent] = useState("");
  const [editingFavoriteTagIds, setEditingFavoriteTagIds] = useState<number[]>([]);
  const [favoriteTagDraft, setFavoriteTagDraft] = useState<number[]>([]);
  const [pendingFavoriteItem, setPendingFavoriteItem] = useState<ClipboardItem | null>(null);
  const [pendingFavoriteTagIds, setPendingFavoriteTagIds] = useState<number[]>([]);
  const [quickTagName, setQuickTagName] = useState("");
  const [quickTagPrompt, setQuickTagPrompt] = useState<QuickTagPrompt | null>(null);
  const [favoriteDialogMessage, setFavoriteDialogMessage] = useState<string | null>(null);
  const [isContinuousCopy, setIsContinuousCopy] = useState(false);
  const [isSettingsDrawerOpen, setIsSettingsDrawerOpen] = useState(false);
  const [isBlackboardWorkspaceFloating, setIsBlackboardWorkspaceFloating] = useState(false);
  const [diagnosticEntries, setDiagnosticEntries] = useState<DiagnosticEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [isSavingConfig, setIsSavingConfig] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const shortcutValidationRequestRef = useRef(0);

  const refreshHistory = useCallback(async () => {
    const nextItems = await listClipboardItems({ query: historySearch });
    setItems(nextItems);
  }, [historySearch]);

  const refreshFavorites = useCallback(async () => {
    const [nextTags, nextFavorites] = await Promise.all([
      listFavoriteTags(),
      listFavorites({ query: favoriteSearch, tagId: selectedTagId }),
    ]);
    setTags(nextTags);
    setFavorites(nextFavorites);
  }, [favoriteSearch, selectedTagId]);

  const showAllFavorites = useCallback(async () => {
    const [nextTags, nextFavorites] = await Promise.all([
      listFavoriteTags(),
      listFavorites({ query: "", tagId: null }),
    ]);
    setTags(nextTags);
    setFavorites(nextFavorites);
  }, []);

  const refreshBlackboard = useCallback(async () => {
    const [workspace, streamItems, captureEnabled] = await Promise.all([
      getTodayBlackboardWorkspace(),
      listTodayBlackboardStream(),
      getBlackboardCaptureEnabled(),
    ]);
    setBlackboardWorkspace(workspace.content);
    setSavedBlackboardWorkspace(workspace.content);
    setBlackboardWorkspaceDate(workspace.boardDate);
    setBlackboardStreamItems(streamItems);
    setIsBlackboardCapture(captureEnabled);
  }, []);

  const refreshBlackboardStream = useCallback(async () => {
    const [streamItems, captureEnabled] = await Promise.all([
      listTodayBlackboardStream(),
      getBlackboardCaptureEnabled(),
    ]);
    setBlackboardStreamItems(streamItems);
    setIsBlackboardCapture(captureEnabled);
  }, []);

  const refreshAll = useCallback(async () => {
    setIsLoading(true);
    setError(null);

    try {
      await Promise.all([refreshHistory(), refreshFavorites(), refreshBlackboard()]);
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    } finally {
      setIsLoading(false);
    }
  }, [refreshBlackboard, refreshFavorites, refreshHistory]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    const handleTabShortcut = (event: KeyboardEvent) => {
      const nextTab = getTabFromShortcut(event, isEditableTarget(event.target));

      if (!nextTab) {
        return;
      }

      event.preventDefault();
      setActiveTab(nextTab);
      setIsBlackboardWorkspaceFloating(false);
    };

    window.addEventListener("keydown", handleTabShortcut);
    return () => window.removeEventListener("keydown", handleTabShortcut);
  }, []);

  useEffect(() => {
    if (activeTab !== "blackboard") {
      setIsBlackboardWorkspaceFloating(false);
    }
  }, [activeTab]);

  useEffect(() => {
    if (activeTab !== "history") {
      return undefined;
    }

    const restoreTimeoutId = window.setTimeout(() => {
      window.scrollTo({ top: historyScrollTopRef.current });
    }, 0);

    const rememberHistoryScroll = () => {
      historyScrollTopRef.current = window.scrollY;
    };

    window.addEventListener("scroll", rememberHistoryScroll, { passive: true });

    return () => {
      window.clearTimeout(restoreTimeoutId);
      rememberHistoryScroll();
      window.removeEventListener("scroll", rememberHistoryScroll);
    };
  }, [activeTab, items.length]);

  useEffect(() => {
    const handleWindowError = (event: ErrorEvent) => {
      storeLastUiError("window.error", event.error ?? event.message);
    };
    const handleUnhandledRejection = (event: PromiseRejectionEvent) => {
      storeLastUiError("unhandledrejection", event.reason);
    };

    window.addEventListener("error", handleWindowError);
    window.addEventListener("unhandledrejection", handleUnhandledRejection);

    return () => {
      window.removeEventListener("error", handleWindowError);
      window.removeEventListener("unhandledrejection", handleUnhandledRejection);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;

    void Promise.all([getAppConfig(), getContinuousCopyEnabled(), getBlackboardCaptureEnabled()])
      .then(([nextConfig, nextContinuousCopy, nextBlackboardCapture]) => {
        if (cancelled) {
          return;
        }

        setConfig(nextConfig);
        setMaxHistoryDraft(String(nextConfig.maxHistoryItems));
        setStartOnBootDraft(nextConfig.startOnBoot);
        setShortcutDraft(nextConfig.showWindowShortcut);
        setIsContinuousCopy(nextContinuousCopy);
        setIsBlackboardCapture(nextBlackboardCapture);
      })
      .catch((unknownError) => {
        if (!cancelled) {
          setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
        }
      });

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void listen(HISTORY_CHANGED_EVENT, () => {
      void refreshHistory();
      if (activeTab === "blackboard") {
        void refreshBlackboardStream();
      }
    }).then((nextUnlisten) => {
      unlisten = nextUnlisten;
    });

    return () => {
      unlisten?.();
    };
  }, [activeTab, refreshBlackboardStream, refreshHistory]);

  useEffect(() => {
    let cancelled = false;

    void setBlackboardCaptureEnabled(activeTab === "blackboard")
      .then((enabled) => {
        if (!cancelled) {
          setIsBlackboardCapture(enabled);
        }
      })
      .catch((unknownError) => {
        if (!cancelled) {
          setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
        }
      });

    if (activeTab === "blackboard") {
      void refreshBlackboard();
    }

    return () => {
      cancelled = true;
    };
  }, [activeTab, refreshBlackboard]);

  useEffect(() => {
    if (activeTab !== "blackboard" || blackboardWorkspace === savedBlackboardWorkspace) {
      return undefined;
    }

    const timeoutId = window.setTimeout(() => {
      void saveTodayBlackboardWorkspace(blackboardWorkspace)
        .then((workspace) => {
          setSavedBlackboardWorkspace(workspace.content);
          setBlackboardWorkspaceDate(workspace.boardDate);
        })
        .catch((unknownError) => {
          setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
        });
    }, 800);

    return () => window.clearTimeout(timeoutId);
  }, [activeTab, blackboardWorkspace, savedBlackboardWorkspace]);

  const tagOptions = useMemo(() => tags.map((tag) => ({ label: tag.name, value: tag.id })), [tags]);


  const recordDiagnostic = useCallback((action: string, detail?: string) => {
    const entry = {
      action,
      detail,
      timestamp: new Date().toLocaleString(),
    };

    setDiagnosticEntries((entries) => [entry, ...entries].slice(0, 20));
  }, []);

  const runAction = useCallback(async (action: () => Promise<void>, successMessage?: string) => {
    setError(null);
    setStatus(null);

    try {
      await action();
      if (successMessage) {
        setStatus(successMessage);
      }
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    }
  }, []);

  const persistMaxHistoryItems = useCallback(async (nextLimit: number) => {
    if (!config) {
      setError("配置尚未加载完成");
      return;
    }

    setIsSavingConfig(true);
    setError(null);

    try {
      const nextConfig = await updateAppConfig({
        ...config,
        maxHistoryItems: nextLimit,
        startOnBoot: startOnBootDraft,
      });
      setConfig(nextConfig);
      setMaxHistoryDraft(String(nextConfig.maxHistoryItems));
      setStartOnBootDraft(nextConfig.startOnBoot);
      setMaxHistoryConfirm(null);
      await refreshHistory();
      setStatus("设置已保存");
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    } finally {
      setIsSavingConfig(false);
    }
  }, [config, refreshHistory, startOnBootDraft]);

  const saveMaxHistoryItems = useCallback(async () => {
    const parsedValue = Number.parseInt(maxHistoryDraft, 10);

    if (!Number.isFinite(parsedValue) || parsedValue < MIN_HISTORY_ITEMS || parsedValue > MAX_HISTORY_ITEMS) {
      setMaxHistoryConfirm(null);
      setError(`最大保存数量范围是 ${MIN_HISTORY_ITEMS}–${MAX_HISTORY_ITEMS}`);
      return;
    }

    const currentCount = items.length;

    if (parsedValue < currentCount) {
      setError(null);
      setStatus(null);
      setMaxHistoryConfirm({ currentCount, nextLimit: parsedValue });
      return;
    }

    await persistMaxHistoryItems(parsedValue);
  }, [items.length, maxHistoryDraft, persistMaxHistoryItems]);

  const beginShortcutCapture = useCallback(() => {
    setIsCapturingShortcut(true);
    setShortcutValidation({ status: "capturing", message: "请按下快捷键组合，按 Esc 取消" });
  }, []);

  const checkShortcutDraft = useCallback(async (nextShortcut: string) => {
    const requestId = shortcutValidationRequestRef.current + 1;
    shortcutValidationRequestRef.current = requestId;
    setShortcutValidation({ status: "checking", message: "正在检测快捷键是否被占用…" });

    try {
      const result = await checkShowWindowShortcut(nextShortcut);
      if (shortcutValidationRequestRef.current === requestId) {
        setShortcutValidation(result);
      }
    } catch {
      if (shortcutValidationRequestRef.current === requestId) {
        setShortcutValidation({ status: "error", message: "快捷键检测失败，请重试" });
      }
    }
  }, []);

  const captureShowWindowShortcut = useCallback((event: React.KeyboardEvent<HTMLInputElement>) => {
    event.preventDefault();
    event.stopPropagation();

    if (event.key === "Escape") {
      setIsCapturingShortcut(false);
      setShortcutDraft(config?.showWindowShortcut ?? "");
      setShortcutValidation({ status: "available", message: "当前快捷键可用" });
      return;
    }

    if (["Control", "Alt", "Shift", "Meta", "OS"].includes(event.key)) {
      setIsCapturingShortcut(true);
      setShortcutValidation({ status: "capturing", message: "请继续按字母、数字或功能键" });
      return;
    }

    const nextShortcut = captureShortcut(event.nativeEvent);
    if (!nextShortcut) {
      setShortcutValidation({ status: "invalid", message: "请按至少包含一个修饰键的组合，例如 Ctrl+Shift+V" });
      return;
    }

    setShortcutDraft(nextShortcut);
    setIsCapturingShortcut(false);
    void checkShortcutDraft(nextShortcut);
  }, [checkShortcutDraft, config]);

  const saveShowWindowShortcut = useCallback(async () => {
    if (!config) {
      setError("配置尚未加载完成");
      return;
    }

    if (shortcutValidation.status !== "available") {
      setShortcutValidation({ status: "invalid", message: "请先录入并确认快捷键可用" });
      return;
    }

    const nextShortcut = shortcutDraft.trim();
    if (!nextShortcut) {
      setShortcutValidation({ status: "invalid", message: "请先按下快捷键组合" });
      return;
    }

    setIsSavingConfig(true);
    setError(null);
    setStatus(null);

    try {
      const nextConfig = await updateAppConfig({
        ...config,
        showWindowShortcut: nextShortcut,
      });
      setConfig(nextConfig);
      setShortcutDraft(nextConfig.showWindowShortcut);
      setShortcutValidation({ status: "available", message: "快捷键已保存" });
      setStatus("快捷键已保存：" + nextConfig.showWindowShortcut);
    } catch (unknownError) {
      const errorMessage = unknownError instanceof Error ? unknownError.message : String(unknownError);
      const isOccupied = errorMessage.includes("占用");
      setShortcutValidation({
        status: isOccupied ? "occupied" : "error",
        message: isOccupied ? "该快捷键已被其他程序占用" : "快捷键保存失败，原快捷键仍保留",
      });
    } finally {
      setIsSavingConfig(false);
    }
  }, [config, shortcutDraft, shortcutValidation.status]);

  const closeSettingsDrawer = useCallback(() => {
    setIsSettingsDrawerOpen(false);
    setIsCapturingShortcut(false);
    if (config) {
      setMaxHistoryDraft(String(config.maxHistoryItems));
      setStartOnBootDraft(config.startOnBoot);
      setShortcutDraft(config.showWindowShortcut);
      setShortcutValidation({ status: "available", message: "当前快捷键可用" });
    }
  }, [config]);

  const toggleContinuousCopy = useCallback(async () => {
    await runAction(async () => {
      const nextValue = await setContinuousCopyEnabled(!isContinuousCopy);
      setIsContinuousCopy(nextValue);
    }, !isContinuousCopy ? "已开启连续复制" : "已关闭连续复制");
  }, [isContinuousCopy, runAction]);

  const toggleTagDraft = useCallback((tagId: number) => {
    setFavoriteTagDraft((current) =>
      current.includes(tagId) ? current.filter((id) => id !== tagId) : [...current, tagId],
    );
  }, []);

  const toggleEditingTag = useCallback((tagId: number) => {
    setEditingFavoriteTagIds((current) =>
      current.includes(tagId) ? current.filter((id) => id !== tagId) : [...current, tagId],
    );
  }, []);

  const copyDiagnostics = useCallback(async () => {
    const diagnostics = {
      currentTime: new Date().toISOString(),
      activeTab,
      historyScrollTop: historyScrollTopRef.current,
      blackboardStreamItems: blackboardStreamItems.length,
      isBlackboardCapture,
      isContinuousCopy,
      lastStatus: status,
      lastError: error,
      lastUiError: readLastUiError(),
      recentActions: diagnosticEntries,
    };

    await navigator.clipboard.writeText(JSON.stringify(diagnostics, null, 2));
    setStatus("诊断信息已复制");
  }, [activeTab, blackboardStreamItems.length, diagnosticEntries, error, isBlackboardCapture, isContinuousCopy, status]);

  const scrollHistoryToTop = useCallback(() => {
    historyScrollTopRef.current = 0;
    window.scrollTo({ top: 0, behavior: "smooth" });
    recordDiagnostic("history-scroll-top");
  }, [recordDiagnostic]);
  const showBlackboardWorkspaceInPage = useCallback(() => {
    setIsBlackboardWorkspaceFloating(false);
    window.setTimeout(() => {
      blackboardWorkspaceRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    }, 0);
  }, []);

  const togglePendingFavoriteTag = useCallback((tagId: number) => {
    setPendingFavoriteTagIds((current) =>
      current.includes(tagId) ? current.filter((id) => id !== tagId) : [...current, tagId],
    );
  }, []);

  const openFavoriteDialog = useCallback((item: ClipboardItem) => {
    setPendingFavoriteItem(item);
    setPendingFavoriteTagIds([]);
    setQuickTagName("");
    setQuickTagPrompt(null);
    setFavoriteDialogMessage(null);
  }, []);

  const closeFavoriteDialog = useCallback(() => {
    setPendingFavoriteItem(null);
    setPendingFavoriteTagIds([]);
    setQuickTagName("");
    setQuickTagPrompt(null);
    setFavoriteDialogMessage(null);
  }, []);

  const findExistingFavoriteTag = useCallback((name: string) => {
    const normalizedName = name.trim().toLocaleLowerCase();
    return tags.find((tag) => tag.name.toLocaleLowerCase() === normalizedName);
  }, [tags]);

  const getOrCreateFavoriteTag = useCallback(async (name: string) => {
    const normalizedName = name.trim();
    const existingTag = findExistingFavoriteTag(normalizedName);

    if (existingTag) {
      return { tag: existingTag, reused: true };
    }

    const tag = await createFavoriteTag(normalizedName);
    return { tag, reused: false };
  }, [findExistingFavoriteTag]);

  const addQuickTagToPendingFavorite = useCallback(async () => {
    const normalizedName = quickTagName.trim();

    if (!normalizedName) {
      setFavoriteDialogMessage("请输入标签名，或直接选择已有标签。");
      return;
    }

    const { tag, reused } = await getOrCreateFavoriteTag(normalizedName);
    const nextTags = await listFavoriteTags();
    setTags(nextTags);
    setPendingFavoriteTagIds((current) => (
      current.includes(tag.id) ? current : [...current, tag.id]
    ));
    setQuickTagName("");
    setQuickTagPrompt(null);
    setFavoriteDialogMessage(reused ? `标签“${tag.name}”已存在，已为你选中。` : null);
  }, [getOrCreateFavoriteTag, quickTagName]);

  const savePendingFavorite = useCallback(async (tagIds: number[]) => {
    if (!pendingFavoriteItem) {
      return;
    }

    await createFavoriteFromHistory(pendingFavoriteItem.id, uniqueTagIds(tagIds));
    closeFavoriteDialog();
    setFavoriteSearch("");
    setSelectedTagId(null);
    await showAllFavorites();
    setActiveTab("favorites");
  }, [closeFavoriteDialog, pendingFavoriteItem, showAllFavorites]);

  const createQuickTagAndSavePendingFavorite = useCallback(async () => {
    const normalizedName = quickTagName.trim();

    if (!normalizedName) {
      setFavoriteDialogMessage("请输入标签名，或点击不加标签收藏。");
      return;
    }

    const { tag } = await getOrCreateFavoriteTag(normalizedName);
    const nextTags = await listFavoriteTags();
    setTags(nextTags);
    await savePendingFavorite([...pendingFavoriteTagIds, tag.id]);
  }, [getOrCreateFavoriteTag, pendingFavoriteTagIds, quickTagName, savePendingFavorite]);

  const useExistingQuickTagAndSavePendingFavorite = useCallback(async () => {
    if (quickTagPrompt?.mode !== "existing") {
      return;
    }

    await savePendingFavorite([...pendingFavoriteTagIds, quickTagPrompt.tag.id]);
  }, [pendingFavoriteTagIds, quickTagPrompt, savePendingFavorite]);

  const saveSelectedTagFavorite = useCallback(async () => {
    if (pendingFavoriteTagIds.length === 0) {
      setFavoriteDialogMessage("请选择至少一个标签，或点击“不加标签收藏”。");
      return;
    }

    await savePendingFavorite(pendingFavoriteTagIds);
  }, [pendingFavoriteTagIds, savePendingFavorite]);

  const savePendingFavoriteWithPrompt = useCallback(async () => {
    const normalizedName = quickTagName.trim();

    if (normalizedName) {
      const existingTag = findExistingFavoriteTag(normalizedName);
      setQuickTagPrompt(existingTag
        ? { mode: "existing", tag: existingTag, name: normalizedName }
        : { mode: "new", name: normalizedName });
      setFavoriteDialogMessage(null);
      return;
    }

    await saveSelectedTagFavorite();
  }, [findExistingFavoriteTag, quickTagName, saveSelectedTagFavorite]);

  const startEditingFavorite = useCallback((favorite: FavoriteItem) => {
    setEditingFavoriteId(favorite.id);
    setEditingFavoriteContent(favorite.content);
    setEditingFavoriteTagIds(selectedTagIds(favorite.tags));
  }, []);

  const cancelEditingFavorite = useCallback(() => {
    setEditingFavoriteId(null);
    setEditingFavoriteContent("");
    setEditingFavoriteTagIds([]);
  }, []);

  const saveBlackboardWorkspace = useCallback(async () => {
    setIsSavingBlackboardWorkspace(true);

    try {
      const workspace = await saveTodayBlackboardWorkspace(blackboardWorkspace);
      setBlackboardWorkspace(workspace.content);
      setSavedBlackboardWorkspace(workspace.content);
      setBlackboardWorkspaceDate(workspace.boardDate);
      setStatus("小黑板工作区已保存");
    } finally {
      setIsSavingBlackboardWorkspace(false);
    }
  }, [blackboardWorkspace]);

  const sendTextToBlackboardStream = useCallback(async (content: string | null | undefined, source: "history" | "favorite") => {
    recordDiagnostic("send-to-blackboard-start", source);

    if (!content?.trim()) {
      recordDiagnostic("send-to-blackboard-empty", source);
      setError("没有可送入小黑板的文字内容");
      return;
    }

    try {
      await addTodayBlackboardStreamItem(content, source);
      await refreshBlackboardStream();
      recordDiagnostic("send-to-blackboard-success", source);
      setStatus("已送到小黑板今日检测");
    } catch (unknownError) {
      recordDiagnostic("send-to-blackboard-error", unknownError instanceof Error ? unknownError.message : String(unknownError));
      throw unknownError;
    }
  }, [recordDiagnostic, refreshBlackboardStream]);

  const removeBlackboardStreamItem = useCallback(async (id: number) => {
    recordDiagnostic("blackboard-stream-remove", String(id));
    await removeTodayBlackboardStreamItem(id);
    await refreshBlackboardStream();
  }, [recordDiagnostic, refreshBlackboardStream]);

  const clearBlackboardWorkspace = useCallback(async () => {
    const workspace = await clearTodayBlackboardWorkspace();
    setBlackboardWorkspace(workspace.content);
    setSavedBlackboardWorkspace(workspace.content);
    setBlackboardWorkspaceDate(workspace.boardDate);
    setIsClearBlackboardWorkspaceConfirmVisible(false);
  }, []);

  return (
    <main className="app-shell">
      <header className="app-header">
        <div>
          <p className="eyebrow">ClipPilot V0.3</p>
          <h1>剪贴板效率台</h1>
        </div>
      </header>

      <div className="sticky-top-bar">
        <div className="top-action-row">
          <button
            className={isContinuousCopy ? "primary-button" : "ghost-button"}
            type="button"
            onClick={() => void toggleContinuousCopy()}
          >
            {isContinuousCopy ? "连续复制：开" : "连续复制：关"}
          </button>
          <button className="ghost-button" type="button" onClick={() => void refreshAll()}>
            刷新
          </button>
          {activeTab === "history" ? (
            <button className="ghost-button" type="button" onClick={scrollHistoryToTop}>
              回到顶部
            </button>
          ) : null}
          <button className="ghost-button" type="button" onClick={() => setIsSettingsDrawerOpen(true)}>
            设置
          </button>
        </div>

        <nav className="tab-bar" aria-label="功能分区">
          <button
            aria-label="历史，Ctrl+1"
            className={activeTab === "history" ? "tab-button tab-button--active" : "tab-button"}
            title="Ctrl+1"
            type="button"
            onClick={() => setActiveTab("history")}
          >
            <span>历史</span>
            <kbd>Ctrl+1</kbd>
          </button>
          <button
            aria-label="常用，Ctrl+2"
            className={activeTab === "favorites" ? "tab-button tab-button--active" : "tab-button"}
            title="Ctrl+2"
            type="button"
            onClick={() => setActiveTab("favorites")}
          >
            <span>常用</span>
            <kbd>Ctrl+2</kbd>
          </button>
          <button
            aria-label="小黑板，Ctrl+3"
            className={activeTab === "blackboard" ? "tab-button tab-button--active" : "tab-button"}
            title="Ctrl+3"
            type="button"
            onClick={() => setActiveTab("blackboard")}
          >
            <span>小黑板</span>
            <kbd>Ctrl+3</kbd>
          </button>
        </nav>
      </div>

      {isContinuousCopy ? (
        <div className="status-message">连续复制已开启：窗口会置顶，复制后不会自动隐藏。</div>
      ) : null}
      {status ? <div className="status-message">{status}</div> : null}
      {error ? <div className="status-message status-message--error">{error}</div> : null}
      {isLoading ? <div className="status-message">正在加载…</div> : null}

      {isSettingsDrawerOpen ? (
        <aside className="settings-drawer" aria-label="系统设置">
          <div className="settings-drawer__header">
            <div>
              <strong>系统设置</strong>
              <span>放置低频配置，不打断主流程。</span>
            </div>
            <button className="ghost-button" type="button" onClick={closeSettingsDrawer}>
              关闭
            </button>
          </div>

          <section className="settings-panel" aria-label="历史记录设置">
            <label className="settings-field">
              <span>最大保存数量</span>
              <input
                inputMode="numeric"
                min={MIN_HISTORY_ITEMS}
                max={MAX_HISTORY_ITEMS}
                type="number"
                value={maxHistoryDraft}
                onChange={(event) => {
                  setMaxHistoryDraft(event.target.value);
                  setMaxHistoryConfirm(null);
                }}
              />
              <small>范围：{MIN_HISTORY_ITEMS}–{MAX_HISTORY_ITEMS}</small>
            </label>
            <label className="settings-field settings-field--toggle">
              <span className="settings-field__label">
                <input
                  className="settings-toggle"
                  type="checkbox"
                  checked={startOnBootDraft}
                  onChange={(event) => setStartOnBootDraft(event.target.checked)}
                />
                <span>开机自动启动</span>
              </span>
              <small>启用后，Windows 登录当前用户时自动启动 ClipPilot。</small>
              <small>当前已保存：{config?.startOnBoot ? "已开启" : "已关闭"}</small>
            </label>
            <label className="settings-field">
              <span>呼出窗口快捷键</span>
              <input
                className={isCapturingShortcut ? "shortcut-capture-input shortcut-capture-input--active" : "shortcut-capture-input"}
                type="text"
                value={shortcutDraft}
                readOnly
                onFocus={beginShortcutCapture}
                onClick={beginShortcutCapture}
                onBlur={() => setIsCapturingShortcut(false)}
                onKeyDown={captureShowWindowShortcut}
                aria-label="呼出窗口快捷键录入"
                placeholder="点击后按下组合键"
              />
              <small className={"shortcut-validation shortcut-validation--" + shortcutValidation.status} aria-live="polite">
                {shortcutValidation.message}
              </small>
              <small>当前已保存：{config?.showWindowShortcut ?? "加载中"}</small>
            </label>
            <div className="inline-actions">
              <button className="ghost-button" type="button" disabled={isSavingConfig || !config} onClick={() => void saveMaxHistoryItems()}>
                {isSavingConfig ? "保存中…" : "保存设置"}
              </button>
              <button className="ghost-button" type="button" disabled={isSavingConfig || !config || shortcutValidation.status !== "available"} onClick={() => void saveShowWindowShortcut()}>
                {isSavingConfig ? "保存中…" : "保存快捷键"}
              </button>
            </div>
            <div className="inline-actions">
              <button className="ghost-button" type="button" onClick={() => void runAction(async () => { await clearClipboardItems(); await refreshHistory(); }, "历史已清空")}>
                清空历史
              </button>
              <button className="ghost-button" type="button" onClick={() => void runAction(copyDiagnostics)}>
                复制诊断信息
              </button>
            </div>
            {maxHistoryConfirm ? (
              <div className="inline-warning" role="alert">
                <strong>保存后会清理历史</strong>
                <span>
                  当前有 {maxHistoryConfirm.currentCount} 条历史，保存为 {maxHistoryConfirm.nextLimit} 后将删除最旧的{" "}
                  {maxHistoryConfirm.currentCount - maxHistoryConfirm.nextLimit} 条历史。
                </span>
                <div className="inline-actions">
                  <button
                    className="primary-button"
                    type="button"
                    disabled={isSavingConfig || !config}
                    onClick={() => void persistMaxHistoryItems(maxHistoryConfirm.nextLimit)}
                  >
                    确认保存并清理
                  </button>
                  <button className="ghost-button" type="button" onClick={() => setMaxHistoryConfirm(null)}>
                    取消
                  </button>
                </div>
              </div>
            ) : null}
          </section>
        </aside>
      ) : null}
      {activeTab === "history" ? (
        <>
          <section className="search-panel" aria-label="搜索剪贴板历史">
            <input value={historySearch} onChange={(event) => setHistorySearch(event.target.value)} placeholder="搜索文字记录" />
          </section>

          <section className="history-list" aria-label="剪贴板历史列表">
            {items.length === 0 && !isLoading ? (
              <div className="empty-state">
                <strong>暂无剪贴板记录</strong>
                <span>复制文字或图片后，将在这里显示历史记录。</span>
              </div>
            ) : (
              items.map((item) => (
                <ClipboardHistoryItem
                  item={item}
                  key={item.id}
                  onCopy={(id) => void runAction(async () => { recordDiagnostic("history-copy", String(id)); await copyClipboardItem(id); })}
                  onDelete={(id) => void runAction(async () => { await deleteClipboardItem(id); await refreshHistory(); }, "记录已删除")}
                  onFavorite={openFavoriteDialog}
                  onSendToBlackboard={(historyItem) => void runAction(async () => {
                    await sendTextToBlackboardStream(historyItem.content, "history");
                  })}
                />
              ))
            )}
          </section>

          {pendingFavoriteItem ? (
            <div className="dialog-backdrop" role="presentation" onClick={closeFavoriteDialog}>
              <section
                aria-label="收藏标签选择"
                aria-modal="true"
                className="dialog-panel"
                role="dialog"
                onClick={(event) => event.stopPropagation()}
              >
                <div className="panel-title">
                  <strong>收藏到常用</strong>
                  <span>可以选择已有标签、快速新建标签，或直接无标签收藏。</span>
                </div>
                <p className="dialog-preview">{pendingFavoriteItem.preview}</p>
                <TagCheckboxes options={tagOptions} selectedIds={pendingFavoriteTagIds} onToggle={togglePendingFavoriteTag} />
                <div className="inline-form">
                  <input
                    value={quickTagName}
                    onChange={(event) => {
                      setQuickTagName(event.target.value);
                      setQuickTagPrompt(null);
                      setFavoriteDialogMessage(null);
                    }}
                    placeholder="快速新建标签，例如：公司、邮箱"
                  />
                  <button
                    className="ghost-button"
                    type="button"
                    onClick={() => void runAction(addQuickTagToPendingFavorite, "标签已创建并选中")}
                  >
                    新建并选中
                  </button>
                </div>
                {favoriteDialogMessage ? (
                  <div className="inline-warning" role="alert">
                    <span>{favoriteDialogMessage}</span>
                  </div>
                ) : null}
                {quickTagPrompt ? (
                  <div className="inline-warning" role="alert">
                    {quickTagPrompt.mode === "existing" ? (
                      <>
                        <strong>标签已存在</strong>
                        <span>检测到标签“{quickTagPrompt.tag.name}”已存在，可以直接使用这个标签收藏。</span>
                      </>
                    ) : (
                      <>
                        <strong>快速新建标签还没有生效</strong>
                        <span>你输入了“{quickTagPrompt.name}”，但还没有点击“新建并选中”。请选择如何处理这个标签。</span>
                      </>
                    )}
                    <div className="inline-actions">
                      <button
                        className="primary-button"
                        type="button"
                        onClick={() => void runAction(
                          quickTagPrompt.mode === "existing"
                            ? useExistingQuickTagAndSavePendingFavorite
                            : createQuickTagAndSavePendingFavorite,
                          quickTagPrompt.mode === "existing" ? "已使用已有标签收藏" : "已新建标签并收藏",
                        )}
                      >
                        {quickTagPrompt.mode === "existing" ? "使用该标签收藏" : "新建标签并收藏"}
                      </button>
                      <button
                        className="ghost-button"
                        type="button"
                        onClick={() => void runAction(saveSelectedTagFavorite, "已加入常用")}
                      >
                        不使用这个标签
                      </button>
                    </div>
                  </div>
                ) : null}
                <div className="dialog-actions">
                  <button className="ghost-button" type="button" onClick={closeFavoriteDialog}>取消</button>
                  <button
                    className="ghost-button"
                    type="button"
                    onClick={() => void runAction(async () => { await savePendingFavorite([]); }, "已无标签收藏")}
                  >
                    不加标签收藏
                  </button>
                  <button
                    className="primary-button"
                    type="button"
                    onClick={() => void runAction(savePendingFavoriteWithPrompt, "已加入常用")}
                  >
                    保存收藏
                  </button>
                </div>
              </section>
            </div>
          ) : null}
        </>
      ) : null}

      {activeTab === "favorites" ? (
        <>
          <section className="control-panel" aria-label="标签管理">
            <div className="panel-title">
              <strong>预设标签</strong>
              <span>标签用于横向标记收藏，可多选；分类会作为独立功能单独实现。</span>
            </div>
            <div className="inline-form">
              <input value={newTagName} onChange={(event) => setNewTagName(event.target.value)} placeholder="例如：公司、邮箱、客户" />
              <button
                className="ghost-button"
                type="button"
                onClick={() =>
                  void runAction(async () => {
                    await createFavoriteTag(newTagName);
                    setNewTagName("");
                    await refreshFavorites();
                  }, "标签已添加")
                }
              >
                添加标签
              </button>
            </div>
            <div className="tag-row">
              {tags.length === 0 ? <span className="muted-text">暂无标签</span> : null}
              {tags.map((tag) => (
                <span className="tag-chip" key={tag.id}>
                  {tag.name}
                  <button type="button" onClick={() => {
                    const nextName = window.prompt("重命名标签", tag.name);
                    if (nextName) {
                      void runAction(async () => { await renameFavoriteTag(tag.id, nextName); await refreshFavorites(); }, "标签已重命名");
                    }
                  }}>
                    改
                  </button>
                  <button type="button" onClick={() => void runAction(async () => { await deleteFavoriteTag(tag.id); if (selectedTagId === tag.id) setSelectedTagId(null); await refreshFavorites(); }, "标签已删除")}>
                    ×
                  </button>
                </span>
              ))}
            </div>
          </section>

          <section className="search-panel" aria-label="搜索常用收藏">
            <input value={favoriteSearch} onChange={(event) => setFavoriteSearch(event.target.value)} placeholder="搜索常用文字" />
          </section>

          <section className="filter-panel" aria-label="常用标签筛选">
            <button className={selectedTagId === null ? "tag-filter tag-filter--active" : "tag-filter"} type="button" onClick={() => setSelectedTagId(null)}>
              全部
            </button>
            {tags.map((tag) => (
              <button className={selectedTagId === tag.id ? "tag-filter tag-filter--active" : "tag-filter"} key={tag.id} type="button" onClick={() => setSelectedTagId(tag.id)}>
                {tag.name}
              </button>
            ))}
          </section>

          <section className="control-panel" aria-label="新建常用收藏">
            <div className="panel-title">
              <strong>新建常用文字</strong>
              <span>也可以在历史记录中点击“收藏”。</span>
            </div>
            <textarea value={newFavoriteContent} onChange={(event) => setNewFavoriteContent(event.target.value)} placeholder="输入常用文字内容" />
            <TagCheckboxes options={tagOptions} selectedIds={favoriteTagDraft} onToggle={toggleTagDraft} />
            <button
              className="primary-button"
              type="button"
              onClick={() =>
                void runAction(async () => {
                  await createFavorite(newFavoriteContent, favoriteTagDraft);
                  setNewFavoriteContent("");
                  setFavoriteTagDraft([]);
                  setFavoriteSearch("");
                  setSelectedTagId(null);
                  await showAllFavorites();
                }, "常用文字已创建")
              }
            >
              保存到常用
            </button>
          </section>

          <section className="history-list" aria-label="常用收藏列表">
            {favorites.length === 0 ? (
              <div className="empty-state">
                <strong>暂无常用收藏</strong>
                <span>从文字历史收藏，或在这里手动创建。</span>
              </div>
            ) : (
              favorites.map((favorite) => (
                <article className="history-item" key={favorite.id}>
                  {editingFavoriteId === favorite.id ? (
                    <div className="edit-block">
                      <textarea value={editingFavoriteContent} onChange={(event) => setEditingFavoriteContent(event.target.value)} />
                      <TagCheckboxes options={tagOptions} selectedIds={editingFavoriteTagIds} onToggle={toggleEditingTag} />
                      <div className="history-item__actions">
                        <button className="ghost-button" type="button" onClick={cancelEditingFavorite}>取消</button>
                        <button className="primary-button" type="button" onClick={() => void runAction(async () => { await updateFavorite(favorite.id, editingFavoriteContent, editingFavoriteTagIds); cancelEditingFavorite(); await refreshFavorites(); }, "常用已更新")}>保存</button>
                      </div>
                    </div>
                  ) : (
                    <>
                      <div className="history-item__meta">
                        <span>常用文字</span>
                        <time>{new Date(favorite.updatedAt).toLocaleString()}</time>
                      </div>
                      <p>{favorite.preview}</p>
                      <div className="tag-row">
                        {favorite.tags.length === 0 ? <span className="muted-text">未设置标签</span> : null}
                        {favorite.tags.map((tag) => <span className="tag-pill" key={tag.id}>{tag.name}</span>)}
                      </div>
                      <div className="history-item__actions">
                        <button type="button" onClick={() => void runAction(async () => { recordDiagnostic("favorite-copy", String(favorite.id)); await copyFavorite(favorite.id); })}>复制</button>
                        <button type="button" onClick={() => void runAction(async () => { await sendTextToBlackboardStream(favorite.content, "favorite"); })}>送到小黑板</button>
                        <button type="button" onClick={() => startEditingFavorite(favorite)}>编辑</button>
                        <button type="button" onClick={() => void runAction(async () => { await deleteFavorite(favorite.id); await refreshFavorites(); }, "常用已删除")}>删除</button>
                      </div>
                    </>
                  )}
                </article>
              ))
            )}
          </section>
        </>
      ) : null}

      {activeTab === "blackboard" ? (
        <>
          <section ref={blackboardWorkspaceRef} className={isBlackboardWorkspaceFloating ? "blackboard-workspace blackboard-workspace--floating" : "blackboard-workspace"} aria-label="今日小黑板工作区">
            <div className="blackboard-workspace__header">
              <div className="panel-title">
                <strong>今日工作区</strong>
                <span>
                  {blackboardWorkspaceDate ? blackboardWorkspaceDate + " · " : ""}
                  可自由粘贴、修改、组合；切到小黑板后复制的文字会进入下方今日检测流。
                </span>
              </div>
              <button
                className={isBlackboardWorkspaceFloating ? "primary-button" : "ghost-button"}
                type="button"
                onClick={() => setIsBlackboardWorkspaceFloating((current) => !current)}
              >
                {isBlackboardWorkspaceFloating ? "收起悬浮" : "悬浮工作区"}
              </button>
            </div>
            <textarea
              className="blackboard-workspace__textarea"
              value={blackboardWorkspace}
              onChange={(event) => {
                setBlackboardWorkspace(event.target.value);
                setIsClearBlackboardWorkspaceConfirmVisible(false);
              }}
              onBlur={() => void runAction(saveBlackboardWorkspace)}
              placeholder="在这里粘贴、整理、改写今天临时要用的内容。"
            />
            <div className="inline-actions">
              <button className="primary-button" type="button" disabled={isSavingBlackboardWorkspace} onClick={() => void runAction(saveBlackboardWorkspace)}>
                {isSavingBlackboardWorkspace ? "保存中…" : "保存工作区"}
              </button>
              {isBlackboardWorkspaceFloating ? (
                <button className="ghost-button" type="button" onClick={showBlackboardWorkspaceInPage}>
                  回到工作区
                </button>
              ) : null}
              <button className="ghost-button" type="button" onClick={() => void runAction(copyTodayBlackboardWorkspace, "工作区已复制")}>
                复制工作区
              </button>
              <button className="ghost-button" type="button" onClick={() => setIsClearBlackboardWorkspaceConfirmVisible(true)}>
                清空工作区
              </button>
            </div>
            {isClearBlackboardWorkspaceConfirmVisible ? (
              <div className="inline-warning" role="alert">
                <strong>确认清空今日工作区？</strong>
                <span>只会清空上方工作区，不影响下方今日检测流、历史记录或常用收藏。</span>
                <div className="inline-actions">
                  <button className="primary-button" type="button" onClick={() => void runAction(clearBlackboardWorkspace, "工作区已清空")}>
                    确认清空
                  </button>
                  <button className="ghost-button" type="button" onClick={() => setIsClearBlackboardWorkspaceConfirmVisible(false)}>
                    取消
                  </button>
                </div>
              </div>
            ) : null}
          </section>

          <ErrorBoundary title="今日检测流临时出错" description="其他区域仍可继续使用。请复制错误信息发给 Codex，或重新加载界面。">
            <BlackboardStreamPanel
              items={blackboardStreamItems}
              isBlackboardCapture={isBlackboardCapture}
              onCopy={async (id) => {
                recordDiagnostic("blackboard-stream-copy", String(id));
                await copyTodayBlackboardStreamItem(id);
                await refreshBlackboardStream();
              }}
              onRemove={removeBlackboardStreamItem}
              onSearchChange={(query) => recordDiagnostic("blackboard-stream-search", query)}
            />
          </ErrorBoundary>
        </>
      ) : null}
    </main>
  );
}

function BlackboardStreamPanel({ items, isBlackboardCapture, onCopy, onRemove, onSearchChange }: BlackboardStreamPanelProps) {
  const [searchDraft, setSearchDraft] = useState("");
  const [searchQuery, setSearchQuery] = useState("");

  useEffect(() => {
    const timeoutId = window.setTimeout(() => {
      const nextQuery = safeSearchText(searchDraft);
      setSearchQuery(nextQuery);
      onSearchChange(nextQuery);
    }, 120);

    return () => window.clearTimeout(timeoutId);
  }, [onSearchChange, searchDraft]);

  const safeItems = useMemo(() => {
    return items.map((item, index) => normalizeBlackboardStreamItem(item, index));
  }, [items]);

  const filteredItems = useMemo(() => {
    const query = safeSearchText(searchQuery).trim().toLowerCase();

    if (!query) {
      return safeItems;
    }

    return safeItems.filter((item) => item.content.toLowerCase().includes(query) || item.preview.toLowerCase().includes(query));
  }, [safeItems, searchQuery]);

  return (
    <section className="control-panel" aria-label="今日检测流">
      <div className="panel-title">
        <strong>今日检测流</strong>
        <span>{isBlackboardCapture ? "检测中：复制文字会自动出现在这里。" : "未检测：切到小黑板会自动开启检测。"}</span>
      </div>
      <label className="field-label" htmlFor="blackboard-stream-search">
        搜索今日检测流
      </label>
      <input
        id="blackboard-stream-search"
        className="text-input"
        type="text"
        value={searchDraft}
        onChange={(event) => setSearchDraft(event.target.value)}
        placeholder="输入关键词筛选今日检测内容"
      />
      {safeItems.length === 0 ? (
        <div className="empty-state">
          <strong>暂无今日检测内容</strong>
          <span>切到小黑板后复制文字，或从历史/常用点击“送到小黑板”。</span>
        </div>
      ) : filteredItems.length === 0 ? (
        <div className="empty-state">
          <strong>没有匹配的检测内容</strong>
          <span>换一个关键词，或清空搜索查看全部今日检测流。</span>
        </div>
      ) : (
        <div className="history-list">
          {filteredItems.map((item) => (
            <article className="history-item" key={item.key}>
              <div className="history-item__meta">
                <span>今日检测 · {blackboardStreamSourceLabel(item.source)}</span>
                <time>{item.updatedAtLabel}</time>
              </div>
              <p>{item.preview}</p>
              <div className="history-item__actions">
                <button type="button" onClick={() => void onCopy(item.id)}>复制</button>
                <button type="button" onClick={() => void onRemove(item.id)}>移除</button>
              </div>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
interface TagCheckboxesProps {
  options: Array<{ label: string; value: number }>;
  selectedIds: number[];
  onToggle: (id: number) => void;
}

function TagCheckboxes({ options, selectedIds, onToggle }: TagCheckboxesProps) {
  if (options.length === 0) {
    return <span className="muted-text">暂无预设标签，可先添加标签。</span>;
  }

  return (
    <div className="tag-checkboxes">
      {options.map((option) => (
        <label key={option.value}>
          <input checked={selectedIds.includes(option.value)} type="checkbox" onChange={() => onToggle(option.value)} />
          {option.label}
        </label>
      ))}
    </div>
  );
}
