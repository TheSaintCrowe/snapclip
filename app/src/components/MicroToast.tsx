import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Info, X } from "lucide-react";
import {
  dismissMicroToast,
  getPendingMicroToast,
  onNativeEvent,
} from "../api/bridge";
import type { MicroToastPayload } from "../types/snapclip";

const AUTO_DISMISS_MS = 4500;

interface MicroToastProps {
  previewPayload?: MicroToastPayload;
  staticPreview?: boolean;
}

export function MicroToastCard({
  payload,
  progressPct,
  onDismiss,
  onMouseEnter,
  onMouseLeave,
}: {
  payload: MicroToastPayload;
  progressPct: number;
  onDismiss: () => void;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
}) {
  return (
    <div
      data-testid={`micro-toast-${payload.mode}`}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className="w-[320px] h-[84px] rounded-xl bg-[#111116] border border-[#2D2E38] shadow-[0_14px_34px_rgba(0,0,0,0.65)] flex flex-col overflow-hidden select-none"
    >
      <div className="flex-1 px-3 py-2.5 flex items-center justify-between gap-2 min-h-0">
        {payload.mode === "color" && (
          <>
            <div className="flex items-center gap-2.5 min-w-0">
              <div
                data-testid="micro-toast-color-swatch"
                className="w-7 h-7 rounded-lg shrink-0 border border-white/15 shadow-inner"
                style={{ backgroundColor: payload.hex }}
              />
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span
                    data-testid="micro-toast-color-hex"
                    className="text-[13px] font-mono font-semibold text-[#F2F3F5] tracking-tight"
                  >
                    {payload.hex}
                  </span>
                  <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-[10px] font-semibold text-emerald-300">
                    <Check className="w-2.5 h-2.5 stroke-[2.5]" />
                    Copied
                  </span>
                </div>
                <div className="flex items-center gap-1 mt-1">
                  <span className="px-1.5 py-0.5 rounded bg-[#1A1A20] border border-[#2A2A34] text-[9.5px] font-mono tracking-tight text-[#A1A6B2] whitespace-nowrap">
                    {payload.rgb}
                  </span>
                  <span className="px-1.5 py-0.5 rounded bg-[#1A1A20] border border-[#2A2A34] text-[9.5px] font-mono tracking-tight text-[#8E939E] whitespace-nowrap">
                    {payload.hsl}
                  </span>
                </div>
              </div>
            </div>
          </>
        )}

        {payload.mode === "ocr" && (
          <div className="flex items-start gap-2.5 min-w-0 flex-1">
            <div className="w-6 h-6 rounded-md bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 flex items-center justify-center shrink-0 mt-0.5">
              <Check className="w-3.5 h-3.5 stroke-[2.5]" />
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-[12px] font-semibold text-[#F2F3F5] leading-tight">
                Copied text
              </p>
              <p
                data-testid="micro-toast-ocr-preview"
                className="text-[11px] text-[#9498A0] leading-[1.35] mt-0.5 line-clamp-2 break-words"
              >
                {payload.preview}
              </p>
            </div>
          </div>
        )}

        {payload.mode === "notice" && (
          <div className="flex items-center gap-2.5 min-w-0 flex-1">
            <div className="w-6 h-6 rounded-md bg-[#1C1C23] border border-[#2D2D37] text-[#E2E8F0] flex items-center justify-center shrink-0">
              <Info className="w-3.5 h-3.5" />
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-[12.5px] font-semibold text-[#F2F3F5] truncate">
                {payload.title}
              </p>
              {payload.subtitle && (
                <p className="text-[11px] text-[#8E939E] truncate mt-0.5">
                  {payload.subtitle}
                </p>
              )}
            </div>
          </div>
        )}

        <button
          type="button"
          onClick={onDismiss}
          title="Dismiss"
          aria-label="Dismiss"
          className="h-6 w-6 rounded-md text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#22222B] flex items-center justify-center shrink-0 transition-colors self-start"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      <div className="h-[2px] w-full bg-[#1B1B22] shrink-0 overflow-hidden">
        <div
          className="h-full bg-[#E2E8F0] transition-[width] duration-75 ease-linear"
          style={{ width: `${progressPct}%` }}
        />
      </div>
    </div>
  );
}

export function MicroToast({ previewPayload, staticPreview = false }: MicroToastProps) {
  const [payload, setPayload] = useState<MicroToastPayload | null>(previewPayload ?? null);
  const [hovered, setHovered] = useState(false);
  const [remainingMs, setRemainingMs] = useState(AUTO_DISMISS_MS);
  const hoveredRef = useRef(false);

  const resetTimer = useCallback(() => {
    setRemainingMs(AUTO_DISMISS_MS);
  }, []);

  useEffect(() => {
    if (previewPayload) {
      setPayload(previewPayload);
      return;
    }
    if (!staticPreview) {
      document.documentElement.style.background = "#111116";
      document.body.style.background = "#111116";
    }
    let active = true;
    getPendingMicroToast()
      .then((p) => {
        if (active && p) {
          setPayload(p);
          resetTimer();
        }
      })
      .catch(() => {});

    const unlisten = onNativeEvent<MicroToastPayload>("micro-toast-ready", (next) => {
      setPayload(next);
      resetTimer();
    });

    return () => {
      active = false;
      unlisten();
    };
  }, [previewPayload, resetTimer]);

  useEffect(() => {
    hoveredRef.current = hovered;
  }, [hovered]);

  useEffect(() => {
    if (staticPreview) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void dismissMicroToast();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [staticPreview]);

  useEffect(() => {
    if (staticPreview || !payload || hovered) return;
    const started = performance.now();
    const ms = Math.max(150, remainingMs);
    const timer = window.setTimeout(() => {
      void dismissMicroToast();
    }, ms);
    return () => {
      window.clearTimeout(timer);
      const elapsed = performance.now() - started;
      setRemainingMs((prev) => Math.max(150, prev - elapsed));
    };
  }, [payload, staticPreview, hovered]);

  if (!payload) return null;

  const progressPct = staticPreview
    ? 68
    : Math.max(0, Math.min(100, (remainingMs / AUTO_DISMISS_MS) * 100));

  return (
    <MicroToastCard
      payload={payload}
      progressPct={progressPct}
      onDismiss={() => void dismissMicroToast()}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    />
  );
}
