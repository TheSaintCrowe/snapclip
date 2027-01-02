import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  CaptureActionMode,
  CaptureKind,
  HistoryItem,
  MicroToastPayload,
  PinnedCapturePayload,
  RecordingState,
  RedactionMode,
  SnippingToolStatus,
  ToastCapturePayload,
} from "../types/snapclip";

interface RedactionPayload {
  x: number;
  y: number;
  width: number;
  height: number;
  kind: RedactionMode;
  strength: number;
}

export async function listHistoryItems(): Promise<HistoryItem[]> {
  return invoke<HistoryItem[]>("list_history");
}

export async function deleteHistoryItem(id: string): Promise<boolean> {
  return invoke<boolean>("remove_history_item", { id });
}

interface HistoryCapturePayload {
  id: string;
  filename: string;
  filePath: string;
  mode: string;
  kind: CaptureKind;
  width: number;
  height: number;
  byteSize: number;
  dataUrl: string;
  createdAt: string;
}

export async function loadHistoryCapture(id: string): Promise<HistoryCapturePayload> {
  return invoke<HistoryCapturePayload>("load_history_capture", { id });
}

export async function loadHistoryThumbnail(id: string, maxPx = 200): Promise<string> {
  return invoke<string>("load_history_thumbnail", { id, maxPx });
}

export async function copyHistoryFile(path: string): Promise<void> {
  await invoke("copy_history_file", { path });
}

export async function revealInExplorer(path: string): Promise<void> {
  await invoke("reveal_in_explorer", { path });
}

export async function getAppSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("get_settings");
}

export async function saveAppSettings(next: AppSettings): Promise<AppSettings> {
  return invoke<AppSettings>("save_settings", { next });
}

export async function setShowTrayIcon(enabled: boolean): Promise<AppSettings> {
  return invoke<AppSettings>("set_show_tray_icon", { enabled });
}

export async function quitApp(): Promise<void> {
  await invoke("quit_app");
}

export async function setSnippingToolReplacement(enabled: boolean): Promise<SnippingToolStatus> {
  return invoke<SnippingToolStatus>("set_snipping_tool_replacement", { enabled });
}

export async function getSnippingToolStatus(): Promise<SnippingToolStatus> {
  return invoke<SnippingToolStatus>("get_snipping_tool_status");
}

export async function setStartWithWindows(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_start_with_windows", { enabled });
}

export async function pickSaveFolder(): Promise<string | null> {
  return invoke<string | null>("pick_save_folder");
}

export interface CaptureResult {
  item: HistoryItem;
  dataUrl: string;
  copiedToClipboard: boolean;
}

export async function captureScreen(
  mode: CaptureActionMode,
  delaySecs: number
): Promise<CaptureResult | null> {
  return invoke("capture_screen", { req: { mode, delaySecs } });
}

export async function startScrollCapture(): Promise<CaptureResult | null> {
  return invoke("start_scroll_capture");
}

export async function startRecording(): Promise<void> {
  await invoke("start_recording");
}

export async function getRecordingState(): Promise<RecordingState | null> {
  return invoke("get_recording_state");
}

export async function recordingAction(action: string): Promise<RecordingState | null> {
  return invoke("recording_action", { action });
}

export async function exportGif(id: string, fromMs: number, toMs: number): Promise<CaptureResult | null> {
  return invoke("export_gif", { id, fromMs, toMs });
}

export async function cancelGifExport(): Promise<void> {
  await invoke("cancel_gif_export");
}

export async function exportTrim(id: string, fromMs: number, toMs: number): Promise<CaptureResult | null> {
  return invoke("export_trim", { id, fromMs, toMs });
}

export async function cancelTrimExport(): Promise<void> {
  await invoke("cancel_trim_export");
}

export async function fileUrl(path: string): Promise<string> {
  return convertFileSrc(path);
}

export async function runColorPick(): Promise<string | null> {
  return invoke("run_color_pick");
}

export async function pauseHotkeys(paused: boolean): Promise<void> {
  await invoke("pause_hotkeys", { paused });
}

export async function getRefusedHotkeys(): Promise<string[]> {
  return invoke("get_refused_hotkeys");
}

export async function createPinWindow(req: {
  id?: string;
  name: string;
  dataUrl: string;
  width: number;
  height: number;
}): Promise<string | null> {
  return invoke<string>("create_pin_window", { req });
}

export async function getPinnedCapture(id: string): Promise<PinnedCapturePayload | null> {
  return invoke<PinnedCapturePayload | null>("get_pinned_capture", { id });
}

export async function closePinWindow(id: string): Promise<void> {
  await invoke("close_pin_window", { id });
}

export async function runOcrCapture(): Promise<{
  text: string;
  preview: string;
  copied: boolean;
} | null> {
  return invoke("run_ocr_capture");
}

export async function getPendingMicroToast(): Promise<MicroToastPayload | null> {
  return invoke<MicroToastPayload | null>("get_pending_micro_toast");
}

export async function dismissMicroToast(): Promise<void> {
  await invoke("dismiss_micro_toast");
}

export async function exportAnnotatedPng(opts: {
  pngBase64: string;
  redactions: RedactionPayload[];
  copyToClipboard: boolean;
  destPath?: string | null;
  saveToHistory: boolean;
}): Promise<{ savedPath: string | null; copied: boolean; historyItem: HistoryItem | null }> {
  return invoke("export_annotated_png", { req: opts });
}

export async function setAlwaysOnTop(pinned: boolean): Promise<void> {
  await invoke("set_always_on_top", { pinned });
}

export async function minimizeWindow(): Promise<void> {
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeWindow(): Promise<void> {
  await getCurrentWindow().toggleMaximize();
}

export async function closeWindow(): Promise<void> {
  await invoke("hide_to_tray");
}

/** Runs for Alt+F4 and the taskbar's Close. The window stays open unless the handler closes it. */
export function onCloseRequest(handler: () => void): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  void getCurrentWindow()
    .onCloseRequested((event) => {
      event.preventDefault();
      if (!stopped) handler();
    })
    .then((stop) => {
      if (stopped) stop();
      else unlisten = stop;
    });
  return () => {
    stopped = true;
    unlisten?.();
  };
}

/** Brings a minimized window back, so a question asked in it can be seen. */
export async function revealWindow(): Promise<void> {
  await getCurrentWindow().unminimize();
  await getCurrentWindow().setFocus();
}

export async function getPendingToastCapture(): Promise<ToastCapturePayload | null> {
  return invoke<ToastCapturePayload | null>("get_pending_toast_capture");
}

export async function dismissCaptureToast(): Promise<void> {
  await invoke("dismiss_capture_toast");
}

export async function openCaptureInEditor(captureId?: string): Promise<void> {
  await invoke("open_capture_in_editor", { captureId: captureId ?? null });
}

export async function saveCaptureFromToast(captureId: string): Promise<string | null> {
  return invoke<string | null>("save_capture_from_toast", { captureId });
}

export async function pickSavePath(defaultName: string, ext: "png" | "gif"): Promise<string | null> {
  const chosen = await save({
    defaultPath: defaultName,
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
  return typeof chosen === "string" ? chosen : null;
}

interface PendingMainIntent {
  openCapture?: ToastCapturePayload | null;
  openView?: string | null;
}

export async function takePendingMainIntent(): Promise<PendingMainIntent | null> {
  return invoke<PendingMainIntent | null>("take_pending_main_intent");
}

export function onNativeEvent<T>(name: string, handler: (payload: T) => void): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  void listen<T>(name, (event) => {
    if (!stopped) handler(event.payload);
  }).then((stop) => {
    if (stopped) stop();
    else unlisten = stop;
  });
  return () => {
    stopped = true;
    unlisten?.();
  };
}
