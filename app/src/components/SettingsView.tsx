import { useEffect, useRef, useState } from "react";
import { ArrowLeft, FolderOpen, Keyboard, Power, ShieldCheck, Sliders, Video } from "lucide-react";
import { getRefusedHotkeys, pauseHotkeys } from "../api/bridge";
import { formatKeyEvent } from "../utils/hotkeys";
import type { AppSettings, HotkeySettings, SnippingToolStatus } from "../types/snapclip";
import { BLUR_MAX_STRENGTH, BLUR_MIN_STRENGTH } from "../utils/redaction";
import { version } from "../../package.json";

interface SettingsViewProps {
  settings: AppSettings;
  snippingStatus: SnippingToolStatus;
  onBack: () => void;
  onSaveSettings: (next: AppSettings) => Promise<string | null>;
  onToggleSnippingTool: (enabled: boolean) => void;
  onToggleStartWithWindows: (enabled: boolean) => void;
  onToggleShowTrayIcon: (enabled: boolean) => void;
  onQuitApp: () => void;
  onPickSaveFolder: () => void;
}

function Toggle({
  checked,
  onChange,
  testId,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  testId?: string;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      data-testid={testId}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-colors ${
        checked
          ? "bg-[#E2E8F0] border-[#E2E8F0]"
          : "bg-[#1C1C22] border-[#30303B]"
      }`}
    >
      <span
        className={`inline-block h-4 w-4 rounded-full transition-transform ${
          checked
            ? "translate-x-5 bg-[#0B0B0D]"
            : "translate-x-1 bg-[#8E939E]"
        }`}
      />
    </button>
  );
}

export function SettingsView({
  settings,
  snippingStatus,
  onBack,
  onSaveSettings,
  onToggleSnippingTool,
  onToggleStartWithWindows,
  onToggleShowTrayIcon,
  onQuitApp,
  onPickSaveFolder,
}: SettingsViewProps) {
  const [recordingKey, setRecordingKey] = useState<keyof HotkeySettings | null>(null);

  const [hotkeyError, setHotkeyError] = useState<string | null>(null);
  const [refused, setRefused] = useState<string[]>([]);
  const latest = useRef({ settings, onSaveSettings });
  latest.current = { settings, onSaveSettings };

  useEffect(() => {
    getRefusedHotkeys().then(setRefused).catch(() => {});
  }, [settings.hotkeys]);

  useEffect(() => {
    if (!recordingKey) return;
    setHotkeyError(null);
    void pauseHotkeys(true).catch(() => {});
    const stop = () => setRecordingKey(null);
    const handler = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        stop();
        return;
      }
      const combo = formatKeyEvent(e);
      if (!combo) return;
      stop();
      const { settings: current, onSaveSettings: save } = latest.current;
      if (combo === current.hotkeys[recordingKey]) return;
      void save({
        ...current,
        hotkeys: { ...current.hotkeys, [recordingKey]: combo },
      }).then(setHotkeyError);
    };
    window.addEventListener("keydown", handler, true);
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("keydown", handler, true);
      window.removeEventListener("blur", stop);
      void pauseHotkeys(false).catch(() => {});
    };
  }, [recordingKey]);

  const hotkeyRows: { key: keyof HotkeySettings; label: string }[] = [
    { key: "region", label: "Region Snip" },
    { key: "window", label: "Window Snip" },
    { key: "monitor", label: "Full Screen" },
    { key: "record", label: "Record Video (then Start, Stop)" },
    { key: "scrollCapture", label: "Scroll Capture" },
    { key: "ocr", label: "Copy Text (OCR)" },
    { key: "eyedropper", label: "Pick Color" },
  ];

  const retentionOptions: { label: string; value: number | null }[] = [
    { label: "50", value: 50 },
    { label: "100", value: 100 },
    { label: "Unlimited", value: null },
  ];

  return (
    <main
      data-testid="settings-view"
      className="flex-1 bg-[#08080A] overflow-y-auto px-6 py-6"
    >
      <div className="max-w-[760px] mx-auto space-y-5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={onBack}
              data-testid="btn-settings-back"
              className="h-8 px-2.5 rounded-lg bg-[#121215] border border-[#27272A] text-[12px] text-[#D4D6DC] hover:text-white hover:border-[#3A3A46] flex items-center gap-1.5 transition-colors"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Back</span>
            </button>
            <div>
              <h1 className="text-[17px] font-semibold text-[#F2F3F5] tracking-[-0.015em]">
                Settings
              </h1>
              <p className="text-[12px] text-[#8E939E]">
                Shortcuts, Windows integration, storage, and redaction defaults
              </p>
            </div>
          </div>
          <span className="text-[11px] font-mono text-[#7A7F8A]">SnapClip v{version}</span>
        </div>

        <section
          data-testid="settings-section-shortcuts"
          className="rounded-xl bg-[#121215] border border-[#27272A] p-5 space-y-4"
        >
          <div className="flex items-center gap-2 text-[13px] font-semibold text-[#F2F3F5]">
            <Keyboard className="w-4 h-4 text-[#E2E8F0]" />
            <span>Shortcuts &amp; Windows Integration</span>
          </div>

          <div
            data-testid="hero-snipping-tool-card"
            className={`rounded-xl p-4 border transition-colors ${
              settings.replaceSnippingTool
                ? "bg-[#16191D] border-[#E2E8F0]/45"
                : "bg-[#0E0E11] border-[#26262E]"
            }`}
          >
            <div className="flex items-start justify-between gap-4">
              <div className="space-y-1">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="text-[14px] font-semibold text-[#F2F3F5]">
                    Replace Windows Snipping Tool (Win+Shift+S)
                  </span>
                  <span
                    data-testid="snipping-tool-status-badge"
                    className={`px-2 py-0.5 rounded-full text-[10px] font-semibold uppercase tracking-wide ${
                      snippingStatus.active
                        ? "bg-emerald-500/15 text-emerald-300 border border-emerald-500/30"
                        : "bg-[#1E1E25] text-[#8E939E] border border-[#2D2D36]"
                    }`}
                  >
                    {snippingStatus.active ? "Active" : "Inactive"}
                  </span>
                </div>
                <p className="text-[12px] text-[#9498A0] leading-relaxed">
                  Routes <kbd className="px-1.5 py-0.5 rounded bg-[#1A1A20] border border-[#2C2C35] text-[#E2E8F0] font-mono text-[11px]">Win+Shift+S</kbd> directly to SnapClip Region Snip using a minimal single-combo keyboard hook (never logs other keys).
                </p>
                <p className="text-[11px] text-[#7A7F8A] flex items-center gap-1.5 pt-0.5">
                  <ShieldCheck className="w-3.5 h-3.5 text-emerald-400/80 shrink-0" />
                  <span>Safe restore: toggling off or uninstalling SnapClip cleanly restores Windows Snipping Tool.</span>
                </p>
              </div>
              <Toggle
                checked={settings.replaceSnippingTool}
                onChange={onToggleSnippingTool}
                testId="toggle-replace-snipping-tool"
                label="Replace Windows Snipping Tool (Win+Shift+S)"
              />
            </div>
          </div>

          <div className="divide-y divide-[#1E1E24] border border-[#222229] rounded-lg overflow-hidden">
            {hotkeyRows.map((row) => {
              const isRecording = recordingKey === row.key;
              return (
                <div
                  key={row.key}
                  className="px-3.5 py-2.5 bg-[#0F0F12] flex items-center justify-between"
                >
                  <span className="text-[12.5px] text-[#D4D6DC]">
                    {row.label}
                    {refused.includes(row.key) && (
                      <span
                        data-testid={`hotkey-refused-${row.key}`}
                        className="ml-2 text-[11px] text-[#FBBF24]"
                      >
                        Off: another program uses this shortcut
                      </span>
                    )}
                  </span>
                  <button
                    type="button"
                    data-testid={`hotkey-row-${row.key}`}
                    onClick={() => setRecordingKey(isRecording ? null : row.key)}
                    className={`h-7 px-3 rounded-md font-mono text-[11.5px] border transition-colors ${
                      isRecording
                        ? "bg-[#E2E8F0] text-[#0B0B0D] border-[#E2E8F0] font-semibold"
                        : "bg-[#17171C] text-[#E2E8F0] border-[#2B2B35] hover:border-[#4A4A5A]"
                    }`}
                  >
                    {isRecording ? "Press keys... (Esc to cancel)" : settings.hotkeys[row.key]}
                  </button>
                </div>
              );
            })}
          </div>
          {hotkeyError && (
            <p role="alert" data-testid="hotkey-error" className="text-[12px] text-[#FCA5A5]">
              {hotkeyError}
            </p>
          )}
        </section>

        <section
          data-testid="settings-section-storage"
          className="rounded-xl bg-[#121215] border border-[#27272A] p-5 space-y-4"
        >
          <div className="flex items-center gap-2 text-[13px] font-semibold text-[#F2F3F5]">
            <FolderOpen className="w-4 h-4 text-[#E2E8F0]" />
            <span>Capture &amp; Storage</span>
          </div>

          <div className="space-y-3.5">
            <div className="flex items-center justify-between">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Auto-copy PNG after capture</p>
                <p className="text-[11.5px] text-[#8E939E]">Place every new screenshot straight onto the clipboard</p>
              </div>
              <Toggle
                checked={settings.autoCopyOnCapture}
                onChange={(v) => void onSaveSettings({ ...settings, autoCopyOnCapture: v })}
                testId="toggle-auto-copy"
                label="Auto-copy PNG after capture"
              />
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">After capture</p>
                <p className="text-[11.5px] text-[#8E939E]">Show a clickable corner preview popup or jump straight into the editor</p>
              </div>
              <div className="inline-flex bg-[#0B0B0D] border border-[#25252E] rounded-lg p-0.5 shrink-0">
                <button
                  type="button"
                  data-testid="after-capture-popup"
                  onClick={() => void onSaveSettings({ ...settings, afterCaptureAction: "popup" })}
                  className={`px-3 py-1 rounded-md text-[11.5px] font-medium transition-colors ${
                    settings.afterCaptureAction === "popup"
                      ? "bg-[#E2E8F0] text-[#0B0B0D]"
                      : "text-[#9498A0] hover:text-[#F2F3F5]"
                  }`}
                >
                  Corner preview popup
                </button>
                <button
                  type="button"
                  data-testid="after-capture-editor"
                  onClick={() => void onSaveSettings({ ...settings, afterCaptureAction: "editor" })}
                  className={`px-3 py-1 rounded-md text-[11.5px] font-medium transition-colors ${
                    settings.afterCaptureAction === "editor"
                      ? "bg-[#E2E8F0] text-[#0B0B0D]"
                      : "text-[#9498A0] hover:text-[#F2F3F5]"
                  }`}
                >
                  Open editor directly
                </button>
              </div>
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Run invisibly in background (only show on hotkey)</p>
                <p className="text-[11.5px] text-[#8E939E]">Start hidden with no window or taskbar icon — double-click the SnapClip shortcut anytime to open</p>
              </div>
              <Toggle
                checked={settings.startMinimizedToTray}
                onChange={(v) => void onSaveSettings({ ...settings, startMinimizedToTray: v })}
                testId="toggle-start-minimized-tray"
                label="Run invisibly in background (only show on hotkey)"
              />
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Show System Tray Icon</p>
                <p className="text-[11.5px] text-[#8E939E]">Off by default for 100% invisible background mode — enable only if you want a tray menu</p>
              </div>
              <Toggle
                checked={settings.showTrayIcon}
                onChange={onToggleShowTrayIcon}
                testId="toggle-show-tray-icon"
                label="Show System Tray Icon"
              />
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Start with Windows</p>
                <p className="text-[11.5px] text-[#8E939E]">Automatically launch on Windows sign-in (with --tray when invisible mode is on)</p>
              </div>
              <Toggle
                checked={settings.startWithWindows}
                onChange={onToggleStartWithWindows}
                testId="toggle-start-with-windows"
                label="Start with Windows"
              />
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between gap-4">
              <div className="min-w-0">
                <p className="text-[13px] text-[#E2E8F0]">Save Folder</p>
                <p className="text-[11.5px] font-mono text-[#8E939E] truncate">{settings.capturesDir}</p>
              </div>
              <button
                type="button"
                onClick={onPickSaveFolder}
                className="h-8 px-3 shrink-0 rounded-lg bg-[#1A1A20] hover:bg-[#24242D] border border-[#2C2C36] text-[12px] text-[#E2E8F0] transition-colors"
              >
                Choose Folder
              </button>
            </div>

            <div className="h-px bg-[#1F1F26]" />

            <div className="flex items-center justify-between">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">History Retention</p>
                <p className="text-[11.5px] text-[#8E939E]">Maximum local captures kept on disk</p>
              </div>
              <div className="inline-flex bg-[#0B0B0D] border border-[#25252E] rounded-lg p-0.5">
                {retentionOptions.map((opt) => {
                  const active = settings.retentionCap === opt.value;
                  return (
                    <button
                      key={opt.label}
                      type="button"
                      onClick={() => void onSaveSettings({ ...settings, retentionCap: opt.value })}
                      className={`px-3 py-1 rounded-md text-[11.5px] font-medium transition-colors ${
                        active
                          ? "bg-[#E2E8F0] text-[#0B0B0D]"
                          : "text-[#9498A0] hover:text-[#F2F3F5]"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        </section>

        <section
          data-testid="settings-section-record"
          className="rounded-xl bg-[#121215] border border-[#27272A] p-5 space-y-4"
        >
          <div className="flex items-center gap-2 text-[13px] font-semibold text-[#F2F3F5]">
            <Video className="w-4 h-4 text-[#E2E8F0]" />
            <span>Video Recording</span>
          </div>
          <div className="space-y-3.5">
            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Record PC sound</p>
                <p className="text-[11.5px] text-[#8E939E]">Games, music, calls: whatever you hear</p>
              </div>
              <Toggle
                checked={settings.recordSound}
                onChange={(v) => void onSaveSettings({ ...settings, recordSound: v })}
                testId="toggle-record-sound"
                label="Record PC sound"
              />
            </div>
            <div className="h-px bg-[#1F1F26]" />
            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Record microphone</p>
                <p className="text-[11.5px] text-[#8E939E]">Your voice, mixed in with the PC sound</p>
              </div>
              <Toggle
                checked={settings.recordMic}
                onChange={(v) => void onSaveSettings({ ...settings, recordMic: v })}
                testId="toggle-record-mic"
                label="Record microphone"
              />
            </div>
            <div className="h-px bg-[#1F1F26]" />
            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Smoothness</p>
                <p className="text-[11.5px] text-[#8E939E]">Pictures per second. 60 is best for games, 30 makes smaller files</p>
              </div>
              <div className="inline-flex bg-[#0B0B0D] border border-[#25252E] rounded-lg p-0.5 shrink-0">
                {[30, 60].map((fps) => (
                  <button
                    key={fps}
                    type="button"
                    data-testid={`record-fps-${fps}`}
                    onClick={() => void onSaveSettings({ ...settings, recordFps: fps })}
                    className={`px-3 py-1 rounded-md text-[11.5px] font-medium transition-colors ${
                      settings.recordFps === fps
                        ? "bg-[#E2E8F0] text-[#0B0B0D]"
                        : "text-[#9498A0] hover:text-[#F2F3F5]"
                    }`}
                  >
                    {fps}
                  </button>
                ))}
              </div>
            </div>
          </div>
        </section>

        <section
          data-testid="settings-section-defaults"
          className="rounded-xl bg-[#121215] border border-[#27272A] p-5 space-y-4"
        >
          <div className="flex items-center gap-2 text-[13px] font-semibold text-[#F2F3F5]">
            <Sliders className="w-4 h-4 text-[#E2E8F0]" />
            <span>Redaction Defaults</span>
          </div>

          <div className="space-y-3.5">
            <div className="flex items-center justify-between gap-4">
              <div>
                <p className="text-[13px] text-[#E2E8F0]">Default Blur Strength</p>
                <p className="text-[11.5px] text-[#8E939E]">Opaque destructive redaction radius (12–64px)</p>
              </div>
              <div className="flex items-center gap-3">
                <input
                  type="range"
                  min={BLUR_MIN_STRENGTH}
                  max={BLUR_MAX_STRENGTH}
                  value={settings.defaultBlurStrength}
                  onChange={(e) =>
                    void onSaveSettings({
                      ...settings,
                      defaultBlurStrength: Number(e.target.value),
                    })
                  }
                  className="w-32 accent-[#E2E8F0] cursor-pointer"
                />
                <span className="w-10 text-right font-mono text-[12px] text-[#E2E8F0] tabular-nums">
                  {settings.defaultBlurStrength}px
                </span>
              </div>
            </div>
          </div>
        </section>

        <section className="rounded-xl bg-[#121215] border border-[#27272A] px-5 py-4 flex items-center justify-between">
          <div>
            <p className="text-[13px] font-medium text-[#F2F3F5]">Background Process</p>
            <p className="text-[11.5px] text-[#8E939E]">
              Fully exit SnapClip and release global hotkeys until launched again
            </p>
          </div>
          <button
            type="button"
            data-testid="btn-quit-app"
            onClick={onQuitApp}
            className="h-8 px-3.5 rounded-lg bg-[#1F1416] hover:bg-[#2E191C] border border-[#4C2328] text-[12px] font-medium text-[#FCA5A5] flex items-center gap-1.5 transition-colors"
          >
            <Power className="w-3.5 h-3.5" />
            <span>Quit SnapClip</span>
          </button>
        </section>
      </div>
    </main>
  );
}
