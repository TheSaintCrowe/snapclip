import { useCallback, useEffect, useRef, useState } from "react";
import { Download, Pin, X } from "lucide-react";
import {
  createPinWindow,
  dismissCaptureToast,
  getPendingToastCapture,
  onNativeEvent,
  openCaptureInEditor,
  saveCaptureFromToast,
} from "../api/bridge";
import type { ToastCapturePayload } from "../types/snapclip";

const AUTO_DISMISS_MS = 6000;

export function CaptureToast() {
  const [payload, setPayload] = useState<ToastCapturePayload | null>(null);
  const [hovered, setHovered] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const [actionState, setActionState] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shownIdRef = useRef<string | null>(null);
  const [barScale, setBarScale] = useState<number>(1);
  const [barDurationMs, setBarDurationMs] = useState<number>(0);

  const remainingMsRef = useRef<number>(AUTO_DISMISS_MS);
  const startedAtRef = useRef<number>(0);
  const timeoutRef = useRef<number | null>(null);

  const clearDismissTimeout = useCallback(() => {
    if (timeoutRef.current !== null) {
      window.clearTimeout(timeoutRef.current);
      timeoutRef.current = null;
    }
  }, []);

  const resetTimer = useCallback(() => {
    clearDismissTimeout();
    setDismissed(false);
    setActionState(null);
    setSaving(false);
    setError(null);
    remainingMsRef.current = AUTO_DISMISS_MS;
    startedAtRef.current = Date.now();
    setBarDurationMs(0);
    setBarScale(1);
  }, [clearDismissTimeout]);

  const handleDismiss = useCallback(() => {
    clearDismissTimeout();
    setDismissed(true);
    setActionState("dismissed");
    void dismissCaptureToast();
    window.dispatchEvent(new CustomEvent("snapclip:toast-dismissed"));
  }, [clearDismissTimeout]);

  useEffect(() => {
    document.documentElement.style.background = "#111116";
    document.body.style.background = "#111116";
    document.body.style.margin = "0";
    document.body.style.overflow = "hidden";

    let active = true;
    const show = (next: ToastCapturePayload | null) => {
      if (!active || !next) return;
      shownIdRef.current = next.id;
      setPayload(next);
      resetTimer();
    };
    getPendingToastCapture().then(show).catch(() => {});

    const onTestToast = (e: Event) => {
      show((e as CustomEvent<ToastCapturePayload>).detail);
    };
    const onGlobalKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        handleDismiss();
      }
    };
    window.addEventListener("snapclip:test-toast", onTestToast);
    window.addEventListener("keydown", onGlobalKeyDown);

    const unlisten = onNativeEvent<ToastCapturePayload>("toast-capture-ready", show);

    return () => {
      active = false;
      clearDismissTimeout();
      window.removeEventListener("snapclip:test-toast", onTestToast);
      window.removeEventListener("keydown", onGlobalKeyDown);
      unlisten();
    };
  }, [resetTimer, handleDismiss, clearDismissTimeout]);

  useEffect(() => {
    clearDismissTimeout();
    if (!payload || dismissed) return;

    if (hovered || saving) {
      if (startedAtRef.current > 0) {
        const elapsed = Date.now() - startedAtRef.current;
        remainingMsRef.current = Math.max(150, remainingMsRef.current - elapsed);
        startedAtRef.current = 0;
      }
      setBarDurationMs(0);
      setBarScale(Math.max(0, Math.min(1, remainingMsRef.current / AUTO_DISMISS_MS)));
      return;
    }

    const ms = Math.max(100, remainingMsRef.current);
    startedAtRef.current = Date.now();
    const kick = window.setTimeout(() => {
      setBarDurationMs(ms);
      setBarScale(0);
    }, 16);
    timeoutRef.current = window.setTimeout(() => {
      handleDismiss();
    }, ms);

    return () => {
      window.clearTimeout(kick);
      clearDismissTimeout();
    };
  }, [payload, dismissed, hovered, saving, handleDismiss, clearDismissTimeout]);

  const showError = useCallback((id: string, message: string) => {
    if (shownIdRef.current !== id) return;
    remainingMsRef.current = AUTO_DISMISS_MS;
    setActionState("error");
    setError(message);
  }, []);

  const handleOpenEditor = useCallback(() => {
    if (!payload || saving) return;
    clearDismissTimeout();
    setActionState("opened");
    openCaptureInEditor(payload.id).catch(() => showError(payload.id, "Couldn't open the editor"));
    window.dispatchEvent(
      new CustomEvent("snapclip:toast-open-editor", { detail: payload })
    );
  }, [payload, saving, clearDismissTimeout, showError]);

  const handleSave = useCallback(
    async (e: React.MouseEvent) => {
      e.stopPropagation();
      if (!payload || saving) return;
      const id = payload.id;
      setError(null);
      setSaving(true);
      setActionState("saving");
      window.dispatchEvent(
        new CustomEvent("snapclip:toast-save", { detail: payload })
      );
      try {
        const savedTo = await saveCaptureFromToast(id);
        if (shownIdRef.current === id) setActionState(savedTo ? "saved" : null);
      } catch {
        showError(id, "Couldn't save the file");
      } finally {
        if (shownIdRef.current === id) setSaving(false);
      }
    },
    [payload, saving, showError]
  );

  const handlePin = useCallback(
    async (e: React.MouseEvent) => {
      e.stopPropagation();
      if (!payload || saving) return;
      const id = payload.id;
      setActionState("pinned");
      try {
        await createPinWindow({
          id,
          name: payload.filename,
          dataUrl: payload.previewDataUrl,
          width: payload.width,
          height: payload.height,
        });
        if (shownIdRef.current === id) handleDismiss();
      } catch {
        showError(id, "Couldn't pin the screenshot");
      }
    },
    [handleDismiss, payload, saving, showError]
  );

  const handleCloseClick = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      handleDismiss();
    },
    [handleDismiss]
  );

  return (
    <div
      data-testid="capture-toast-card"
      data-hovered={hovered ? "true" : "false"}
      data-action={actionState ?? ""}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onClick={handleOpenEditor}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          handleOpenEditor();
        } else if (e.key === "Escape") {
          handleDismiss();
        }
      }}
      className="w-[320px] h-[210px] rounded-[12px] bg-[#111116] border border-[#2D2E38] overflow-hidden flex flex-col select-none cursor-pointer shadow-2xl"
    >
      <div
        data-testid="capture-toast-thumb-area"
        className="flex-1 min-h-0 p-2 pb-1.5 bg-[#111116]"
      >
        <div className="w-full h-full rounded-[7px] bg-[#08080A] border border-[#1E1E24] overflow-hidden flex items-center justify-center">
          {payload?.previewDataUrl ? (
            <img
              src={payload.previewDataUrl}
              alt={payload.filename}
              data-testid="capture-toast-thumb"
              draggable={false}
              className="w-full h-full object-contain"
            />
          ) : (
            <span className="text-[11px] text-[#646874]">Waiting for capture…</span>
          )}
        </div>
      </div>

      <div
        data-testid="capture-toast-footer"
        className="h-[40px] shrink-0 px-3 bg-[#111116] border-t border-[#1E1E24] flex items-center justify-between gap-2"
      >
        <div className="flex items-center gap-2 min-w-0">
          <span
            className={`w-1.5 h-1.5 rounded-full shrink-0 ${error ? "bg-[#EF4444]" : "bg-[#10B981]"}`}
            aria-hidden="true"
          />
          <span
            data-testid="capture-toast-status"
            className="text-[11.5px] font-medium text-[#E2E8F0] truncate tracking-[-0.01em]"
          >
            {error ??
              `${payload?.copiedToClipboard === false ? "Saved" : "Copied"} · Click to ${
                payload?.kind === "gif" ? "open" : payload?.kind === "mp4" ? "watch" : "annotate"
              }`}
          </span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {payload?.kind !== "mp4" && (
            <button
              type="button"
              data-testid="btn-toast-pin"
              onClick={handlePin}
              title="Pin screenshot on top"
              aria-label="Pin screenshot on top"
              className="h-6 w-6 rounded-md bg-[#1B1B22] hover:bg-[#262630] border border-[#2C2C36] text-[#CBD5E1] hover:text-[#F2F3F5] flex items-center justify-center transition-colors"
            >
              <Pin className="w-3 h-3" />
            </button>
          )}
          <button
            type="button"
            data-testid="btn-toast-save"
            onClick={handleSave}
            title="Save capture"
            className="h-6 px-2 rounded-md bg-[#1B1B22] hover:bg-[#262630] border border-[#2C2C36] text-[11px] font-medium text-[#E2E8F0] flex items-center gap-1 transition-colors"
          >
            <Download className="w-3 h-3" />
            <span>Save</span>
          </button>
          <button
            type="button"
            data-testid="btn-toast-dismiss"
            onClick={handleCloseClick}
            title="Dismiss"
            aria-label="Dismiss"
            className="h-6 w-6 rounded-md text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#22222B] flex items-center justify-center transition-colors"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      <div className="h-[2px] w-full bg-[#1B1B22] shrink-0 overflow-hidden">
        <div
          data-testid="capture-toast-progress"
          className="h-full w-full bg-[#E2E8F0] origin-left"
          style={{
            transform: `scaleX(${barScale})`,
            transition: barDurationMs > 0 ? `transform ${barDurationMs}ms linear` : "none",
          }}
        />
      </div>
    </div>
  );
}
