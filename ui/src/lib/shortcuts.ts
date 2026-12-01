import { useEffect } from "react";
import { useNavigate } from "react-router-dom";

/** A global navigation shortcut. */
export interface Shortcut {
  /** The key combination shown to the user, for example `Alt+H`. */
  keys: string;
  /** The combination's final key in lowercase. */
  key: string;
  /** The destination path. */
  path: string;
  /** The locale key of the destination name. */
  labelKey: string;
}

/** The shortcuts the shell handles: primary destinations and creation. */
export const SHORTCUTS: readonly Shortcut[] = [
  { keys: "Alt+H", key: "h", path: "/", labelKey: "shortcuts.home" },
  { keys: "Alt+T", key: "t", path: "/transactions", labelKey: "shortcuts.transactions" },
  { keys: "Alt+R", key: "r", path: "/reports", labelKey: "shortcuts.reports" },
  { keys: "Alt+S", key: "s", path: "/settings", labelKey: "shortcuts.settings" },
  { keys: "Alt+N", key: "n", path: "/transactions/new", labelKey: "shortcuts.newTransaction" },
];

type ShortcutEvent = Pick<KeyboardEvent, "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "key">;

/**
 * Returns the destination for a keyboard event, when it is a navigation
 * shortcut.
 *
 * Only `Alt` plus the shortcut letter is accepted, so the combination works
 * without competing with `Ctrl` or `Meta` browser commands.
 */
export function shortcutPath(event: ShortcutEvent): string | null {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
    return null;
  }
  const key = event.key.toLowerCase();
  return SHORTCUTS.find((shortcut) => shortcut.key === key)?.path ?? null;
}

/** Returns whether typing in the element should keep its keys. */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  const tag = target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  // jsdom does not implement the `isContentEditable` property, so the
  // attribute is checked as well.
  const editable = target.getAttribute("contenteditable");
  return target.isContentEditable === true || editable === "" || editable === "true";
}

/** Handles the global navigation shortcuts for the application shell. */
export function useGlobalShortcuts(): void {
  const navigate = useNavigate();
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const path = shortcutPath(event);
      if (path === null || isTypingTarget(event.target)) {
        return;
      }
      event.preventDefault();
      void navigate(path);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);
}
