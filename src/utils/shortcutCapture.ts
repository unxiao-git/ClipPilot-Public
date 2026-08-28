type ShortcutCaptureEvent = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "repeat">;

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta", "OS"]);
const SPECIAL_KEYS: Record<string, string> = {
  " ": "Space",
  Spacebar: "Space",

  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
};

function normalizePrimaryKey(event: ShortcutCaptureEvent) {
  if (MODIFIER_KEYS.has(event.key)) {
    return null;
  }

  if (event.key.length === 1 && /[a-z0-9]/i.test(event.key)) {
    return event.key.toUpperCase();
  }

  if (/^F\d{1,2}$/i.test(event.key)) {
    return event.key.toUpperCase();
  }

  return SPECIAL_KEYS[event.key] ?? null;
}

export function captureShortcut(event: ShortcutCaptureEvent): string | null {
  if (event.repeat || (!event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey)) {
    return null;
  }

  const primaryKey = normalizePrimaryKey(event);

  if (!primaryKey || primaryKey.length === 0) {
    return null;
  }

  const modifiers = [
    event.ctrlKey ? "Ctrl" : null,
    event.altKey ? "Alt" : null,
    event.shiftKey ? "Shift" : null,
    event.metaKey ? "Super" : null,
  ].filter((modifier): modifier is string => modifier !== null);

  return [...modifiers, primaryKey].join("+");
}
