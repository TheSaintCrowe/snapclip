import { useEffect, useRef, useState } from "react";
import { Pipette } from "lucide-react";
import { ANNOTATION_COLORS } from "../types/snapclip";
import {
  addRecentColor,
  hexToHsv,
  hsvToHex,
  loadRecentColors,
  parseHex,
  type Hsv,
} from "../utils/color";

interface ColorPickerProps {
  color: string;
  onChange: (hex: string) => void;
  onPickFromImage: () => void;
}

const isPreset = (hex: string) => ANNOTATION_COLORS.some((c) => c.hex === hex);

function Swatch({
  hex,
  label,
  active,
  onClick,
  testId,
}: {
  hex: string;
  label: string;
  active: boolean;
  onClick: () => void;
  testId?: string;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      data-testid={testId}
      onClick={onClick}
      className={`w-4 h-4 shrink-0 rounded-full border transition-transform ${
        active ? "scale-125 border-white ring-2 ring-[#E2E8F0]/40" : "border-[#383842] hover:scale-110"
      }`}
      style={{ backgroundColor: hex }}
    />
  );
}

export function ColorPicker({ color, onChange, onPickFromImage }: ColorPickerProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      setOpen(false);
    };
    window.addEventListener("mousedown", onDown, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [open]);

  return (
    <div ref={rootRef} className="relative flex items-center gap-1.5">
      {ANNOTATION_COLORS.map((c) => (
        <Swatch
          key={c.hex}
          hex={c.hex}
          label={c.label}
          active={color === c.hex}
          onClick={() => onChange(c.hex)}
        />
      ))}
      <button
        type="button"
        data-testid="btn-any-color"
        title="Any color"
        aria-label="Any color"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={`w-[18px] h-[18px] shrink-0 rounded-full p-[3px] transition-transform ${
          isPreset(color) ? "hover:scale-110" : "scale-110 ring-2 ring-[#E2E8F0]/40"
        }`}
        style={{ background: "conic-gradient(#f43, #fd0, #3c5, #0cf, #46f, #f3c, #f43)" }}
      >
        <span
          className="block w-full h-full rounded-full border border-[#0B0B0D]"
          style={{ backgroundColor: color }}
        />
      </button>
      {open && (
        <ColorPanel
          color={color}
          onChange={onChange}
          onPickFromImage={() => {
            setOpen(false);
            onPickFromImage();
          }}
        />
      )}
    </div>
  );
}

function ColorPanel({ color, onChange, onPickFromImage }: ColorPickerProps) {
  const [hsv, setHsv] = useState<Hsv>(() => hexToHsv(color));
  const [text, setText] = useState(color);
  const [recent, setRecent] = useState(loadRecentColors);
  const areaRef = useRef<HTMLDivElement | null>(null);
  const latest = useRef(color);
  latest.current = color;

  useEffect(() => {
    setText(color);
    setHsv((old) => (hsvToHex(old) === color ? old : hexToHsv(color)));
  }, [color]);

  const first = useRef(color);
  useEffect(
    () => () => {
      if (latest.current !== first.current && !isPreset(latest.current)) addRecentColor(latest.current);
    },
    []
  );

  const apply = (next: Hsv) => {
    setHsv(next);
    onChange(hsvToHex(next));
  };

  const pickInArea = (e: React.PointerEvent) => {
    const box = areaRef.current?.getBoundingClientRect();
    if (!box) return;
    const at = (v: number) => Math.max(0, Math.min(1, v));
    apply({
      h: hsv.h,
      s: at((e.clientX - box.left) / box.width),
      v: 1 - at((e.clientY - box.top) / box.height),
    });
  };

  return (
    <div
      data-testid="color-panel"
      data-closes-with-esc
      className="absolute top-8 left-0 z-50 w-[224px] p-3 rounded-xl bg-[#121215] border border-[#2C2C36] shadow-2xl space-y-2.5"
    >
      <div
        ref={areaRef}
        data-testid="color-area"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          pickInArea(e);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) pickInArea(e);
        }}
        className="relative h-[120px] rounded-lg cursor-crosshair touch-none"
        style={{
          background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl(${hsv.h} 100% 50%))`,
        }}
      >
        <span
          className="absolute w-3.5 h-3.5 -ml-[7px] -mt-[7px] rounded-full border-2 border-white shadow-[0_0_0_1px_rgba(0,0,0,0.6)] pointer-events-none"
          style={{ left: `${hsv.s * 100}%`, top: `${(1 - hsv.v) * 100}%`, backgroundColor: color }}
        />
      </div>
      <input
        type="range"
        min={0}
        max={359}
        aria-label="Hue"
        data-testid="color-hue"
        value={Math.round(hsv.h)}
        onChange={(e) => apply({ ...hsv, h: Number(e.target.value) })}
        className="hue-slider w-full"
      />
      <div className="flex items-center gap-2">
        <input
          type="text"
          aria-label="Color code"
          data-testid="color-hex"
          spellCheck={false}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            const hex = parseHex(e.target.value);
            if (hex && e.target.value.replace("#", "").length === 6) onChange(hex);
          }}
          onBlur={() => {
            const hex = parseHex(text);
            if (hex) onChange(hex);
            else setText(color);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
          className="w-[86px] h-7 px-2 rounded-md bg-[#0B0B0D] border border-[#2A2A32] text-[12px] font-mono text-[#F2F3F5] focus:outline-none focus:border-[#E2E8F0]"
        />
        <button
          type="button"
          data-testid="btn-pick-from-image"
          onClick={onPickFromImage}
          title="Use a color from the screenshot"
          className="flex-1 h-7 rounded-md bg-[#1B1B22] hover:bg-[#262630] border border-[#2C2C36] text-[11px] font-medium text-[#E2E8F0] flex items-center justify-center gap-1.5"
        >
          <Pipette className="w-3 h-3" />
          <span>From image</span>
        </button>
      </div>
      {recent.length > 0 && (
        <div className="flex items-center gap-2" data-testid="recent-colors">
          <span className="text-[10.5px] text-[#7A7F8A]">Recent</span>
          {recent.map((hex, i) => (
            <Swatch
              key={hex}
              hex={hex}
              label={hex}
              active={hex === color}
              testId={`recent-color-${i}`}
              onClick={() => {
                onChange(hex);
                setRecent(loadRecentColors());
              }}
            />
          ))}
        </div>
      )}
    </div>
  );
}
