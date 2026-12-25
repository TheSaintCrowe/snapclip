import { useState } from "react";
import {
  AppWindow,
  ChevronDown,
  ChevronUp,
  Clock,
  Crop,
  ImagePlus,
  Monitor,
  Pipette,
  Power,
  ScanText,
  ScrollText,
  Video,
} from "lucide-react";
import { quitApp } from "../api/bridge";
import { HistoryThumb } from "./HistoryThumb";
import type {
  AppSettings,
  CaptureActionMode,
  HistoryItem,
  PowerToolMode,
} from "../types/snapclip";

interface CaptureLauncherProps {
  settings: AppSettings;
  delaySecs: number;
  historyItems: HistoryItem[];
  onDelayChange: (secs: number) => void;
  onCapture: (mode: CaptureActionMode) => void;
  onPowerTool: (tool: PowerToolMode) => void;
  onOpenFilePicker: () => void;
  onOpenHistoryItem: (item: HistoryItem) => void;
}

export function CaptureLauncher({
  settings,
  delaySecs,
  historyItems,
  onDelayChange,
  onCapture,
  onPowerTool,
  onOpenFilePicker,
  onOpenHistoryItem,
}: CaptureLauncherProps) {
  const [recentCollapsed, setRecentCollapsed] = useState(false);

  const regionHotkey = settings.replaceSnippingTool ? "Win+Shift+S" : settings.hotkeys.region;

  const cards: {
    mode: CaptureActionMode;
    title: string;
    subtitle: string;
    hotkey: string;
    primary?: boolean;
    icon: typeof Crop;
  }[] = [
    {
      mode: "region",
      title: "Region Snip",
      subtitle: "Drag to capture any area with crosshair precision",
      hotkey: regionHotkey,
      primary: true,
      icon: Crop,
    },
    {
      mode: "window",
      title: "Window Snip",
      subtitle: "Snap a single app window with clean edges",
      hotkey: settings.hotkeys.window,
      icon: AppWindow,
    },
    {
      mode: "monitor",
      title: "Full Screen",
      subtitle: "Capture the active display at native DPI",
      hotkey: settings.hotkeys.monitor,
      icon: Monitor,
    },
  ];

  const powerTools: {
    tool: PowerToolMode;
    label: string;
    hotkey: string;
    icon: typeof ScrollText;
  }[] = [
    {
      tool: "record",
      label: "Record Video",
      hotkey: settings.hotkeys.record,
      icon: Video,
    },
    {
      tool: "scroll",
      label: "Scroll Capture",
      hotkey: settings.hotkeys.scrollCapture,
      icon: ScrollText,
    },
    {
      tool: "ocr",
      label: "Copy Text (OCR)",
      hotkey: settings.hotkeys.ocr,
      icon: ScanText,
    },
    {
      tool: "eyedropper",
      label: "Pick Color",
      hotkey: settings.hotkeys.eyedropper,
      icon: Pipette,
    },
  ];

  return (
    <main
      data-testid="capture-launcher"
      className="flex-1 bg-[#08080A] flex flex-col items-center px-6 py-6 overflow-y-auto"
    >
      <div className="my-auto w-full max-w-[780px] flex flex-col items-center">
        <div className="flex items-center gap-2.5 mb-2">
          <div className="w-8 h-8 rounded-lg bg-[#121215] border border-[#27272A] flex items-center justify-center text-[#E2E8F0] shadow-inner">
            <img src="./snapclip.png" alt="" draggable={false} width={28} height={28} className="shrink-0" />
          </div>
          <h1 className="text-[20px] font-semibold text-[#F2F3F5] tracking-[-0.02em]">
            SnapClip
          </h1>
        </div>
        <p className="text-[13px] text-[#8E939E] mb-7 text-center">
          Select a capture mode to start, or bring an image straight into the editor.
        </p>

        <div className="w-full grid grid-cols-3 gap-3.5 mb-4">
          {cards.map((card) => {
            const Icon = card.icon;
            return (
              <button
                key={card.mode}
                type="button"
                data-testid={`capture-card-${card.mode}`}
                onClick={() => onCapture(card.mode)}
                className={`group relative flex flex-col text-left rounded-xl p-4 transition-all border focus:outline-none ${
                  card.primary
                    ? "bg-[#141519] border-[#E2E8F0]/45 hover:border-[#E2E8F0] shadow-[0_0_0_1px_rgba(226,232,240,0.08)]"
                    : "bg-[#121215] border-[#26262E] hover:border-[#3E3E4A] hover:bg-[#16161B]"
                }`}
              >
                <div className="flex items-start justify-between gap-2 mb-3">
                  <div
                    className={`w-9 h-9 rounded-lg flex items-center justify-center transition-colors ${
                      card.primary
                        ? "bg-[#E2E8F0] text-[#0B0B0D]"
                        : "bg-[#1B1B21] text-[#D4D6DC] group-hover:text-[#F2F3F5]"
                    }`}
                  >
                    <Icon className="w-4 h-4" />
                  </div>
                  <kbd
                    className={`px-2 py-0.5 rounded-md text-[11px] font-mono tracking-tight border ${
                      card.primary
                        ? "bg-[#E2E8F0]/12 border-[#E2E8F0]/30 text-[#E2E8F0]"
                        : "bg-[#0D0D10] border-[#27272F] text-[#9498A0]"
                    }`}
                  >
                    {card.hotkey}
                  </kbd>
                </div>
                <div className="flex items-center gap-2">
                  <span className="text-[14px] font-semibold text-[#F2F3F5]">
                    {card.title}
                  </span>
                </div>
                <p className="text-[12px] text-[#8A8F9A] mt-0.5 leading-snug">
                  {card.subtitle}
                </p>
              </button>
            );
          })}
        </div>

        <div
          data-testid="power-tools-strip"
          className="w-full flex flex-wrap items-center justify-between gap-2 px-2.5 py-2 rounded-xl bg-[#111114] border border-[#222229] mb-4"
        >
          <div className="flex flex-wrap items-center gap-1.5">
            {powerTools.map((pt) => {
              const Icon = pt.icon;
              return (
                <button
                  key={pt.tool}
                  type="button"
                  data-testid={`power-tool-${pt.tool}`}
                  onClick={() => onPowerTool(pt.tool)}
                  title={`${pt.label} (${pt.hotkey})`}
                  className="h-7 px-2 rounded-lg bg-[#16161B] hover:bg-[#1E1E26] border border-[#282832] hover:border-[#E2E8F0]/40 text-[11.5px] font-medium text-[#E2E8F0] flex items-center gap-1.5 transition-colors whitespace-nowrap"
                >
                  <Icon className="w-3.5 h-3.5 text-[#CBD5E1]" />
                  <span>{pt.label}</span>
                  <kbd className="px-1 py-0.5 rounded bg-[#0C0C0F] border border-[#25252E] text-[9.5px] font-mono text-[#8E939E]">
                    {pt.hotkey}
                  </kbd>
                </button>
              );
            })}
          </div>

          <div
            data-testid="delay-pill"
            className="inline-flex items-center gap-1 bg-[#0C0C0F] border border-[#25252E] rounded-full px-2.5 py-1"
          >
            <Clock className="w-3 h-3 text-[#8E939E]" />
            <span className="text-[11px] font-medium text-[#8E939E] mr-0.5">Delay</span>
            {[0, 3, 5].map((secs) => (
              <button
                key={secs}
                type="button"
                onClick={() => onDelayChange(secs)}
                className={`px-2 py-0.5 rounded-full text-[11px] font-medium tabular-nums transition-colors ${
                  delaySecs === secs
                    ? "bg-[#E2E8F0] text-[#0B0B0D]"
                    : "text-[#9498A0] hover:text-[#F2F3F5]"
                }`}
              >
                {secs}s
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center justify-center gap-3">
          <button
            type="button"
            onClick={onOpenFilePicker}
            data-testid="btn-open-image"
            className="inline-flex items-center gap-1.5 text-[12px] text-[#8E939E] hover:text-[#E2E8F0] transition-colors px-2 py-1"
          >
            <ImagePlus className="w-3.5 h-3.5" />
            <span>Drop an image or press Ctrl+V to annotate</span>
          </button>
          <span className="text-[#2E2E38] select-none">·</span>
          <button
            type="button"
            data-testid="btn-launcher-quit"
            onClick={() => void quitApp()}
            title="Quit SnapClip completely"
            className="inline-flex items-center gap-1 text-[11.5px] text-[#7A7F8A] hover:text-[#FCA5A5] transition-colors px-2 py-1 rounded-md hover:bg-[#1F1416]"
          >
            <Power className="w-3 h-3" />
            <span>Quit SnapClip</span>
          </button>
        </div>

        {historyItems.length > 0 && (
          <section
            data-testid="recent-strip"
            className="w-full mt-7 pt-5 border-t border-[#1E1E24]"
          >
            <button
              type="button"
              onClick={() => setRecentCollapsed((c) => !c)}
              className="w-full flex items-center justify-between text-[11px] font-medium uppercase tracking-wider text-[#8E939E] hover:text-[#E2E8F0] mb-3"
            >
              <span>Recent Captures ({historyItems.length})</span>
              {recentCollapsed ? (
                <ChevronDown className="w-3.5 h-3.5" />
              ) : (
                <ChevronUp className="w-3.5 h-3.5" />
              )}
            </button>
            {!recentCollapsed && (
              <div className="grid grid-cols-4 gap-2.5">
                {historyItems.slice(0, 4).map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onOpenHistoryItem(item)}
                    data-testid="recent-item"
                    className="group rounded-lg bg-[#121215] border border-[#26262E] hover:border-[#E2E8F0]/50 overflow-hidden text-left transition-colors"
                  >
                    <div className="h-20 bg-[#0C0C0F] flex items-center justify-center overflow-hidden">
                      <HistoryThumb item={item} />
                    </div>
                    <div className="px-2 py-1.5">
                      <p className="text-[11px] text-[#D4D6DC] truncate">{item.filename}</p>
                      <p className="text-[10px] text-[#7A7F8A] tabular-nums">
                        {item.width} × {item.height}
                      </p>
                    </div>
                  </button>
                ))}
              </div>
            )}
          </section>
        )}
      </div>
    </main>
  );
}
