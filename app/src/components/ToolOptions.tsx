import { Bold, Focus, Pencil, Trash2 } from "lucide-react";
import {
  STROKE_WEIGHTS,
  type AnnotationItem,
  type AnnotationTool,
  type RedactionMode,
  type StrokeWeight,
  type TextStyle,
} from "../types/snapclip";
import { TEXT_FONTS, TEXT_MAX_SIZE, TEXT_MIN_SIZE } from "../utils/annotations";
import { BLUR_MAX_STRENGTH, BLUR_MIN_STRENGTH } from "../utils/redaction";
import { ColorPicker } from "./ColorPicker";

export interface DrawStyle {
  color: string;
  strokeWidth: StrokeWeight;
  redactionMode: RedactionMode;
  blurStrength: number;
  fontFamily: string;
  fontSize: number;
  bold: boolean;
  textStyle: TextStyle;
  zoom: number;
}

interface ToolOptionsProps {
  tool: AnnotationTool;
  selected: AnnotationItem | null;
  style: DrawStyle;
  hasAnnotations: boolean;
  onChange: (patch: Partial<DrawStyle>) => void;
  onPickFromImage: () => void;
  onEditText: () => void;
  onDelete: () => void;
  onClearAll: () => void;
}

const WITH_STROKE = ["arrow", "line", "rect", "ellipse", "pen", "step", "magnify"];
const TEXT_STYLES: { id: TextStyle; label: string }[] = [
  { id: "box", label: "Box" },
  { id: "outline", label: "Outline" },
  { id: "plain", label: "Plain" },
];

const Divider = () => <div className="w-px h-4 shrink-0 bg-[#27272A]" />;

function Choice<T extends string | number>({
  options,
  value,
  onPick,
  testId,
}: {
  options: { id: T; label: string }[];
  value: T | null;
  onPick: (id: T) => void;
  testId: string;
}) {
  return (
    <div className="flex items-center bg-[#0B0B0D] rounded-full p-0.5 border border-[#24242C]">
      {options.map((o) => (
        <button
          key={o.id}
          type="button"
          data-testid={`${testId}-${o.id}`}
          aria-pressed={value === o.id}
          onClick={() => onPick(o.id)}
          className={`px-2.5 py-0.5 rounded-full text-[11px] font-medium transition-colors ${
            value === o.id ? "bg-[#E2E8F0] text-[#0B0B0D]" : "text-[#9498A0] hover:text-[#F2F3F5]"
          }`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

function Slider({
  label,
  min,
  max,
  value,
  onSlide,
  testId,
}: {
  label: string;
  min: number;
  max: number;
  value: number;
  onSlide: (v: number) => void;
  testId: string;
}) {
  return (
    <label className="flex items-center gap-2 text-[11px] text-[#9498A0]">
      <span>{label}</span>
      <input
        type="range"
        data-testid={`${testId}-slider`}
        min={min}
        max={max}
        value={value}
        onChange={(e) => onSlide(Number(e.target.value))}
        className="w-20 accent-[#E2E8F0] cursor-pointer"
      />
      <span
        data-testid={`${testId}-value`}
        className="w-8 text-right text-[#E2E8F0] font-mono tabular-nums"
      >
        {value}
      </span>
    </label>
  );
}

export function ToolOptions({
  tool,
  selected,
  style,
  hasAnnotations,
  onChange,
  onPickFromImage,
  onEditText,
  onDelete,
  onClearAll,
}: ToolOptionsProps) {
  const kind = tool === "select" ? selected?.tool : tool;
  const hasColor = kind && !["blur", "spotlight", "crop"].includes(kind);

  return (
    <div className="flex items-center gap-3 whitespace-nowrap">
      {hasColor && (
        <ColorPicker
          color={style.color}
          onChange={(color) => onChange({ color })}
          onPickFromImage={onPickFromImage}
        />
      )}

      {kind && WITH_STROKE.includes(kind) && (
        <>
          <Divider />
          <div className="flex items-center gap-1">
            {STROKE_WEIGHTS.map((sw) => (
              <button
                key={sw.value}
                type="button"
                data-testid={`stroke-${sw.value}`}
                onClick={() => onChange({ strokeWidth: sw.value })}
                className={`h-6 w-6 rounded-full text-[11px] font-semibold transition-colors ${
                  style.strokeWidth === sw.value
                    ? "bg-[#E2E8F0] text-[#0B0B0D]"
                    : "text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
                }`}
              >
                {sw.label}
              </button>
            ))}
          </div>
        </>
      )}

      {kind === "text" && (
        <>
          <Divider />
          <select
            data-testid="text-font"
            aria-label="Font"
            value={style.fontFamily}
            onChange={(e) => {
              onChange({ fontFamily: e.target.value });
              e.target.blur();
            }}
            className="h-6 px-1.5 rounded-md bg-[#0B0B0D] border border-[#24242C] text-[11px] text-[#E2E8F0] focus:outline-none cursor-pointer"
          >
            {TEXT_FONTS.map((f) => (
              <option key={f.family} value={f.family} style={{ fontFamily: f.family }}>
                {f.label}
              </option>
            ))}
          </select>
          <Slider
            label="Size"
            testId="text-size"
            min={TEXT_MIN_SIZE}
            max={TEXT_MAX_SIZE}
            value={style.fontSize}
            onSlide={(fontSize) => onChange({ fontSize })}
          />
          <button
            type="button"
            data-testid="text-bold"
            title="Bold"
            aria-label="Bold"
            aria-pressed={style.bold}
            onClick={() => onChange({ bold: !style.bold })}
            className={`h-6 w-6 shrink-0 rounded-md flex items-center justify-center transition-colors ${
              style.bold
                ? "bg-[#E2E8F0] text-[#0B0B0D]"
                : "text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
            }`}
          >
            <Bold className="w-3.5 h-3.5" />
          </button>
          <Choice
            options={TEXT_STYLES}
            value={style.textStyle}
            onPick={(textStyle) => onChange({ textStyle })}
            testId="text-style"
          />
        </>
      )}

      {kind === "magnify" && (
        <>
          <Divider />
          <Choice
            options={[2, 3, 4, 6].map((z) => ({ id: z, label: `${z}×` }))}
            value={Math.round(style.zoom * 10) / 10}
            onPick={(zoom) => onChange({ zoom })}
            testId="magnify-zoom"
          />
          {!selected && <span className="text-[11px] text-[#9498A0]">Drag over something small</span>}
        </>
      )}

      {kind === "blur" && (
        <>
          <Choice
            options={(["blur", "pixelate", "blackout"] as RedactionMode[]).map((id) => ({
              id,
              label: id[0].toUpperCase() + id.slice(1),
            }))}
            value={style.redactionMode}
            onPick={(redactionMode) => onChange({ redactionMode })}
            testId="redaction-mode"
          />
          <Divider />
          {style.redactionMode !== "blackout" ? (
            <Slider
              label="Strength"
              testId="blur-strength"
              min={BLUR_MIN_STRENGTH}
              max={BLUR_MAX_STRENGTH}
              value={style.blurStrength}
              onSlide={(blurStrength) => onChange({ blurStrength })}
            />
          ) : (
            <span className="text-[11px] font-mono text-[#7E8490] px-1">Solid #08080A</span>
          )}
        </>
      )}

      {kind === "spotlight" && (
        <div className="flex items-center gap-2 text-[11px] text-[#9498A0] px-1">
          <Focus className="w-3.5 h-3.5 text-[#E2E8F0]" />
          <span>{selected ? "Spotlight" : "Drag to spotlight a region · dims outside area"}</span>
        </div>
      )}

      {tool === "select" && selected && (
        <>
          <Divider />
          {selected.tool === "text" && (
            <button
              type="button"
              data-testid="btn-edit-text"
              onClick={onEditText}
              className="h-6 px-2.5 rounded-full bg-[#1E1E25] hover:bg-[#2A2A34] text-[11px] font-medium text-[#E2E8F0] flex items-center gap-1.5"
            >
              <Pencil className="w-3 h-3" />
              <span>Edit</span>
            </button>
          )}
          <button
            type="button"
            data-testid="btn-delete-selected"
            title="Delete (Del)"
            aria-label="Delete"
            onClick={onDelete}
            className="h-6 w-7 shrink-0 rounded-full bg-[#2A171A] text-[#FCA5A5] hover:bg-[#3B1E22] flex items-center justify-center"
          >
            <Trash2 className="w-3 h-3" />
          </button>
        </>
      )}

      {tool === "select" && !selected && (
        <div className="flex items-center gap-2 text-[11px] text-[#9498A0]">
          <span>
            {hasAnnotations ? "Click something you drew to change it" : "Nothing drawn yet"}
          </span>
          {hasAnnotations && (
            <button
              type="button"
              onClick={onClearAll}
              className="h-6 px-2 rounded-full hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
            >
              Clear All
            </button>
          )}
        </div>
      )}
    </div>
  );
}
