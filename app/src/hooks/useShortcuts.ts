import { useEffect } from "react";
import type { AnnotationTool } from "../types/snapclip";
import { isTyping } from "../utils/annotations";

const TOOL_KEYS: Record<string, AnnotationTool> = {
  v: "select",
  a: "arrow",
  l: "line",
  r: "rect",
  e: "ellipse",
  p: "pen",
  h: "highlight",
  b: "blur",
  f: "spotlight",
  n: "step",
  t: "text",
  m: "magnify",
  c: "crop",
};

interface ShortcutActions {
  editing: boolean;
  onEscape: () => void;
  onToggleHistory: () => void;
  onToggleSettings: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onCopy: () => void;
  onSave: () => void;
  onPickTool: (tool: AnnotationTool) => void;
}

export function useShortcuts(actions: ShortcutActions) {
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (isTyping(e.target) || document.querySelector("[data-blocks-shortcuts]")) return;
      if (e.key === "Escape") {
        actions.onEscape();
        return;
      }

      const key = e.key.toLowerCase();
      if (!e.ctrlKey && !e.metaKey) {
        const tool = TOOL_KEYS[key];
        if (tool && !e.altKey && actions.editing) actions.onPickTool(tool);
        return;
      }

      const withCtrl: Record<string, () => void> = {
        h: actions.onToggleHistory,
        ",": actions.onToggleSettings,
      };
      if (actions.editing) {
        withCtrl.z = e.shiftKey ? actions.onRedo : actions.onUndo;
        withCtrl.y = actions.onRedo;
        withCtrl.c = actions.onCopy;
        withCtrl.s = actions.onSave;
      }
      const run = withCtrl[key];
      if (run) {
        e.preventDefault();
        run();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [actions]);
}
