import {
  Check,
  Copy,
  Download,
  Eraser,
  Maximize2,
  Pin,
  RotateCw,
  Trash2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type { ActiveCapture, CaptureActionMode, StudioFrameConfig } from "../../types/snapclip";
import { FrameMenu } from "./FrameMenu";
import { NewCaptureMenu } from "./NewCaptureMenu";

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 3;

interface EditorFooterProps {
  capture: ActiveCapture;
  zoom: number;
  frameConfig: StudioFrameConfig;
  pinned: boolean;
  copiedFlash: boolean;
  canClear: boolean;
  onZoomChange: (zoom: number) => void;
  onFitZoom: () => void;
  onRotate: () => void;
  onClearAll: () => void;
  onFrameConfigChange: (next: StudioFrameConfig) => void;
  onNewCapture: (mode: CaptureActionMode) => void;
  onOpenFilePicker: () => void;
  onTogglePin: () => void;
  onDelete: () => void;
  onSave: () => void;
  onCopy: () => void;
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function stepZoom(zoom: number, by: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round((zoom + by) * 20) / 20));
}

export function EditorFooter({
  capture,
  zoom,
  frameConfig,
  pinned,
  copiedFlash,
  canClear,
  onZoomChange,
  onFitZoom,
  onRotate,
  onClearAll,
  onFrameConfigChange,
  onNewCapture,
  onOpenFilePicker,
  onTogglePin,
  onDelete,
  onSave,
  onCopy,
}: EditorFooterProps) {
  return (
  <footer
    data-testid="bottom-action-bar"
    className="h-14 shrink-0 bg-[#121215] border-t border-[#27272A] px-4 flex items-center justify-between gap-4"
  >
    <div className="flex items-center gap-3 relative">
      <NewCaptureMenu onNewCapture={onNewCapture} onOpenFilePicker={onOpenFilePicker} />

      <span data-testid="capture-dimensions" className="text-[12px] text-[#8E939E] tabular-nums">
        {capture.width} × {capture.height} · {formatBytes(capture.byteSize)}
      </span>
    </div>

    <div className="flex items-center gap-1.5">
      <div className="flex items-center gap-1 bg-[#0D0D10] border border-[#24242C] rounded-lg px-1.5 py-1">
        <button
          type="button"
          data-testid="btn-zoom-out"
          onClick={() => onZoomChange(stepZoom(zoom, -0.15))}
          title="Zoom Out"
          className="w-6 h-6 rounded flex items-center justify-center text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
        >
          <ZoomOut className="w-3.5 h-3.5" />
        </button>
        <span data-testid="zoom-readout" className="w-11 text-center text-[11px] font-mono text-[#D4D6DC] tabular-nums">
          {Math.round(zoom * 100)}%
        </span>
        <button
          type="button"
          data-testid="btn-zoom-in"
          onClick={() => onZoomChange(stepZoom(zoom, 0.15))}
          title="Zoom In"
          className="w-6 h-6 rounded flex items-center justify-center text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
        >
          <ZoomIn className="w-3.5 h-3.5" />
        </button>
        <div className="w-px h-3.5 bg-[#24242C] mx-0.5" />
        <button
          type="button"
          data-testid="btn-zoom-fit"
          onClick={onFitZoom}
          title="Fit to Window"
          className="h-6 px-2 rounded text-[11px] font-medium text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25] flex items-center gap-1"
        >
          <Maximize2 className="w-3 h-3" />
          <span>Fit</span>
        </button>
      </div>

      <div className="flex items-center gap-1 bg-[#0D0D10] border border-[#24242C] rounded-lg px-1 py-1">
        <button
          type="button"
          data-testid="btn-rotate-90"
          onClick={onRotate}
          title="Rotate 90° Clockwise"
          className="w-6 h-6 rounded flex items-center justify-center text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25] transition-colors"
        >
          <RotateCw className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          data-testid="btn-clear-all"
          disabled={!canClear}
          onClick={onClearAll}
          title="Clear All Annotations"
          className="w-6 h-6 rounded flex items-center justify-center text-[#9498A0] hover:text-[#FCA5A5] hover:bg-[#2A171A] disabled:opacity-30 disabled:pointer-events-none transition-colors"
        >
          <Eraser className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <div className="relative flex items-center gap-2">
      <FrameMenu config={frameConfig} onChange={onFrameConfigChange} />

      <button
        type="button"
        onClick={onTogglePin}
        data-testid="btn-pin"
        title="Pin Screenshot Floating On Top"
        className={`h-8 px-2.5 rounded-lg border text-[12px] font-medium flex items-center gap-1.5 transition-colors ${
          pinned
            ? "bg-[#23252D] border-[#E2E8F0]/50 text-[#E2E8F0]"
            : "bg-transparent border-[#27272A] text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1A1A20]"
        }`}
      >
        <Pin className="w-3.5 h-3.5" />
        <span>Pin</span>
      </button>

      <button
        type="button"
        onClick={onDelete}
        data-testid="btn-delete"
        title="Discard / Close Capture"
        className="h-8 px-2.5 rounded-lg border border-[#27272A] text-[12px] font-medium text-[#9498A0] hover:text-[#FCA5A5] hover:border-[#7F1D1D] hover:bg-[#231215] flex items-center gap-1.5 transition-colors"
      >
        <Trash2 className="w-3.5 h-3.5" />
        <span>Delete</span>
      </button>

      <button
        type="button"
        onClick={onSave}
        data-testid="btn-save"
        title="Save PNG (Ctrl+S)"
        className="h-8 px-3.5 rounded-lg bg-[#1A1A20] hover:bg-[#24242C] border border-[#32323C] text-[12px] font-medium text-[#E2E8F0] flex items-center gap-1.5 transition-colors"
      >
        <Download className="w-3.5 h-3.5" />
        <span>Save</span>
      </button>

      <button
        type="button"
        onClick={onCopy}
        data-testid="btn-copy"
        title="Copy PNG to Clipboard (Ctrl+C)"
        className="h-8 px-4 rounded-lg bg-[#E2E8F0] hover:bg-white text-[#0B0B0D] text-[12px] font-semibold flex items-center gap-1.5 shadow-sm transition-colors"
      >
        {copiedFlash ? (
          <>
            <Check className="w-3.5 h-3.5 stroke-[2.5]" />
            <span>Copied</span>
          </>
        ) : (
          <>
            <Copy className="w-3.5 h-3.5" />
            <span>Copy</span>
          </>
        )}
      </button>
    </div>
  </footer>
  );
}
