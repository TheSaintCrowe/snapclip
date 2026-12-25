export type AnnotationTool =
  | "select"
  | "arrow"
  | "line"
  | "rect"
  | "ellipse"
  | "pen"
  | "highlight"
  | "blur"
  | "spotlight"
  | "step"
  | "text"
  | "magnify"
  | "crop";

export type RedactionMode = "blur" | "pixelate" | "blackout";

export type TextStyle = "box" | "outline" | "plain";

export type StrokeWeight = 2 | 4 | 6;

export type CaptureActionMode = "region" | "window" | "monitor";

export type CaptureKind = "png" | "gif" | "mp4";

export type PowerToolMode = "record" | "scroll" | "ocr" | "eyedropper";

export type AfterCaptureAction = "popup" | "editor";

export type StudioBackdropId =
  | "charcoal"
  | "obsidian-mesh"
  | "ember-glow"
  | "nordic-slate"
  | "transparent";

export type FramePaddingSize = "sm" | "md" | "lg";
export type FrameCornerRadius = 0 | 10 | 16;

export interface StudioFrameConfig {
  enabled: boolean;
  backdrop: StudioBackdropId;
  padding: FramePaddingSize;
  radius: FrameCornerRadius;
  shadow: boolean;
}

export const DEFAULT_STUDIO_FRAME: StudioFrameConfig = {
  enabled: false,
  backdrop: "obsidian-mesh",
  padding: "md",
  radius: 10,
  shadow: true,
};

export const FRAME_PADDING_PX: Record<FramePaddingSize, number> = {
  sm: 24,
  md: 48,
  lg: 72,
};

export const STUDIO_BACKDROPS: {
  id: StudioBackdropId;
  label: string;
  cssBackground: string;
}[] = [
  {
    id: "charcoal",
    label: "Charcoal",
    cssBackground: "linear-gradient(135deg, #16161B 0%, #0E0E12 100%)",
  },
  {
    id: "obsidian-mesh",
    label: "Obsidian Mesh",
    cssBackground:
      "radial-gradient(circle at 18% 18%, rgba(226,232,240,0.16), transparent 52%), radial-gradient(circle at 82% 84%, rgba(148,163,184,0.14), transparent 55%), linear-gradient(135deg, #181920 0%, #0B0B0F 100%)",
  },
  {
    id: "ember-glow",
    label: "Ember Glow",
    cssBackground:
      "radial-gradient(circle at 22% 20%, rgba(249,115,22,0.28), transparent 56%), radial-gradient(circle at 82% 82%, rgba(220,38,38,0.22), transparent 58%), linear-gradient(135deg, #1D1517 0%, #0E0B0D 100%)",
  },
  {
    id: "nordic-slate",
    label: "Nordic Slate",
    cssBackground:
      "radial-gradient(circle at 20% 22%, rgba(56,189,248,0.22), transparent 56%), radial-gradient(circle at 80% 80%, rgba(16,185,129,0.18), transparent 58%), linear-gradient(135deg, #131B22 0%, #0B1015 100%)",
  },
  {
    id: "transparent",
    label: "Transparent",
    cssBackground:
      "repeating-conic-gradient(#1E1E24 0% 25%, #121216 0% 50%) 50% / 12px 12px",
  },
];

export interface ToastCapturePayload {
  id: string;
  filename: string;
  path: string;
  width: number;
  height: number;
  sizeBytes: number;
  previewDataUrl: string;
  copiedToClipboard: boolean;
  kind: CaptureKind;
}

export type MicroToastPayload =
  | {
      mode: "color";
      hex: string;
      rgb: string;
      hsl: string;
      copiedValue: string;
    }
  | {
      mode: "ocr";
      text: string;
      preview: string;
    }
  | {
      mode: "notice";
      title: string;
      subtitle?: string | null;
    };

export interface PinnedCapturePayload {
  id: string;
  name: string;
  dataUrl: string;
  width: number;
  height: number;
}

export interface AnnotationItem {
  id: string;
  tool: Exclude<AnnotationTool, "select" | "crop">;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  color: string;
  strokeWidth: StrokeWeight;
  redactionMode?: RedactionMode;
  blurStrength?: number;
  stepNumber?: number;
  text?: string;
  fontFamily?: string;
  fontSize?: number;
  bold?: boolean;
  textStyle?: TextStyle;
  radius?: number;
  bubbleRadius?: number;
  points?: Array<{ x: number; y: number }>;
}

export interface CropBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface HistoryItem {
  id: string;
  filename: string;
  path: string;
  mode: string;
  kind: CaptureKind;
  width: number;
  height: number;
  byteSize: number;
  createdAt: string;
  thumbnailUrl?: string;
  durationSec?: number;
}

export interface HotkeySettings {
  region: string;
  window: string;
  monitor: string;
  record: string;
  scrollCapture: string;
  ocr: string;
  eyedropper: string;
}

export interface AppSettings {
  capturesDir: string;
  autoCopyOnCapture: boolean;
  retentionCap: number | null;
  defaultDelaySecs: number;
  discordGifTarget: boolean;
  defaultGifFps: number;
  recordFps: number;
  recordSound: boolean;
  recordMic: boolean;
  defaultBlurStrength: number;
  startWithWindows: boolean;
  replaceSnippingTool: boolean;
  hotkeys: HotkeySettings;
  startMinimizedToTray: boolean;
  afterCaptureAction: AfterCaptureAction;
  showTrayIcon: boolean;
}

export interface RecordingState {
  ms: number;
  started: boolean;
  paused: boolean;
  saving: boolean;
  sound: boolean;
  mic: boolean;
  micMissing: boolean;
  loudness: number;
}

export interface SnippingToolStatus {
  enabled: boolean;
  active: boolean;
  supported: boolean;
  method: string;
}

export interface ActiveCapture {
  id?: string;
  path?: string;
  name: string;
  width: number;
  height: number;
  byteSize: number;
  dataUrl: string;
  kind: CaptureKind;
}

export const ANNOTATION_COLORS = [
  { hex: "#EF4444", label: "Red" },
  { hex: "#F59E0B", label: "Amber" },
  { hex: "#10B981", label: "Emerald" },
  { hex: "#3B82F6", label: "Blue" },
  { hex: "#E2E8F0", label: "Chrome" },
  { hex: "#0B0B0D", label: "Ink" },
] as const;

export const STROKE_WEIGHTS: { value: StrokeWeight; label: string }[] = [
  { value: 2, label: "S" },
  { value: 4, label: "M" },
  { value: 6, label: "L" },
];

export const DEFAULT_SETTINGS: AppSettings = {
  capturesDir: "%LOCALAPPDATA%\\SnapClip\\captures",
  autoCopyOnCapture: true,
  retentionCap: 100,
  defaultDelaySecs: 0,
  discordGifTarget: true,
  defaultGifFps: 15,
  recordFps: 60,
  recordSound: true,
  recordMic: false,
  defaultBlurStrength: 24,
  startWithWindows: false,
  replaceSnippingTool: false,
  hotkeys: {
    region: "Ctrl+Shift+S",
    window: "Ctrl+Shift+W",
    monitor: "Ctrl+Shift+F",
    record: "Ctrl+Shift+G",
    scrollCapture: "Ctrl+Shift+L",
    ocr: "Ctrl+Shift+O",
    eyedropper: "Ctrl+Shift+C",
  },
  startMinimizedToTray: true,
  afterCaptureAction: "popup",
  showTrayIcon: false,
};
