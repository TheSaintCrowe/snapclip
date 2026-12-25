import { ArrowLeft, Check, Copy, type LucideIcon } from "lucide-react";
import type { ActiveCapture } from "../types/snapclip";

export interface ViewerAction {
  id: string;
  label: string;
  icon: LucideIcon;
  run: () => void;
}

export function ViewerBar({
  capture,
  actions,
  copiedFlash,
  onBack,
  onCopy,
}: {
  capture: ActiveCapture;
  actions: ViewerAction[];
  copiedFlash: boolean;
  onBack: () => void;
  onCopy: () => void;
}) {
  const kind = capture.kind === "mp4" ? "video" : "gif";
  return (
    <div className="shrink-0 px-4 py-3 bg-[#111114] border-t border-[#222229] flex items-center gap-2">
      <button
        type="button"
        data-testid={`btn-${kind}-back`}
        onClick={onBack}
        className="h-8 px-2.5 rounded-lg bg-[#16161B] hover:bg-[#1E1E26] border border-[#282832] text-[12px] text-[#D4D6DC] flex items-center gap-1.5 transition-colors"
      >
        <ArrowLeft className="w-3.5 h-3.5" />
        <span>Back</span>
      </button>
      <span className="flex-1 text-[11.5px] text-[#8E939E] tabular-nums truncate">
        {capture.width} × {capture.height} ·{" "}
        {capture.byteSize < 1e6
          ? `${Math.ceil(capture.byteSize / 1000)} KB`
          : `${(capture.byteSize / 1e6).toFixed(1)} MB`}
      </span>
      {actions.map(({ id, label, icon: Icon, run }) => (
        <button
          key={id}
          type="button"
          data-testid={`btn-${kind}-${id}`}
          onClick={run}
          className="h-8 px-2.5 rounded-lg bg-[#16161B] hover:bg-[#1E1E26] border border-[#282832] text-[12px] text-[#E2E8F0] flex items-center gap-1.5 transition-colors"
        >
          <Icon className="w-3.5 h-3.5" />
          <span>{label}</span>
        </button>
      ))}
      <button
        type="button"
        data-testid={`btn-${kind}-copy`}
        onClick={onCopy}
        className="h-8 px-3 rounded-lg bg-[#E2E8F0] hover:bg-white text-[12px] font-semibold text-[#0B0B0D] flex items-center gap-1.5 transition-colors"
      >
        {copiedFlash ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
        <span>{copiedFlash ? "Copied" : "Copy"}</span>
      </button>
    </div>
  );
}
