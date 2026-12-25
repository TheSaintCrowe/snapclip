import type { CSSProperties, MouseEvent } from "react";
import { Check, X } from "lucide-react";
import type { CropBox } from "../../types/snapclip";
import type { CropHandle } from "../../utils/editorDrag";

const CURSORS: Record<CropHandle, string> = {
  nw: "nwse-resize",
  n: "ns-resize",
  ne: "nesw-resize",
  e: "ew-resize",
  se: "nwse-resize",
  s: "ns-resize",
  sw: "nesw-resize",
  w: "ew-resize",
};

const HANDLES: { handle: CropHandle; style: CSSProperties }[] = [
  { handle: "nw", style: { left: -5, top: -5 } },
  { handle: "n", style: { left: "50%", top: -5, transform: "translateX(-50%)" } },
  { handle: "ne", style: { right: -5, top: -5 } },
  { handle: "e", style: { right: -5, top: "50%", transform: "translateY(-50%)" } },
  { handle: "se", style: { right: -5, bottom: -5 } },
  { handle: "s", style: { left: "50%", bottom: -5, transform: "translateX(-50%)" } },
  { handle: "sw", style: { left: -5, bottom: -5 } },
  { handle: "w", style: { left: -5, top: "50%", transform: "translateY(-50%)" } },
];

const BUTTONS_WIDTH = 196;
const BUTTONS_HEIGHT = 34;

interface CropOverlayProps {
  crop: CropBox;
  zoom: number;
  stageWidth: number;
  stageHeight: number;
  showButtons: boolean;
  onStartMove: (e: MouseEvent) => void;
  onStartResize: (handle: CropHandle, e: MouseEvent) => void;
  onApply: () => void;
  onCancel: () => void;
}

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

function placeButtons(box: Box, stageWidth: number, stageHeight: number) {
  const below = box.top + box.height + 10;
  const inside = below + BUTTONS_HEIGHT > stageHeight - 6;
  const top = inside ? Math.max(6, box.top + box.height - BUTTONS_HEIGHT - 8) : below;
  const left = Math.max(6, Math.min(stageWidth - BUTTONS_WIDTH - 6, box.left + box.width - BUTTONS_WIDTH));
  return { left, top, inside };
}

export function CropOverlay({
  crop,
  zoom,
  stageWidth,
  stageHeight,
  showButtons,
  onStartMove,
  onStartResize,
  onApply,
  onCancel,
}: CropOverlayProps) {
  const box = {
    left: Math.round(crop.x * zoom),
    top: Math.round(crop.y * zoom),
    width: Math.max(4, Math.round(crop.width * zoom)),
    height: Math.max(4, Math.round(crop.height * zoom)),
  };
  const buttons = placeButtons(box, stageWidth, stageHeight);

  return (
    <>
      <div
        data-testid="crop-box-overlay"
        onMouseDown={onStartMove}
        onDoubleClick={(e) => {
          e.stopPropagation();
          onApply();
        }}
        title="Drag to reposition · Double-click or Enter to Apply"
        className="absolute z-10 cursor-move select-none"
        style={{
          left: box.left,
          top: box.top,
          width: box.width,
          height: box.height,
        }}
      >
        {HANDLES.map(({ handle, style }) => (
          <div
            key={handle}
            data-testid={`crop-handle-${handle}`}
            onMouseDown={(e) => onStartResize(handle, e)}
            className="absolute w-2.5 h-2.5 rounded-[2px] bg-[#E2E8F0] border border-[#0B0B0D] shadow-md hover:scale-125 transition-transform"
            style={{ ...style, cursor: CURSORS[handle] }}
          />
        ))}
      </div>

      {showButtons && (
        <div
          data-testid="crop-floating-pill"
          data-flipped-inside={buttons.inside ? "true" : "false"}
          onMouseDown={(e) => e.stopPropagation()}
          className="absolute z-20 flex items-center gap-1.5 px-2 py-1 rounded-full bg-[#121215]/95 backdrop-blur-md border border-[#32323E] shadow-[0_10px_28px_rgba(0,0,0,0.7)] whitespace-nowrap"
          style={{
            left: buttons.left,
            top: buttons.top,
          }}
        >
          <button
            type="button"
            data-testid="btn-crop-apply-floating"
            onClick={onApply}
            title="Apply Crop (Enter)"
            className="h-6 px-2.5 rounded-full bg-[#E2E8F0] hover:bg-white text-[#0B0B0D] text-[11px] font-semibold flex items-center gap-1 transition-colors"
          >
            <Check className="w-3 h-3 stroke-[2.5]" />
            <span>Apply Crop</span>
            <span className="text-[9.5px] opacity-65 font-mono ml-0.5">↵</span>
          </button>
          <button
            type="button"
            data-testid="btn-crop-cancel-floating"
            onClick={onCancel}
            title="Cancel Crop (Esc)"
            className="h-6 px-2 rounded-full text-[11px] text-[#9A9FA9] hover:text-[#F2F3F5] hover:bg-[#23232C] flex items-center gap-1 transition-colors"
          >
            <X className="w-3 h-3" />
            <span>Cancel</span>
          </button>
        </div>
      )}
    </>
  );
}
