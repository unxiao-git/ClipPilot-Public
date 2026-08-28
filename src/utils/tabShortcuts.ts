export type AppTab = "history" | "favorites" | "blackboard";

type ShortcutEvent = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey" | "repeat">;

const TAB_SHORTCUTS: Record<string, AppTab> = {
  "1": "history",
  "2": "favorites",
  "3": "blackboard",
};

export function getTabFromShortcut(event: ShortcutEvent, isEditableTarget: boolean): AppTab | null {
  if (isEditableTarget || event.repeat || event.altKey || event.shiftKey || (!event.ctrlKey && !event.metaKey)) {
    return null;
  }

  return TAB_SHORTCUTS[event.key] ?? null;
}
