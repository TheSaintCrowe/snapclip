import { useCallback, useEffect, useState } from "react";
import { Circle, Mic, MicOff, Pause, Play, Square, Trash2, Volume2, VolumeX } from "lucide-react";
import { getRecordingState, recordingAction } from "../api/bridge";
import type { RecordingState } from "../types/snapclip";
import { formatTime } from "../utils/time";

const ASK_AFTER_MS = 5000;

function RoundButton({
  label,
  testId,
  on = true,
  onClick,
  children,
}: {
  label: string;
  testId: string;
  on?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={on}
      data-testid={testId}
      onClick={onClick}
      className={`w-8 h-8 shrink-0 rounded-full flex items-center justify-center transition-colors hover:bg-[#262630] hover:text-[#F2F3F5] ${
        on ? "text-[#E2E8F0]" : "text-[#646874]"
      }`}
    >
      {children}
    </button>
  );
}

function SoundLevel({ value }: { value: number }) {
  return (
    <div className="flex items-end gap-[2px] h-3.5" aria-hidden="true" data-testid="record-level">
      {[15, 45, 65, 85].map((from, i) => (
        <span
          key={from}
          className={`w-[3px] rounded-sm transition-colors ${value > from ? "bg-[#10B981]" : "bg-[#2D2E38]"}`}
          style={{ height: 5 + i * 3 }}
        />
      ))}
    </div>
  );
}

export function RecordBar() {
  const [state, setState] = useState<RecordingState | null>(null);
  const [asking, setAsking] = useState(false);

  useEffect(() => {
    document.documentElement.style.background = "#111116";
    document.body.style.background = "#111116";
    document.body.style.overflow = "hidden";
    let active = true;
    const refresh = () =>
      getRecordingState()
        .then((s) => active && s && setState(s))
        .catch(() => {});
    void refresh();
    const timer = window.setInterval(refresh, 100);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const act = useCallback((action: string) => {
    recordingAction(action)
      .then((s) => s && setState(s))
      .catch(() => {});
  }, []);

  if (!state) return <div className="w-screen h-screen bg-[#111116]" />;

  const { started, paused, saving, sound, mic, micMissing } = state;
  const whiteButton =
    "h-8 px-3.5 shrink-0 rounded-full bg-[#E2E8F0] hover:bg-white text-[12.5px] font-semibold text-[#0B0B0D] flex items-center gap-2 transition-colors";
  const quietButton =
    "h-8 px-3 shrink-0 rounded-full bg-[#1B1B22] hover:bg-[#262630] border border-[#2C2C36] text-[12.5px] font-medium text-[#CBD5E1] flex items-center gap-1.5 transition-colors";

  return (
    <div
      data-testid="record-bar"
      className="w-screen h-screen px-2.5 bg-[#111116] border border-[#2D2E38] flex items-center gap-1.5 select-none overflow-hidden whitespace-nowrap"
    >
      {saving ? (
        <span className="pl-2 text-[12.5px] font-medium text-[#E2E8F0]">Saving your video…</span>
      ) : asking ? (
        <>
          <span className="flex-1 pl-2 text-[12.5px] font-medium text-[#F2F3F5]">Throw it away?</span>
          <button type="button" data-testid="btn-record-keep" onClick={() => setAsking(false)} className={quietButton}>
            Keep recording
          </button>
          <button
            type="button"
            data-testid="btn-record-discard-yes"
            onClick={() => act("discard")}
            className="h-8 px-3.5 shrink-0 rounded-full bg-[#3B1E22] hover:bg-[#54262C] text-[12.5px] font-semibold text-[#FCA5A5] transition-colors"
          >
            Discard
          </button>
        </>
      ) : (
        <>
          <span
            className={`ml-1.5 w-2.5 h-2.5 shrink-0 rounded-full ${
              !started ? "bg-[#3A3B46]" : paused ? "bg-[#F59E0B]" : "bg-[#EF4444] animate-pulse"
            }`}
          />
          <span
            data-testid="record-time"
            className="ml-0.5 mr-1.5 min-w-[38px] text-[13px] font-semibold text-[#F2F3F5] tabular-nums"
          >
            {started ? formatTime(state.ms) : "Ready"}
          </span>
          <SoundLevel value={sound || mic ? state.loudness : 0} />
          <div className="flex-1" />
          <RoundButton
            label={sound ? "PC sound is on" : "PC sound is off"}
            testId="btn-record-sound"
            on={sound}
            onClick={() => act("sound")}
          >
            {sound ? <Volume2 className="w-4 h-4" /> : <VolumeX className="w-4 h-4" />}
          </RoundButton>
          <RoundButton
            label={mic ? (micMissing ? "No microphone found" : "Microphone is on") : "Microphone is off"}
            testId="btn-record-mic"
            on={mic}
            onClick={() => act("mic")}
          >
            {mic ? (
              <Mic className={`w-4 h-4 ${micMissing ? "text-[#F59E0B]" : ""}`} />
            ) : (
              <MicOff className="w-4 h-4" />
            )}
          </RoundButton>
          {started && (
            <RoundButton
              label={paused ? "Continue" : "Pause"}
              testId="btn-record-pause"
              onClick={() => act("pause")}
            >
              {paused ? <Play className="w-4 h-4" /> : <Pause className="w-4 h-4" />}
            </RoundButton>
          )}
          <div className="w-px h-5 mx-1 shrink-0 bg-[#27272F]" />
          <button
            type="button"
            data-testid="btn-record-discard"
            onClick={() => (started && state.ms > ASK_AFTER_MS ? setAsking(true) : act("discard"))}
            className={quietButton}
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>Discard</span>
          </button>
          {started ? (
            <button type="button" data-testid="btn-record-stop" onClick={() => act("stop")} className={whiteButton}>
              <Square className="w-2.5 h-2.5 fill-current" />
              <span>Stop</span>
            </button>
          ) : (
            <button type="button" data-testid="btn-record-start" onClick={() => act("start")} className={whiteButton}>
              <Circle className="w-2.5 h-2.5 fill-[#EF4444] text-[#EF4444]" />
              <span>Start</span>
            </button>
          )}
        </>
      )}
    </div>
  );
}
