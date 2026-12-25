import {
  ArrowUpRight,
  Circle,
  Crop,
  EyeOff,
  Focus,
  Hash,
  Highlighter,
  Minus,
  MousePointer2,
  Pencil,
  Redo2,
  Search,
  Square,
  Type,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import type { AnnotationTool } from "../../types/snapclip";

interface ToolEntry {
  id: AnnotationTool;
  label: string;
  keyHint: string;
  icon: LucideIcon;
}

const TOOL_GROUPS: ToolEntry[][] = [
  [{ id: "select", label: "Select", keyHint: "V", icon: MousePointer2 }],
  [
    { id: "arrow", label: "Arrow", keyHint: "A", icon: ArrowUpRight },
    { id: "line", label: "Line (Shift = 45°)", keyHint: "L", icon: Minus },
    { id: "rect", label: "Rectangle", keyHint: "R", icon: Square },
    { id: "ellipse", label: "Ellipse (Shift = Circle)", keyHint: "E", icon: Circle },
  ],
  [
    { id: "pen", label: "Freehand Pen", keyHint: "P", icon: Pencil },
    { id: "highlight", label: "Highlighter", keyHint: "H", icon: Highlighter },
  ],
  [
    { id: "blur", label: "Redact (Blur / Pixelate / Blackout)", keyHint: "B", icon: EyeOff },
    { id: "spotlight", label: "Spotlight Focus", keyHint: "F", icon: Focus },
  ],
  [
    { id: "step", label: "Step Counter", keyHint: "N", icon: Hash },
    { id: "text", label: "Text", keyHint: "T", icon: Type },
    { id: "magnify", label: "Magnifier Bubble", keyHint: "M", icon: Search },
    { id: "crop", label: "Crop", keyHint: "C", icon: Crop },
  ],
];

interface ToolRailProps {
  activeTool: AnnotationTool;
  canUndo: boolean;
  canRedo: boolean;
  onToolChange: (tool: AnnotationTool) => void;
  onUndo: () => void;
  onRedo: () => void;
}

export function ToolRail({ activeTool, canUndo, canRedo, onToolChange, onUndo, onRedo }: ToolRailProps) {
  return (
    <aside
      data-testid="left-tool-rail"
      className="fixed left-3.5 top-[calc(50%-9px)] -translate-y-1/2 z-20 w-[52px] py-1.5 px-1.5 rounded-xl bg-[#121215]/95 backdrop-blur-md border border-[#27272A] shadow-2xl flex flex-col items-center gap-[3px]"
    >
      {TOOL_GROUPS.map((group, index) => (
        <div key={index} className="flex flex-col items-center gap-[3px] w-full">
          {index > 0 && <div className="w-6 h-px bg-[#28282F] my-0.5" />}
          {group.map((t) => {
            const Icon = t.icon;
            const active = activeTool === t.id;
            return (
              <button
                key={t.id}
                type="button"
                data-testid={`tool-${t.id}`}
                onClick={() => onToolChange(t.id)}
                title={`${t.label} (${t.keyHint})`}
                className={`w-9 h-8 [@media(max-height:730px)]:h-[26px] rounded-lg flex items-center justify-center transition-colors ${
                  active
                    ? "bg-[#E2E8F0] text-[#0B0B0D] shadow-sm"
                    : "text-[#9A9FA9] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
                }`}
              >
                <Icon className="w-4 h-4" />
              </button>
            );
          })}
        </div>
      ))}

      <div className="w-6 h-px bg-[#28282F] my-0.5" />
      <button
        type="button"
        data-testid="btn-undo"
        onClick={onUndo}
        disabled={!canUndo}
        title="Undo (Ctrl+Z)"
        className="w-9 h-8 [@media(max-height:730px)]:h-[26px] rounded-lg flex items-center justify-center text-[#9A9FA9] hover:text-[#F2F3F5] hover:bg-[#1E1E25] disabled:opacity-30 disabled:pointer-events-none transition-colors"
      >
        <Undo2 className="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        data-testid="btn-redo"
        onClick={onRedo}
        disabled={!canRedo}
        title="Redo (Ctrl+Y)"
        className="w-9 h-8 [@media(max-height:730px)]:h-[26px] rounded-lg flex items-center justify-center text-[#9A9FA9] hover:text-[#F2F3F5] hover:bg-[#1E1E25] disabled:opacity-30 disabled:pointer-events-none transition-colors"
      >
        <Redo2 className="w-3.5 h-3.5" />
      </button>
    </aside>
  );
}
