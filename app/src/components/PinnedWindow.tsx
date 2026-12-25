import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { closePinWindow, getPinnedCapture } from "../api/bridge";
import type { PinnedCapturePayload } from "../types/snapclip";

export function PinnedWindow() {
  const [payload, setPayload] = useState<PinnedCapturePayload | null>(null);
  const [opacityPct, setOpacityPct] = useState(100);
  const [showOpacityPill, setShowOpacityPill] = useState(false);
  const pillTimeoutRef = useRef<number | null>(null);

  const pinId =
    typeof window !== "undefined"
      ? new URLSearchParams(window.location.search).get("id") ?? ""
      : "";

  useEffect(() => {
    if (!pinId) return;
    getPinnedCapture(pinId)
      .then((data) => {
        if (data) setPayload(data);
      })
      .catch(() => {});
  }, [pinId]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && pinId) {
        e.preventDefault();
        void closePinWindow(pinId);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [pinId]);

  const handleWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 5 : -5;
    setOpacityPct((prev) => Math.max(30, Math.min(100, prev + delta)));
    setShowOpacityPill(true);
    if (pillTimeoutRef.current) {
      window.clearTimeout(pillTimeoutRef.current);
    }
    pillTimeoutRef.current = window.setTimeout(() => {
      setShowOpacityPill(false);
    }, 900);
  };

  return (
    <div
      data-testid="pinned-window"
      data-tauri-drag-region
      onWheel={handleWheel}
      style={{ opacity: opacityPct / 100 }}
      className="group relative w-screen h-screen bg-[#08080A] border border-[#28282F] overflow-hidden select-none cursor-grab active:cursor-grabbing flex items-center justify-center"
    >
      {payload?.dataUrl ? (
        <img
          src={payload.dataUrl}
          alt={payload.name}
          draggable={false}
          data-tauri-drag-region
          className="w-full h-full object-contain pointer-events-none"
        />
      ) : (
        <span className="text-[11px] text-[#7A7F8A]">Pinned capture</span>
      )}

      <button
        type="button"
        data-testid="btn-close-pin"
        onClick={(e) => {
          e.stopPropagation();
          if (pinId) void closePinWindow(pinId);
        }}
        title="Close pin (Esc)"
        aria-label="Close pin"
        className="opacity-0 group-hover:opacity-100 transition-opacity absolute top-2 right-2 w-6 h-6 rounded-md bg-[#121215]/90 hover:bg-[#DC2626] border border-[#2E2E38] text-[#E2E8F0] hover:text-white flex items-center justify-center shadow-md"
      >
        <X className="w-3.5 h-3.5" />
      </button>

      {showOpacityPill && (
        <div
          data-testid="pin-opacity-pill"
          className="pointer-events-none absolute bottom-2.5 left-1/2 -translate-x-1/2 px-2.5 py-1 rounded-full bg-[#121215]/92 border border-[#2D2D37] text-[11px] font-mono font-medium text-[#E2E8F0] shadow-lg tabular-nums"
        >
          {opacityPct}%
        </div>
      )}
    </div>
  );
}
