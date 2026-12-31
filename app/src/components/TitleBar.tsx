import { History, Minus, Settings, Square, X } from "lucide-react";
import { minimizeWindow, toggleMaximizeWindow } from "../api/bridge";

interface TitleBarProps {
  titleText: string;
  historyCount: number;
  historyOpen: boolean;
  settingsOpen: boolean;
  onToggleHistory: () => void;
  onToggleSettings: () => void;
  onClose: () => void;
}

export function TitleBar({
  titleText,
  historyCount,
  historyOpen,
  settingsOpen,
  onToggleHistory,
  onToggleSettings,
  onClose,
}: TitleBarProps) {
  return (
    <header
      data-testid="window-strip"
      className="h-8 shrink-0 bg-[#0B0B0D] border-b border-[#1E1E24] flex items-center justify-between pl-3 pr-1 select-none"
    >
      <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region>
        <img src="./snapclip.png" alt="" draggable={false} width={18} height={18} className="shrink-0" />
        <span
          className="text-[12px] font-medium text-[#D4D6DC] truncate tracking-[-0.01em]"
          data-tauri-drag-region
        >
          {titleText}
        </span>
      </div>

      <div className="flex-1 self-stretch min-w-4" data-tauri-drag-region aria-hidden="true" />

      <div className="flex items-center gap-0.5">
        <button
          type="button"
          onClick={onToggleHistory}
          data-testid="btn-history-drawer"
          title="Capture History (Ctrl+H)"
          className={`relative h-6 px-2 rounded flex items-center gap-1.5 text-[11px] transition-colors ${
            historyOpen
              ? "bg-[#22222A] text-[#F2F3F5]"
              : "text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#191920]"
          }`}
        >
          <History className="w-3.5 h-3.5" />
          {historyCount > 0 && (
            <span
              data-testid="history-count-badge"
              className="min-w-[16px] h-4 px-1 rounded-full bg-[#E2E8F0] text-[#0B0B0D] text-[10px] font-semibold flex items-center justify-center tabular-nums"
            >
              {historyCount}
            </span>
          )}
        </button>

        <button
          type="button"
          onClick={onToggleSettings}
          data-testid="btn-settings"
          title="Settings (Ctrl+,)"
          className={`h-6 w-7 rounded flex items-center justify-center transition-colors ${
            settingsOpen
              ? "bg-[#E2E8F0] text-[#0B0B0D]"
              : "text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#191920]"
          }`}
        >
          <Settings className="w-3.5 h-3.5" />
        </button>

        <div className="w-px h-3.5 bg-[#23232B] mx-1" />

        <button
          type="button"
          onClick={() => void minimizeWindow()}
          title="Minimize"
          aria-label="Minimize"
          className="h-6 w-7 rounded flex items-center justify-center text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#191920] transition-colors"
        >
          <Minus className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => void toggleMaximizeWindow()}
          title="Maximize"
          aria-label="Maximize"
          className="h-6 w-7 rounded flex items-center justify-center text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#191920] transition-colors"
        >
          <Square className="w-3 h-3" />
        </button>
        <button
          type="button"
          onClick={onClose}
          title="Hide to background"
          aria-label="Hide to background"
          className="h-6 w-7 rounded flex items-center justify-center text-[#8E939E] hover:text-white hover:bg-[#DC2626] transition-colors"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </header>
  );
}
