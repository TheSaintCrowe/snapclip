import { useState } from "react";
import { Camera, ChevronDown } from "lucide-react";
import type { CaptureActionMode } from "../../types/snapclip";

const MODES: { mode: CaptureActionMode; label: string }[] = [
  { mode: "region", label: "Region Snip" },
  { mode: "window", label: "Window Snip" },
  { mode: "monitor", label: "Full Screen" },
];

interface NewCaptureMenuProps {
  onNewCapture: (mode: CaptureActionMode) => void;
  onOpenFilePicker: () => void;
}

export function NewCaptureMenu({ onNewCapture, onOpenFilePicker }: NewCaptureMenuProps) {
  const [open, setOpen] = useState(false);

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        data-testid="btn-new-capture"
        className="h-8 px-3 rounded-lg bg-[#1A1A20] hover:bg-[#23232B] border border-[#2C2C35] text-[12px] font-medium text-[#E2E8F0] flex items-center gap-1.5 transition-colors"
      >
        <Camera className="w-3.5 h-3.5" />
        <span>New Capture</span>
        <ChevronDown className="w-3.5 h-3.5 text-[#8E939E]" />
      </button>
      {open && (
        <div
          data-testid="new-capture-menu"
          className="absolute left-0 bottom-10 z-30 w-44 rounded-xl bg-[#151519] border border-[#2A2A32] shadow-2xl py-1"
        >
          {MODES.map((entry) => (
            <button
              key={entry.mode}
              type="button"
              data-testid={`new-capture-${entry.mode}`}
              onClick={() => {
                setOpen(false);
                onNewCapture(entry.mode);
              }}
              className="w-full px-3 py-1.5 text-left text-[12px] text-[#D4D6DC] hover:bg-[#22222A] hover:text-white transition-colors"
            >
              {entry.label}
            </button>
          ))}
          <div className="my-1 h-px bg-[#24242C]" />
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              onOpenFilePicker();
            }}
            className="w-full px-3 py-1.5 text-left text-[12px] text-[#9498A0] hover:bg-[#22222A] hover:text-white transition-colors"
          >
            Open Image...
          </button>
        </div>
      )}
    </div>
  );
}
