import { useState } from "react";
import { Frame } from "lucide-react";
import {
  STUDIO_BACKDROPS,
  type FrameCornerRadius,
  type FramePaddingSize,
  type StudioFrameConfig,
} from "../../types/snapclip";

interface FrameMenuProps {
  config: StudioFrameConfig;
  onChange: (next: StudioFrameConfig) => void;
}

export function FrameMenu({ config, onChange }: FrameMenuProps) {
  const [open, setOpen] = useState(false);

  return (
    <div className="relative">
      <button
        type="button"
        data-testid="btn-frame-toggle"
        onClick={() => {
          if (open) {
            setOpen(false);
          } else {
            if (!config.enabled) {
              onChange({ ...config, enabled: true });
            }
            setOpen(true);
          }
        }}
        title="1-Click Studio Frame"
        className={`h-8 px-2.5 rounded-lg border text-[12px] font-medium flex items-center gap-1.5 transition-colors ${
          config.enabled
            ? "bg-[#23252D] border-[#E2E8F0]/55 text-[#E2E8F0]"
            : "bg-transparent border-[#27272A] text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1A1A20]"
        }`}
      >
        <Frame className="w-3.5 h-3.5" />
        <span>Frame</span>
      </button>

      {open && (
        <div
          data-testid="frame-popover"
          className="absolute bottom-11 right-0 z-40 w-[304px] rounded-xl bg-[#121215]/98 backdrop-blur-md border border-[#2C2C36] shadow-[0_18px_48px_rgba(0,0,0,0.75)] p-3.5 space-y-3"
        >
          <div className="flex items-center justify-between">
            <span className="text-[12px] font-semibold text-[#F2F3F5]">
              Studio Frame
            </span>
            <button
              type="button"
              data-testid="btn-frame-disable"
              onClick={() =>
                onChange({ ...config, enabled: !config.enabled })
              }
              className={`px-2 py-0.5 rounded-full text-[10.5px] font-semibold border transition-colors ${
                config.enabled
                  ? "bg-[#E2E8F0] text-[#0B0B0D] border-[#E2E8F0]"
                  : "bg-[#1A1A21] text-[#8E939E] border-[#2C2C36]"
              }`}
            >
              {config.enabled ? "ON" : "OFF"}
            </button>
          </div>

          <div>
            <p className="text-[10.5px] uppercase tracking-wider text-[#8E939E] mb-1.5">
              Backdrop
            </p>
            <div className="grid grid-cols-5 gap-1.5">
              {STUDIO_BACKDROPS.map((b) => {
                const active = config.backdrop === b.id;
                return (
                  <button
                    key={b.id}
                    type="button"
                    data-testid={`frame-backdrop-${b.id}`}
                    onClick={() =>
                      onChange({ ...config, enabled: true, backdrop: b.id })
                    }
                    title={b.label}
                    className={`flex flex-col items-center gap-1 p-1 rounded-lg border transition-colors ${
                      active
                        ? "border-[#E2E8F0] bg-[#1C1C23]"
                        : "border-[#25252E] hover:border-[#3A3A46]"
                    }`}
                  >
                    <span
                      className="w-full h-6 rounded-md border border-white/10"
                      style={{ background: b.cssBackground }}
                    />
                    <span className="text-[9.5px] text-[#B8BDC8] truncate w-full text-center">
                      {b.label.split(" ")[0]}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid grid-cols-3 gap-2 pt-0.5">
            <div>
              <p className="text-[10.5px] text-[#8E939E] mb-1">Padding</p>
              <div className="inline-flex w-full bg-[#0B0B0D] border border-[#24242C] rounded-lg p-0.5">
                {(["sm", "md", "lg"] as FramePaddingSize[]).map((sz) => (
                  <button
                    key={sz}
                    type="button"
                    data-testid={`frame-padding-${sz}`}
                    onClick={() =>
                      onChange({ ...config, enabled: true, padding: sz })
                    }
                    className={`flex-1 py-1 rounded text-[10.5px] font-semibold uppercase transition-colors ${
                      config.padding === sz
                        ? "bg-[#E2E8F0] text-[#0B0B0D]"
                        : "text-[#8E939E] hover:text-[#F2F3F5]"
                    }`}
                  >
                    {sz === "sm" ? "S" : sz === "md" ? "M" : "L"}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <p className="text-[10.5px] text-[#8E939E] mb-1">Radius</p>
              <div className="inline-flex w-full bg-[#0B0B0D] border border-[#24242C] rounded-lg p-0.5">
                {([0, 10, 16] as FrameCornerRadius[]).map((rad) => (
                  <button
                    key={rad}
                    type="button"
                    data-testid={`frame-radius-${rad}`}
                    onClick={() =>
                      onChange({ ...config, enabled: true, radius: rad })
                    }
                    className={`flex-1 py-1 rounded text-[10.5px] font-mono transition-colors ${
                      config.radius === rad
                        ? "bg-[#E2E8F0] text-[#0B0B0D] font-semibold"
                        : "text-[#8E939E] hover:text-[#F2F3F5]"
                    }`}
                  >
                    {rad}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <p className="text-[10.5px] text-[#8E939E] mb-1">Shadow</p>
              <button
                type="button"
                data-testid="btn-frame-shadow"
                onClick={() =>
                  onChange({
                    ...config,
                    enabled: true,
                    shadow: !config.shadow,
                  })
                }
                className={`w-full h-[26px] rounded-lg border text-[10.5px] font-semibold transition-colors ${
                  config.shadow
                    ? "bg-[#E2E8F0] text-[#0B0B0D] border-[#E2E8F0]"
                    : "bg-[#0B0B0D] text-[#8E939E] border-[#24242C]"
                }`}
              >
                {config.shadow ? "ON" : "OFF"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
