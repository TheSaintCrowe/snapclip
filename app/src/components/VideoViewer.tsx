import { useCallback, useEffect, useRef, useState } from "react";
import { Download, FolderOpen, ImagePlay, Pause, Play, Scissors, Volume2, VolumeX } from "lucide-react";
import {
  cancelGifExport,
  cancelTrimExport,
  exportGif,
  exportTrim,
  fileUrl,
  onNativeEvent,
  type CaptureResult,
} from "../api/bridge";
import type { ActiveCapture, AppSettings } from "../types/snapclip";
import { formatTime } from "../utils/time";
import { ViewerBar } from "./ViewerBar";

const MAX_GIF_S = 60;
const MIN_PART_S = 0.3;
const FIRST_GIF_S = 10;

interface VideoViewerProps {
  capture: ActiveCapture;
  settings: AppSettings;
  copiedFlash: boolean;
  onBack: () => void;
  onCopy: () => void;
  onSave: () => void;
  onReveal: () => void;
  onSaveSettings: (next: AppSettings) => unknown;
  onGifMade: (res: CaptureResult) => void;
  onTrimMade: (res: CaptureResult) => void;
  onError: (message: string) => void;
}

type Part = [number, number];
type Mode = "gif" | "trim";

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

export function VideoViewer({
  capture,
  settings,
  copiedFlash,
  onBack,
  onCopy,
  onSave,
  onReveal,
  onSaveSettings,
  onGifMade,
  onTrimMade,
  onError,
}: VideoViewerProps) {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [src, setSrc] = useState<string | undefined>();
  const [length, setLength] = useState(0);
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [muted, setMuted] = useState(false);
  const [part, setPart] = useState<Part | null>(null);
  // Which of the two the handles are for, while `part` is set.
  const [mode, setMode] = useState<Mode>("gif");
  const [progress, setProgress] = useState<string | null>(null);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    if (capture.path) void fileUrl(capture.path).then((url) => mounted.current && setSrc(url));
    const show = (text: string) => setProgress((old) => (old === null ? null : text));
    const stops = ["snapclip:gif-progress", "snapclip:trim-progress"].map((name) => onNativeEvent(name, show));
    return () => {
      mounted.current = false;
      stops.forEach((stop) => stop());
      void cancelGifExport();
      void cancelTrimExport();
    };
  }, [capture.path]);

  useEffect(() => {
    if (!playing) return;
    let id = 0;
    const tick = () => {
      const v = videoRef.current;
      if (v) {
        if (part && (v.currentTime >= part[1] || v.currentTime < part[0] - 0.2)) v.currentTime = part[0];
        setTime(v.currentTime);
      }
      id = requestAnimationFrame(tick);
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  }, [playing, part]);

  const seek = useCallback((to: number) => {
    const v = videoRef.current;
    if (!v) return;
    v.currentTime = to;
    setTime(to);
  }, []);

  const togglePlay = useCallback(() => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) void v.play().catch(() => {});
    else v.pause();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el?.closest("input, button")) return;
      const v = videoRef.current;
      if (!v) return;
      if (e.key === " ") togglePlay();
      else if (e.key === "ArrowLeft") seek(Math.max(0, v.currentTime - 2));
      else if (e.key === "ArrowRight") seek(Math.min(length, v.currentTime + 2));
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [length, seek, togglePlay]);

  const dragOn = (move: (at: number) => void) => (e: React.PointerEvent) => {
    if (e.button !== 0 || progress !== null) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    const track = trackRef.current?.getBoundingClientRect();
    if (!track) return;
    const el = e.currentTarget as HTMLElement;
    const at = (x: number) => clamp((x - track.left) / track.width, 0, 1) * length;
    const onMove = (ev: PointerEvent) => move(at(ev.clientX));
    const done = () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", done);
      el.removeEventListener("pointercancel", done);
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", done);
    el.addEventListener("pointercancel", done);
    move(at(e.clientX));
  };

  const longest = mode === "gif" ? MAX_GIF_S : Infinity;
  const moveStart = (at: number) =>
    setPart((p) => {
      if (!p) return p;
      const start = clamp(at, 0, p[1] - MIN_PART_S);
      seek(start);
      return [start, Math.min(p[1], start + longest)];
    });
  const moveEnd = (at: number) =>
    setPart((p) => {
      if (!p) return p;
      const end = clamp(at, p[0] + MIN_PART_S, length);
      seek(Math.max(0, end - 0.05));
      return [Math.max(p[0], end - longest), end];
    });

  const openGif = () => {
    if (length <= 0) return;
    const start = length <= FIRST_GIF_S ? 0 : clamp(time, 0, length - FIRST_GIF_S);
    setMode("gif");
    setPart([start, Math.min(length, start + FIRST_GIF_S)]);
  };

  const openTrim = () => {
    if (length <= 0) return;
    setMode("trim");
    setPart([0, length]);
  };

  const make = async () => {
    if (!part || !capture.id) return;
    videoRef.current?.pause();
    setProgress(mode === "gif" ? "Reading the video…" : "Trimming…");
    try {
      const run = mode === "gif" ? exportGif : exportTrim;
      const res = await run(capture.id, Math.round(part[0] * 1000), Math.round(part[1] * 1000));
      if (mounted.current && res) (mode === "gif" ? onGifMade : onTrimMade)(res);
    } catch (err) {
      if (mounted.current) onError(`${mode === "gif" ? "The GIF" : "Trimming"} didn't work: ${String(err)}`);
    } finally {
      if (mounted.current) setProgress(null);
    }
  };

  const percent = (at: number) => `${length > 0 ? (at / length) * 100 : 0}%`;

  return (
    <main data-testid="video-viewer" className="flex-1 min-h-0 bg-[#08080A] flex flex-col">
      <div className="flex-1 min-h-0 p-5 flex items-center justify-center">
        <video
          ref={videoRef}
          src={src}
          poster={capture.dataUrl}
          data-testid="video-player"
          onClick={togglePlay}
          onLoadedMetadata={(e) => setLength(e.currentTarget.duration)}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onSeeked={(e) => !playing && setTime(e.currentTarget.currentTime)}
          onError={() => src && onError("This video can't be played")}
          muted={muted}
          loop={part !== null}
          className="max-w-full max-h-full object-contain rounded-lg border border-[#26262E] cursor-pointer"
        />
      </div>

      <div className="shrink-0 px-4 pt-3 pb-3 bg-[#0E0E11] border-t border-[#1C1C22]">
        <div className="flex items-center gap-3">
          <button
            type="button"
            data-testid="btn-video-play"
            aria-label={playing ? "Pause" : "Play"}
            title={playing ? "Pause (Space)" : "Play (Space)"}
            onClick={togglePlay}
            className="w-9 h-9 shrink-0 rounded-full bg-[#E2E8F0] hover:bg-white text-[#0B0B0D] flex items-center justify-center transition-colors"
          >
            {playing ? <Pause className="w-4 h-4 fill-current" /> : <Play className="w-4 h-4 ml-0.5 fill-current" />}
          </button>
          <span data-testid="video-time" className="w-[86px] shrink-0 text-[12px] text-[#A1A6B2] tabular-nums">
            <span className="text-[#F2F3F5]">{formatTime(time * 1000)}</span> / {formatTime(length * 1000)}
          </span>

          <div
            ref={trackRef}
            data-testid="video-track"
            onPointerDown={dragOn((at) => seek(part ? clamp(at, part[0], part[1]) : at))}
            className="relative flex-1 h-9 cursor-pointer touch-none"
          >
            <div className="absolute inset-x-0 top-1/2 -translate-y-1/2 h-1.5 rounded-full bg-[#24242C]" />
            {!part && (
              <div
                className="absolute left-0 top-1/2 -translate-y-1/2 h-1.5 rounded-full bg-[#8E97A5]"
                style={{ width: percent(time) }}
              />
            )}
            {part && (
              <div
                className="absolute top-0.5 bottom-0.5 rounded-lg border-2 border-[#E2E8F0] bg-[#E2E8F0]/10"
                style={{ left: percent(part[0]), right: `calc(100% - ${percent(part[1])})` }}
              />
            )}
            <div
              className="absolute top-1/2 -translate-y-1/2 -ml-[1.5px] w-[3px] h-5 rounded-full bg-white shadow-[0_0_0_1px_rgba(0,0,0,0.5)] pointer-events-none"
              style={{ left: percent(time) }}
            />
            {part &&
              ([["start", part[0], moveStart], ["end", part[1], moveEnd]] as const).map(([id, at, move]) => (
                <div
                  key={id}
                  data-testid={`${mode}-${id}`}
                  onPointerDown={dragOn(move)}
                  className="absolute top-0 bottom-0 w-3.5 -ml-[7px] rounded-md bg-[#E2E8F0] flex items-center justify-center cursor-ew-resize touch-none"
                  style={{ left: percent(at) }}
                >
                  <span className="w-[2px] h-3.5 rounded-full bg-[#5B606C]" />
                </div>
              ))}
          </div>

          <button
            type="button"
            data-testid="btn-video-mute"
            aria-label={muted ? "Sound on" : "Sound off"}
            title={muted ? "Sound on" : "Sound off"}
            onClick={() => setMuted((m) => !m)}
            className="w-8 h-8 shrink-0 rounded-full text-[#A1A6B2] hover:text-[#F2F3F5] hover:bg-[#1E1E25] flex items-center justify-center transition-colors"
          >
            {muted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
          </button>
        </div>

        {part && (
          <div data-testid={`${mode}-panel`} className="mt-3 flex items-center gap-4 text-[12px] text-[#A1A6B2]">
            {progress !== null ? (
              <span data-testid={`${mode}-progress`} className="flex-1 text-[#E2E8F0] tabular-nums">
                {progress}
              </span>
            ) : (
              <>
                <span className="tabular-nums">
                  <span data-testid={`${mode}-length`} className="font-semibold text-[#F2F3F5]">
                    {(part[1] - part[0]).toFixed(1)} s
                  </span>{" "}
                  from {formatTime(part[0] * 1000, true)}
                </span>
                {mode === "gif" ? (
                  <>
                    <label className="flex items-center gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        data-testid="gif-discord"
                        checked={settings.discordGifTarget}
                        onChange={(e) => void onSaveSettings({ ...settings, discordGifTarget: e.target.checked })}
                        className="accent-[#E2E8F0] w-3.5 h-3.5 cursor-pointer"
                      />
                      <span>Fits Discord (10 MB)</span>
                    </label>
                    <div className="flex items-center gap-2 flex-1">
                      <span>Smoothness</span>
                      <div className="flex bg-[#0B0B0D] rounded-full p-0.5 border border-[#24242C]">
                        {[10, 15, 20].map((fps) => (
                          <button
                            key={fps}
                            type="button"
                            data-testid={`gif-fps-${fps}`}
                            onClick={() => void onSaveSettings({ ...settings, defaultGifFps: fps })}
                            className={`px-2.5 py-0.5 rounded-full text-[11px] font-medium transition-colors ${
                              settings.defaultGifFps === fps
                                ? "bg-[#E2E8F0] text-[#0B0B0D]"
                                : "text-[#9498A0] hover:text-[#F2F3F5]"
                            }`}
                          >
                            {fps}
                          </button>
                        ))}
                      </div>
                    </div>
                  </>
                ) : (
                  <span className="flex-1" />
                )}
              </>
            )}
            <button
              type="button"
              data-testid={`btn-${mode}-cancel`}
              onClick={() => {
                if (progress === null) setPart(null);
                else void (mode === "gif" ? cancelGifExport() : cancelTrimExport());
              }}
              className="h-8 px-3 rounded-lg bg-[#16161B] hover:bg-[#1E1E26] border border-[#282832] text-[#D4D6DC] transition-colors"
            >
              Cancel
            </button>
            {progress === null && (
              <button
                type="button"
                data-testid={mode === "gif" ? "btn-gif-make" : "btn-trim-save"}
                onClick={() => void make()}
                className="h-8 px-3 rounded-lg bg-[#E2E8F0] hover:bg-white font-semibold text-[#0B0B0D] transition-colors"
              >
                {mode === "gif" ? "Make GIF" : "Save trimmed video"}
              </button>
            )}
          </div>
        )}
      </div>

      <ViewerBar
        capture={capture}
        copiedFlash={copiedFlash}
        onBack={onBack}
        onCopy={onCopy}
        actions={[
          ...(part
            ? []
            : [
                { id: "trim", label: "Trim", icon: Scissors, run: openTrim },
                { id: "gif", label: "Export as GIF", icon: ImagePlay, run: openGif },
              ]),
          { id: "reveal", label: "Show in folder", icon: FolderOpen, run: onReveal },
          { id: "save", label: "Save", icon: Download, run: onSave },
        ]}
      />
    </main>
  );
}
