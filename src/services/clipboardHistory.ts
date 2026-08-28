import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useState } from "react";

import {
  clearClipboardItems,
  copyClipboardItem,
  deleteClipboardItem,
  getAppConfig,
  listClipboardItems,
  updateAppConfig,
} from "./clipboardApi";
import type { AppConfig, ClipboardItem } from "../types/clipboard";

const HISTORY_CHANGED_EVENT = "clipboard-history-changed";

export function useClipboardHistory() {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [search, setSearch] = useState("");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [maxHistoryDraft, setMaxHistoryDraft] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [isSavingConfig, setIsSavingConfig] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setIsLoading(true);
    setError(null);

    try {
      const nextItems = await listClipboardItems({ query: search });
      setItems(nextItems);
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    } finally {
      setIsLoading(false);
    }
  }, [search]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    let cancelled = false;

    void getAppConfig()
      .then((nextConfig) => {
        if (cancelled) {
          return;
        }

        setConfig(nextConfig);
        setMaxHistoryDraft(String(nextConfig.maxHistoryItems));
      })
      .catch((unknownError) => {
        if (cancelled) {
          return;
        }

        setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
      });

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void listen(HISTORY_CHANGED_EVENT, () => {
      void refresh();
    }).then((nextUnlisten) => {
      unlisten = nextUnlisten;
    });

    return () => {
      unlisten?.();
    };
  }, [refresh]);

  const copyItem = useCallback(async (id: number) => {
    setError(null);

    try {
      await copyClipboardItem(id);
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    }
  }, []);

  const removeItem = useCallback(
    async (id: number) => {
      await deleteClipboardItem(id);
      await refresh();
    },
    [refresh],
  );

  const clearItems = useCallback(async () => {
    await clearClipboardItems();
    await refresh();
  }, [refresh]);

  const saveMaxHistoryItems = useCallback(async () => {
    const parsedValue = Number.parseInt(maxHistoryDraft, 10);

    if (!Number.isFinite(parsedValue) || parsedValue <= 0) {
      setError("最大保存数量必须是正整数");
      return;
    }

    if (!config) {
      setError("配置尚未加载完成");
      return;
    }

    setIsSavingConfig(true);
    setError(null);

    try {
      const nextConfig = await updateAppConfig({
        ...config,
        maxHistoryItems: parsedValue,
      });
      setConfig(nextConfig);
      setMaxHistoryDraft(String(nextConfig.maxHistoryItems));
      await refresh();
    } catch (unknownError) {
      setError(unknownError instanceof Error ? unknownError.message : String(unknownError));
    } finally {
      setIsSavingConfig(false);
    }
  }, [config, maxHistoryDraft, refresh]);

  return useMemo(
    () => ({
      items,
      search,
      setSearch,
      config,
      maxHistoryDraft,
      setMaxHistoryDraft,
      isLoading,
      isSavingConfig,
      error,
      refresh,
      copyItem,
      removeItem,
      clearItems,
      saveMaxHistoryItems,
    }),
    [
      items,
      search,
      config,
      maxHistoryDraft,
      isLoading,
      isSavingConfig,
      error,
      refresh,
      copyItem,
      removeItem,
      clearItems,
      saveMaxHistoryItems,
    ],
  );
}
