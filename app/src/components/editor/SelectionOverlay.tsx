import type { MouseEvent } from "react";
import type { AnnotationItem } from "../../types/snapclip";
import { getBounds, getHandles, type HandleId } from "../../utils/annotations";

const TOOLS_WITHOUT_OUTLINE = ["line", "arrow", "magnify"];

interface SelectionOverlayProps {
  item: AnnotationItem;
  zoom: number;
  onStartResize: (handle: HandleId, e: MouseEvent) => void;
}

export function SelectionOverlay({ item, zoom, onStartResize }: SelectionOverlayProps) {
  const bounds = getBounds(item);

  return (
    <>
      {!TOOLS_WITHOUT_OUTLINE.includes(item.tool) && (
        <div
          data-testid="selection-outline"
          className="absolute z-10 border border-dashed border-[#E2E8F0]/80 pointer-events-none"
          style={{
            left: bounds.left * zoom,
            top: bounds.top * zoom,
            width: (bounds.right - bounds.left) * zoom,
            height: (bounds.bottom - bounds.top) * zoom,
          }}
        />
      )}
      {getHandles(item).map((handle) => (
        <div
          key={handle.id}
          data-testid={`resize-${handle.id}`}
          onMouseDown={(e) => {
            if (e.button !== 0) return;
            e.stopPropagation();
            e.preventDefault();
            onStartResize(handle.id, e);
          }}
          className="absolute z-10 w-3 h-3 -ml-1.5 -mt-1.5 rounded-full bg-[#E2E8F0] border-2 border-[#0B0B0D] shadow-md"
          style={{ left: handle.x * zoom, top: handle.y * zoom, cursor: handle.cursor }}
        />
      ))}
    </>
  );
}
