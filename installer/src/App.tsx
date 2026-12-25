import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  Check,
  FolderOpen,
  Lock,
  Minus,
  Trash2,
  X,
} from "lucide-react";
import { version } from "../package.json";

type Stage =
  | "welcome"
  | "installing"
  | "complete"
  | "uninstall"
  | "uninstalling"
  | "uninstalled"
  | "error";

type InstallMode = "install" | "update" | "repair" | "downgrade";

interface InstallerConfig {
  version: string;
  mode: InstallMode | "uninstall";
  installedVersion?: string | null;
  defaultInstallDir: string;
  existingInstallDir?: string | null;
  uninstallDir: string;
}

interface InstallResult {
  installDir: string;
  exePath: string;
  shortcutsCreated: string[];
  manifestPath: string;
}

interface UninstallResult {
  installDir: string;
  filesRemoved: number;
  shortcutsRemoved: number;
  dirsRemoved: number;
  registryRemoved: boolean;
}

function Mark({ size = 18 }: { size?: number }) {
  return (
    <img src="./snapclip.png" alt="" draggable={false} width={size} height={size} className="shrink-0" />
  );
}

function ToggleRow({
  id,
  label,
  description,
  checked,
  onChange,
  compact = false,
}: {
  id: string;
  label: string;
  description: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  compact?: boolean;
}) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      data-testid={id}
      onClick={() => onChange(!checked)}
      className={
        "w-full flex items-center justify-between gap-3 px-3.5 text-left hover:bg-hover/50 transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent " +
        (compact ? "py-1.5" : "py-2.5")
      }
    >
      <div className="min-w-0">
        <div className="text-[13px] font-medium text-ink leading-tight">{label}</div>
        <div className="text-[11px] text-muted mt-0.5 truncate">{description}</div>
      </div>
      <span
        className={
          "w-4 h-4 rounded-[4px] border flex items-center justify-center shrink-0 transition-colors " +
          (checked
            ? "bg-accent border-accent text-[#0B0B0D]"
            : "bg-app border-line text-transparent")
        }
      >
        <Check className="w-3 h-3 stroke-[3]" />
      </span>
    </button>
  );
}

function StepDots({ activeIndex }: { activeIndex: 0 | 1 | 2 }) {
  return (
    <div className="flex items-center gap-1.5" aria-label="Setup progress">
      {[0, 1, 2].map((idx) => (
        <span
          key={idx}
          className={
            "h-1.5 rounded-full transition-all " +
            (idx === activeIndex
              ? "w-4 bg-accent"
              : idx < activeIndex
                ? "w-1.5 bg-accent/45"
                : "w-1.5 bg-line")
          }
        />
      ))}
    </div>
  );
}

export function App() {
  const [config, setConfig] = useState<InstallerConfig>({
    version,
    mode: "install",
    defaultInstallDir: "",
    uninstallDir: "",
  });

  const [stage, setStage] = useState<Stage>("welcome");
  const [installDir, setInstallDir] = useState("");
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [startMenuShortcut, setStartMenuShortcut] = useState(true);
  const [confirmDowngrade, setConfirmDowngrade] = useState(false);
  const [progress, setProgress] = useState({ step: "Preparing...", percent: 0 });
  const [installResult, setInstallResult] = useState<InstallResult | null>(null);
  const [uninstallResult, setUninstallResult] = useState<UninstallResult | null>(null);
  const [errorMessage, setErrorMessage] = useState("");
  const [appOpen, setAppOpen] = useState(false);

  useEffect(() => {
    void invoke<InstallerConfig>("get_installer_config").then((loaded) => {
      setConfig(loaded);
      setInstallDir(loaded.defaultInstallDir);
      if (loaded.mode === "uninstall") setStage("uninstall");
    });
    const listening = listen<{ step: string; percent: number }>("install-progress", (event) => {
      setProgress(event.payload);
    });
    return () => {
      void listening.then((stop) => stop());
    };
  }, []);

  const mode: InstallMode = config.mode === "uninstall" ? "install" : config.mode;
  const isLockedDir = mode !== "install";
  const isTight = mode === "downgrade" || appOpen;
  const isDowngradeBlocked = mode === "downgrade" && !confirmDowngrade;

  function handleMinimize() {
    void getCurrentWindow().minimize();
  }

  function handleClose() {
    void getCurrentWindow().close();
  }

  async function handleBrowse() {
    if (isLockedDir) return;
    const chosen = await open({ directory: true, defaultPath: installDir });
    if (typeof chosen === "string" && chosen.length > 0) {
      const trimmed = chosen.replace(/[\\/]+$/, "");
      setInstallDir(/[\\/]snapclip$/i.test(trimmed) ? trimmed : `${trimmed}\\SnapClip`);
    }
  }

  async function handleStartInstall() {
    if (isDowngradeBlocked) return;
    setAppOpen(false);
    setStage("installing");
    setProgress({ step: "Verifying payload integrity (SHA-256)...", percent: 15 });
    try {
      const result = await invoke<InstallResult>("run_install", {
        options: { installDir, desktopShortcut, startMenuShortcut },
      });
      setInstallResult(result);
      setProgress({ step: "Installation complete", percent: 100 });
      setStage("complete");
    } catch (err) {
      showFailure(err, "welcome");
    }
  }

  function showFailure(err: unknown, retryStage: Stage) {
    const message = err instanceof Error ? err.message : String(err);
    if (message === "APP_OPEN") {
      setAppOpen(true);
      setStage(retryStage);
      return;
    }
    setErrorMessage(message);
    setStage("error");
  }

  async function handleStartUninstall() {
    setAppOpen(false);
    setStage("uninstalling");
    setProgress({ step: "Removing SnapClip files...", percent: 45 });
    try {
      const result = await invoke<UninstallResult>("run_uninstall", { installDir: config.uninstallDir });
      setUninstallResult(result);
      setStage("uninstalled");
    } catch (err) {
      showFailure(err, "uninstall");
    }
  }

  async function handleLaunch() {
    if (installResult) {
      await invoke("launch_installed_app", { exePath: installResult.exePath });
    }
    handleClose();
  }

  const appOpenNotice = appOpen && (
    <div
      role="alert"
      data-testid="app-open-notice"
      className="bg-[#F59E0B]/10 border border-[#F59E0B]/40 rounded-lg px-3 py-2 flex items-start gap-2.5"
    >
      <AlertTriangle className="w-4 h-4 text-[#FBBF24] shrink-0 mt-0.5" />
      <p className="text-[11.5px] leading-snug text-[#FDE68A]">
        SnapClip is still running in the background. Open SnapClip, click “Quit SnapClip” at the
        bottom, then press the button here again.
      </p>
    </div>
  );

  const ctaLabel =
    mode === "update"
      ? `Update to v${config.version}`
      : mode === "repair"
        ? `Repair v${config.version}`
        : mode === "downgrade"
          ? `Downgrade to v${config.version}`
          : `Install SnapClip`;

  return (
    <div className="w-[640px] h-[440px] bg-app text-ink flex flex-col border border-line overflow-hidden">
      <header
        data-tauri-drag-region
        className="h-[38px] shrink-0 bg-panel border-b border-line px-4 flex items-center justify-between"
      >
        <div className="flex items-center gap-2" data-tauri-drag-region>
          <Mark size={16} />
          <span className="text-[12px] font-semibold tracking-[-0.01em] text-ink">
            SnapClip Setup
          </span>
          <span className="text-[11px] font-mono text-muted">v{config.version}</span>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label="Minimize"
            onClick={handleMinimize}
            className="w-7 h-7 rounded flex items-center justify-center text-muted hover:text-ink hover:bg-hover transition-colors"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            aria-label="Close"
            onClick={handleClose}
            className="w-7 h-7 rounded flex items-center justify-center text-muted hover:text-ink hover:bg-hover transition-colors"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      <main className={`flex-1 min-h-0 px-7 flex flex-col justify-between ${isTight ? "py-3.5" : "py-5"}`}>
        {stage === "welcome" && (
          <>
            <div className={`flex flex-col ${isTight ? "gap-2.5" : "gap-3.5"}`}>
              <div className="flex items-start justify-between gap-3">
                <div>
                  <h1 className="text-[18px] font-semibold tracking-[-0.02em] text-ink leading-snug">
                    {mode === "update"
                      ? "Update SnapClip"
                      : mode === "repair"
                        ? "Repair SnapClip"
                        : mode === "downgrade"
                          ? "Older Version Detected"
                          : "Install SnapClip"}
                  </h1>
                  <p className="text-[12px] text-muted mt-0.5">
                    Screenshots, recordings and quick edits · Works offline
                  </p>
                </div>

                {mode === "update" && (
                  <span
                    data-testid="mode-pill-update"
                    className="shrink-0 px-2.5 py-1 rounded-full bg-accent/15 border border-accent/45 text-accent text-[11px] font-medium font-mono"
                  >
                    Update v{config.installedVersion} → v{config.version}
                  </span>
                )}
                {mode === "repair" && (
                  <span
                    data-testid="mode-pill-repair"
                    className="shrink-0 px-2.5 py-1 rounded-full bg-elevated border border-line text-ink text-[11px] font-medium font-mono"
                  >
                    Repair v{config.version}
                  </span>
                )}
                {mode === "downgrade" && (
                  <span
                    data-testid="mode-pill-downgrade"
                    className="shrink-0 px-2.5 py-1 rounded-full bg-[#F59E0B]/15 border border-[#F59E0B]/45 text-[#FBBF24] text-[11px] font-medium font-mono"
                  >
                    Downgrade v{config.installedVersion} → v{config.version}
                  </span>
                )}
              </div>

              {mode === "downgrade" && (
                <div
                  data-testid="downgrade-gate"
                  className="bg-[#F59E0B]/10 border border-[#F59E0B]/40 rounded-lg px-3 py-2 flex items-start gap-2.5"
                >
                  <AlertTriangle className="w-4 h-4 text-[#FBBF24] shrink-0 mt-0.5" />
                  <div className="flex-1 min-w-0">
                    <div className="text-[12px] font-medium text-[#FDE68A]">
                      Newer version v{config.installedVersion} is already installed.
                    </div>
                    <button
                      type="button"
                      role="checkbox"
                      aria-checked={confirmDowngrade}
                      onClick={() => setConfirmDowngrade((v) => !v)}
                      className="mt-1.5 inline-flex items-center gap-2 text-[11px] text-[#FDE68A]/90 hover:text-white"
                    >
                      <span
                        className={
                          "w-3.5 h-3.5 rounded-[3px] border flex items-center justify-center " +
                          (confirmDowngrade
                            ? "bg-[#F59E0B] border-[#F59E0B] text-[#0B0B0D]"
                            : "bg-app border-[#F59E0B]/60 text-transparent")
                        }
                      >
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                      </span>
                      <span>I understand — replace v{config.installedVersion} with v{config.version}</span>
                    </button>
                  </div>
                </div>
              )}

              {appOpenNotice}

              <div className="flex flex-col gap-1.5">
                <div className="flex items-center justify-between">
                  <label className="text-[11px] font-medium uppercase tracking-wider text-muted">
                    Install Location
                  </label>
                  {isLockedDir && (
                    <span className="inline-flex items-center gap-1 text-[10px] text-dim">
                      <Lock className="w-3 h-3" />
                      Locked to existing install
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={installDir}
                    readOnly={isLockedDir}
                    onChange={(e) => setInstallDir(e.target.value)}
                    className="flex-1 h-9 px-3 rounded-md bg-panel border border-line text-[12px] font-mono text-ink/95 focus:outline-none focus:border-accent/60 disabled:opacity-60"
                  />
                  <button
                    type="button"
                    disabled={isLockedDir}
                    onClick={handleBrowse}
                    className="h-9 px-3 rounded-md bg-elevated border border-line text-[12px] font-medium text-ink hover:bg-hover disabled:opacity-40 flex items-center gap-1.5 transition-colors"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-muted" />
                    <span>Browse</span>
                  </button>
                </div>
              </div>

              <div className="bg-panel border border-line rounded-lg divide-y divide-line-subtle overflow-hidden">
                <ToggleRow
                  id="toggle-desktop"
                  label="Create Desktop shortcut"
                  description="Quick launch SnapClip from your desktop"
                  checked={desktopShortcut}
                  onChange={setDesktopShortcut}
                  compact={isTight}
                />
                <ToggleRow
                  id="toggle-startmenu"
                  label="Add to Start Menu"
                  description="Register SnapClip in Windows Start Menu & Uninstall list"
                  checked={startMenuShortcut}
                  onChange={setStartMenuShortcut}
                  compact={isTight}
                />
              </div>
            </div>

            <div className="pt-2 flex items-center justify-between">
              <StepDots activeIndex={0} />
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleClose}
                  className="h-9 px-4 rounded-md bg-elevated border border-line text-[12px] font-medium text-muted hover:text-ink hover:bg-hover transition-colors"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  data-testid="btn-install-cta"
                  disabled={isDowngradeBlocked}
                  onClick={handleStartInstall}
                  className="h-9 px-4 rounded-md bg-accent text-[#0B0B0D] text-[12px] font-semibold hover:bg-white disabled:opacity-35 flex items-center gap-1.5 transition-colors"
                >
                  <span>{ctaLabel}</span>
                  <ArrowRight className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </>
        )}

        {stage === "installing" && (
          <div className="flex-1 flex flex-col justify-center gap-4">
            <div>
              <h2 className="text-[16px] font-semibold text-ink">Installing SnapClip v{config.version}</h2>
              <p className="text-[12px] text-muted mt-1">{progress.step}</p>
            </div>
            <div className="w-full h-2 rounded-full bg-track overflow-hidden border border-line">
              <div
                className="h-full bg-accent transition-all duration-200"
                style={{ width: `${progress.percent}%` }}
              />
            </div>
            <div className="flex items-center justify-between text-[11px] font-mono text-muted">
              <StepDots activeIndex={1} />
              <span>{progress.percent}%</span>
            </div>
          </div>
        )}

        {stage === "complete" && (
          <div className="flex-1 flex flex-col justify-between">
            <div className="mt-6 flex flex-col items-start gap-3">
              <div className="w-10 h-10 rounded-full bg-accent text-[#0B0B0D] flex items-center justify-center">
                <Check className="w-5 h-5 stroke-[2.5]" />
              </div>
              <h2 className="text-[18px] font-semibold text-ink">SnapClip v{config.version} is ready</h2>
              <p className="text-[12px] text-muted font-mono">
                Installed to {installResult?.installDir ?? installDir}
              </p>
            </div>
            <div className="flex items-center justify-between">
              <StepDots activeIndex={2} />
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleClose}
                  className="h-9 px-4 rounded-md bg-elevated border border-line text-[12px] font-medium text-muted hover:text-ink"
                >
                  Close
                </button>
                <button
                  type="button"
                  onClick={handleLaunch}
                  className="h-9 px-4 rounded-md bg-accent text-[#0B0B0D] text-[12px] font-semibold hover:bg-white flex items-center gap-1.5"
                >
                  <span>Launch SnapClip</span>
                  <ArrowRight className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </div>
        )}

        {stage === "uninstall" && (
          <div className="flex-1 flex flex-col justify-between">
            <div className="mt-4 flex flex-col gap-3">
              <div className="w-10 h-10 rounded-full bg-danger/15 border border-danger/40 text-danger flex items-center justify-center">
                <Trash2 className="w-5 h-5" />
              </div>
              <h2 className="text-[18px] font-semibold text-ink">Uninstall SnapClip?</h2>
              <p className="text-[12px] text-muted">
                Removes application binaries, shortcuts, and registry entries from{" "}
                <span className="font-mono text-ink">{config.uninstallDir}</span>. Your local captures remain untouched.
              </p>
              {appOpenNotice}
            </div>
            <div className="flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={handleClose}
                className="h-9 px-4 rounded-md bg-elevated border border-line text-[12px] font-medium text-muted hover:text-ink"
              >
                Cancel
              </button>
              <button
                type="button"
                data-testid="btn-uninstall"
                onClick={handleStartUninstall}
                className="h-9 px-4 rounded-md bg-danger text-white text-[12px] font-semibold hover:bg-red-500"
              >
                Uninstall
              </button>
            </div>
          </div>
        )}

        {stage === "uninstalling" && (
          <div className="flex-1 flex flex-col justify-center gap-3">
            <h2 className="text-[16px] font-semibold text-ink">Removing SnapClip...</h2>
            <p className="text-[12px] text-muted">{progress.step}</p>
          </div>
        )}

        {stage === "uninstalled" && (
          <div className="flex-1 flex flex-col justify-between">
            <div className="mt-6 flex flex-col gap-2">
              <h2 className="text-[18px] font-semibold text-ink">SnapClip removed</h2>
              <p className="text-[12px] text-muted">
                Removed {uninstallResult?.filesRemoved ?? 0} files and {uninstallResult?.shortcutsRemoved ?? 0} shortcuts.
              </p>
            </div>
            <div className="flex justify-end">
              <button
                type="button"
                onClick={handleClose}
                className="h-9 px-4 rounded-md bg-accent text-[#0B0B0D] text-[12px] font-semibold"
              >
                Finish
              </button>
            </div>
          </div>
        )}

        {stage === "error" && (
          <div className="flex-1 flex flex-col justify-between">
            <div className="mt-6 flex flex-col gap-2">
              <div className="flex items-center gap-2"><AlertCircle className="w-5 h-5 text-danger shrink-0" /><h2 className="text-[18px] font-semibold text-danger">Setup encountered an error</h2></div>
              <p className="text-[12px] text-muted break-words">{errorMessage || "An unexpected error occurred."}</p>
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setStage(config.mode === "uninstall" ? "uninstall" : "welcome")}
                className="h-9 px-4 rounded-md bg-elevated border border-line text-[12px] font-medium text-muted hover:text-ink"
              >
                Back
              </button>
              <button
                type="button"
                onClick={handleClose}
                className="h-9 px-4 rounded-md bg-accent text-[#0B0B0D] text-[12px] font-semibold"
              >
                Close
              </button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
