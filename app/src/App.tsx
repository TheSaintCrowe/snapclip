import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { TitleBar } from "./components/TitleBar";
import { CaptureLauncher } from "./components/CaptureLauncher";
import { AnnotationEditor } from "./components/AnnotationEditor";
import { GifViewer } from "./components/GifViewer";
import { VideoViewer } from "./components/VideoViewer";
import { RecordBar } from "./components/RecordBar";
import { HistoryDrawer } from "./components/HistoryDrawer";
import { UnsavedDialog } from "./components/editor/UnsavedDialog";
import { SettingsView } from "./components/SettingsView";
import { CaptureToast } from "./components/CaptureToast";
import { MicroToast } from "./components/MicroToast";
import { PinnedWindow } from "./components/PinnedWindow";
import {
  captureScreen,
  closeWindow,
  copyHistoryFile,
  createPinWindow,
  deleteHistoryItem,
  exportAnnotatedPng,
  listHistoryItems,
  loadHistoryCapture,
  onCloseRequest,
  onNativeEvent,
  pickSavePath,
  quitApp,
  revealInExplorer,
  revealWindow,
  runColorPick,
  runOcrCapture,
  saveCaptureFromToast,
  setAlwaysOnTop,
  startRecording,
  startScrollCapture,
  takePendingMainIntent,
  type CaptureResult,
} from "./api/bridge";
import { evictHistoryThumbnail } from "./components/HistoryThumb";
import { useAppSettings } from "./hooks/useAppSettings";
import { useEditor } from "./hooks/useEditor";
import { useImageDrop } from "./hooks/useImageDrop";
import { useShortcuts } from "./hooks/useShortcuts";
import { useToast } from "./hooks/useToast";
import { loadImage, pngBase64, readAsDataUrl } from "./utils/image";
import {
  DEFAULT_STUDIO_FRAME,
  type ActiveCapture,
  type AnnotationTool,
  type CaptureActionMode,
  type HistoryItem,
  type PowerToolMode,
} from "./types/snapclip";

const POWER_TOOL_NAMES: Record<PowerToolMode, string> = {
  record: "Record Video",
  eyedropper: "Pick Color",
  ocr: "Copy Text",
  scroll: "Scroll Capture",
};

export function App() {
  switch (new URLSearchParams(window.location.search).get("view")) {
    case "toast":
      return <CaptureToast />;
    case "micro-toast":
      return <MicroToast />;
    case "record-bar":
      return <RecordBar />;
    case "pin":
      return <PinnedWindow />;
    default:
      return <MainApp />;
  }
}

function MainApp() {
  const { toast, showToast } = useToast();
  const editor = useEditor(showToast);
  const { capture, open, setCapture, setFrameConfig, rememberImage, flatten } = editor;
  const { hasUnsavedEdits, pictureState, markSaved, openWithFrame } = editor;
  const { settings, delaySecs, reloadSettings, ...settingsActions } = useAppSettings(showToast);

  const [historyItems, setHistoryItems] = useState<HistoryItem[]>([]);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  // The video a GIF or trimmed video was just made from, so Back returns to it.
  const [madeFrom, setMadeFrom] = useState<ActiveCapture | null>(null);
  const [activeTool, setActiveTool] = useState<AnnotationTool>("arrow");
  const [pinned, setPinned] = useState(false);
  const [copiedFlash, setCopiedFlash] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const latestHistoryOpen = useRef(0);

  const refreshHistory = useCallback(() => {
    listHistoryItems().then(setHistoryItems).catch(() => {});
  }, []);

  useEffect(() => {
    refreshHistory();
    window.addEventListener("focus", refreshHistory);
    return () => window.removeEventListener("focus", refreshHistory);
  }, [refreshHistory]);

  // What to do once the user has answered "Save your edits?".
  const [waiting, setWaiting] = useState<{ run: () => void } | null>(null);

  // Set by the editor while its text box is open. Closes the box; true if that changed the picture.
  const commitTextRef = useRef<(() => boolean) | null>(null);

  /** Runs `action`, which replaces or closes the picture, asking first if that would lose edits. */
  const guard = useCallback(
    (action: () => void) => {
      // Text still in the Add Text box goes onto the picture first, so it counts and gets saved.
      const addedText = commitTextRef.current?.() ?? false;
      if (!addedText && !hasUnsavedEdits()) {
        setWaiting(null);
        action();
        return;
      }
      setWaiting({ run: action });
      revealWindow().catch(() => {});
    },
    [hasUnsavedEdits]
  );

  const openInEditor = useCallback(
    (next: ActiveCapture, afterOpen?: () => void) => {
      guard(() => {
        open(next);
        setMadeFrom(null);
        setSettingsOpen(false);
        setHistoryOpen(false);
        afterOpen?.();
      });
    },
    [guard, open]
  );

  const openImageFile = useCallback(
    async (file: File, fallbackName = "pasted-capture.png") => {
      if (!file.type.startsWith("image/")) {
        showToast("Only image files (PNG, JPG, WebP) can be annotated.");
        return;
      }
      try {
        const dataUrl = await readAsDataUrl(file);
        const img = await loadImage(dataUrl);
        guard(() => {
          open({
            name: file.name || fallbackName,
            width: img.width,
            height: img.height,
            byteSize: file.size,
            dataUrl,
            kind: "png",
          });
          setSettingsOpen(false);
        });
      } catch {
        showToast("That image could not be opened");
      }
    },
    [guard, open, showToast]
  );

  const announcePaste = useCallback(() => showToast("Image pasted into editor"), [showToast]);
  useImageDrop(openImageFile, announcePaste);

  const handleCopy = useCallback(async () => {
    if (!capture) return;
    try {
      if (capture.kind === "png") {
        const exported = pictureState();
        const flattened = await flatten(capture);
        const result = await exportAnnotatedPng({
          pngBase64: pngBase64(flattened.dataUrl),
          redactions: [],
          copyToClipboard: true,
          saveToHistory: false,
        });
        if (!result.copied) throw new Error("Windows did not take the picture");
        markSaved(exported);
        showToast("Copied PNG to clipboard");
      } else {
        if (!capture.path) return;
        await copyHistoryFile(capture.path);
      }
      setCopiedFlash(true);
      window.setTimeout(() => setCopiedFlash(false), 1600);
    } catch (err) {
      setCopiedFlash(false);
      showToast(`Copy failed: ${String(err)}`);
    }
  }, [capture, flatten, markSaved, pictureState, showToast]);

  /** True only when a PNG really was written. */
  const handleSave = useCallback(async (): Promise<boolean> => {
    if (!capture) return false;
    try {
      if (capture.kind !== "png") {
        if (capture.id && (await saveCaptureFromToast(capture.id))) {
          showToast(capture.kind === "gif" ? "Saved GIF" : "Saved video");
        }
        return false;
      }
      const exported = pictureState();
      const flattened = await flatten(capture);
      const destPath = await pickSavePath(capture.name, "png");
      if (!destPath) return false;
      await exportAnnotatedPng({
        pngBase64: pngBase64(flattened.dataUrl),
        redactions: [],
        copyToClipboard: false,
        saveToHistory: true,
        destPath,
      });
      markSaved(exported);
      refreshHistory();
      showToast("Saved PNG");
      return true;
    } catch (err) {
      showToast(`Save failed: ${String(err)}`);
      return false;
    }
  }, [capture, flatten, markSaved, pictureState, refreshHistory, showToast]);

  const handleOpenHistoryItem = useCallback(
    async (item: HistoryItem) => {
      const request = ++latestHistoryOpen.current;
      try {
        const loaded = await loadHistoryCapture(item.id);
        const img = await loadImage(loaded.dataUrl);
        if (request !== latestHistoryOpen.current) return;
        const next: ActiveCapture = {
          id: loaded.id,
          path: loaded.filePath,
          name: loaded.filename,
          width: loaded.width || img.naturalWidth,
          height: loaded.height || img.naturalHeight,
          byteSize: loaded.byteSize,
          dataUrl: loaded.dataUrl,
          kind: loaded.kind,
        };
        openInEditor(next, () => {
          rememberImage(img, loaded.dataUrl);
          openWithFrame(DEFAULT_STUDIO_FRAME);
        });
      } catch (err) {
        if (request !== latestHistoryOpen.current) return;
        const reason = String(err).replace(/^Error:\s*/, "");
        showToast(`Couldn't open ${item.filename}: ${reason}`);
        refreshHistory();
      }
    },
    [openInEditor, openWithFrame, refreshHistory, rememberImage, showToast]
  );

  const openResult = useCallback(
    ({ item, dataUrl }: CaptureResult) => {
      openInEditor({
        id: item.id,
        path: item.path,
        name: item.filename,
        width: item.width,
        height: item.height,
        byteSize: item.byteSize,
        dataUrl,
        kind: item.kind,
      });
    },
    [openInEditor]
  );

  const backFromResult = useCallback(() => {
    setMadeFrom(null);
    if (madeFrom) setCapture(madeFrom);
    else guard(() => open(null));
  }, [guard, madeFrom, open, setCapture]);

  const handlePowerTool = useCallback(
    async (tool: PowerToolMode) => {
      try {
        if (tool === "record") {
          await startRecording();
        } else if (tool === "eyedropper") {
          await runColorPick();
        } else if (tool === "ocr") {
          await runOcrCapture();
        } else {
          const result = await startScrollCapture();
          if (!result) return;
          refreshHistory();
          if (settings.afterCaptureAction === "editor") openResult(result);
        }
      } catch (err) {
        showToast(`${POWER_TOOL_NAMES[tool]} didn't work: ${String(err)}`);
      }
    },
    [openResult, refreshHistory, settings.afterCaptureAction, showToast]
  );

  const handleCapture = useCallback(
    async (mode: CaptureActionMode) => {
      try {
        const result = await captureScreen(mode, delaySecs);
        if (!result) return;
        setHistoryItems((prev) => [result.item, ...prev.filter((x) => x.id !== result.item.id)]);
        if (settings.afterCaptureAction !== "editor") return;
        openResult(result);
        if (result.copiedToClipboard) showToast("Captured & copied to clipboard");
      } catch (err) {
        showToast(`Capture failed: ${String(err)}`);
      }
    },
    [delaySecs, openResult, settings.afterCaptureAction, showToast]
  );

  useEffect(() => {
    const takeIntent = () => {
      takePendingMainIntent()
        .then((intent) => {
          if (intent?.openCapture) {
            const { filename, sizeBytes, previewDataUrl, id, path, width, height, kind } = intent.openCapture;
            openInEditor({ id, path, name: filename, width, height, byteSize: sizeBytes, dataUrl: previewDataUrl, kind });
          } else if (intent?.openView === "settings") {
            setSettingsOpen(true);
          }
        })
        .catch(() => {});
    };
    takeIntent();
    const stopIntent = onNativeEvent("snapclip:main-intent", takeIntent);
    const stopHistory = onNativeEvent("snapclip:history-updated", () => {
      refreshHistory();
      reloadSettings();
    });
    return () => {
      stopIntent();
      stopHistory();
    };
  }, [openInEditor, refreshHistory, reloadSettings]);

  const shortcuts = useMemo(
    () => ({
      editing: capture !== null && !settingsOpen,
      onEscape: () => {
        setHistoryOpen(false);
        setSettingsOpen(false);
      },
      onToggleHistory: () => setHistoryOpen((o) => !o),
      onToggleSettings: () => setSettingsOpen((o) => !o),
      onUndo: editor.undo,
      onRedo: editor.redo,
      onCopy: () => void handleCopy(),
      onSave: () => void handleSave(),
      onPickTool: setActiveTool,
    }),
    [capture, settingsOpen, editor.undo, editor.redo, handleCopy, handleSave]
  );
  useShortcuts(shortcuts);

  const handleTogglePin = useCallback(async () => {
    if (!capture) {
      setPinned(!pinned);
      await setAlwaysOnTop(!pinned);
      return;
    }
    try {
      if (capture.kind === "gif") {
        await createPinWindow(capture);
        return;
      }
      const { dataUrl, width, height } = await flatten(capture);
      await createPinWindow({ id: capture.id, name: capture.name, dataUrl, width, height });
      showToast("Pinned floating screenshot on top");
    } catch (err) {
      showToast(`Pin failed: ${String(err)}`);
    }
  }, [capture, flatten, pinned, showToast]);

  const closeCapture = useCallback(() => guard(() => open(null)), [guard, open]);

  const askThenCloseWindow = useCallback(
    () => guard(() => void closeWindow().catch((err) => showToast(`Couldn't close: ${String(err)}`))),
    [guard, showToast]
  );
  useEffect(() => onCloseRequest(askThenCloseWindow), [askThenCloseWindow]);

  const keepEditing = useCallback(() => setWaiting(null), []);

  const revealFile = useCallback(
    (path: string | undefined) => {
      if (!path) return;
      revealInExplorer(path).catch((err) => showToast(`Couldn't show the file: ${String(err)}`));
    },
    [showToast]
  );

  const titleText = settingsOpen ? "SnapClip — Settings" : (capture?.name ?? "SnapClip");

  return (
    <div className="h-screen w-screen flex flex-col bg-[#0B0B0D] text-[#F2F3F5] overflow-hidden">
      <input
        ref={fileInputRef}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        data-testid="hidden-file-input"
        className="hidden"
        onChange={(e) => {
          const f = e.target.files?.[0];
          if (f) void openImageFile(f, f.name);
          e.target.value = "";
        }}
      />

      <TitleBar
        titleText={titleText}
        historyCount={historyItems.length}
        historyOpen={historyOpen}
        settingsOpen={settingsOpen}
        onToggleHistory={() => setHistoryOpen((o) => !o)}
        onToggleSettings={() => setSettingsOpen((o) => !o)}
        onClose={askThenCloseWindow}
      />

      {settingsOpen ? (
        <SettingsView
          settings={settings}
          snippingStatus={settingsActions.snippingStatus}
          onBack={() => setSettingsOpen(false)}
          onSaveSettings={settingsActions.saveSettings}
          onToggleSnippingTool={(enabled) => void settingsActions.toggleSnippingTool(enabled)}
          onToggleStartWithWindows={(enabled) => void settingsActions.toggleStartWithWindows(enabled)}
          onToggleShowTrayIcon={(enabled) => void settingsActions.toggleTrayIcon(enabled)}
          onQuitApp={() => void quitApp()}
          onPickSaveFolder={() => void settingsActions.changeSaveFolder()}
        />
      ) : capture?.kind === "gif" ? (
        <GifViewer
          capture={capture}
          copiedFlash={copiedFlash}
          onBack={backFromResult}
          onCopy={() => void handleCopy()}
          onSave={() => void handleSave()}
          onPin={() => void handleTogglePin()}
          onReveal={() => revealFile(capture.path)}
        />
      ) : capture?.kind === "mp4" ? (
        <VideoViewer
          key={capture.id}
          capture={capture}
          settings={settings}
          copiedFlash={copiedFlash}
          onBack={backFromResult}
          onCopy={() => void handleCopy()}
          onSave={() => void handleSave()}
          onReveal={() => revealFile(capture.path)}
          onSaveSettings={settingsActions.saveSettings}
          onGifMade={(res) => {
            openResult(res);
            setMadeFrom(capture);
            showToast(res.copiedToClipboard ? "GIF saved & copied" : "GIF saved");
          }}
          onTrimMade={(res) => {
            openResult(res);
            setMadeFrom(capture);
            showToast(res.copiedToClipboard ? "Trimmed video saved & copied" : "Trimmed video saved");
          }}
          onError={showToast}
        />
      ) : capture ? (
        <AnnotationEditor
          capture={capture}
          annotations={editor.annotations}
          activeTool={activeTool}
          cropBox={editor.cropBox}
          canUndo={editor.canUndo}
          canRedo={editor.canRedo}
          defaultBlurStrength={settings.defaultBlurStrength}
          pinned={pinned}
          copiedFlash={copiedFlash}
          frameConfig={editor.frameConfig}
          commitTextRef={commitTextRef}
          onFrameConfigChange={setFrameConfig}
          onToolChange={setActiveTool}
          onAnnotationsChange={editor.changeAnnotations}
          onCropBoxChange={editor.setCropBox}
          onApplyCrop={(override) => void editor.applyCrop(override)}
          onRotate90={() => void editor.rotate()}
          onUndo={editor.undo}
          onRedo={editor.redo}
          onImageLoaded={rememberImage}
          onCopy={() => void handleCopy()}
          onSave={() => void handleSave()}
          onTogglePin={() => void handleTogglePin()}
          onDeleteCapture={closeCapture}
          onNewCapture={(mode) => void handleCapture(mode)}
          onOpenFilePicker={() => fileInputRef.current?.click()}
        />
      ) : (
        <CaptureLauncher
          settings={settings}
          delaySecs={delaySecs}
          historyItems={historyItems}
          onDelayChange={settingsActions.setDelaySecs}
          onCapture={(mode) => void handleCapture(mode)}
          onPowerTool={(tool) => void handlePowerTool(tool)}
          onOpenFilePicker={() => fileInputRef.current?.click()}
          onOpenHistoryItem={(item) => void handleOpenHistoryItem(item)}
        />
      )}

      <HistoryDrawer
        open={historyOpen}
        items={historyItems}
        onClose={() => setHistoryOpen(false)}
        onOpenItem={(item) => void handleOpenHistoryItem(item)}
        onDeleteItem={(id) => {
          evictHistoryThumbnail(id);
          void deleteHistoryItem(id)
            .then(() => {
              setHistoryItems((prev) => prev.filter((x) => x.id !== id));
            })
            .catch((err) => showToast(`Delete failed: ${String(err)}`));
        }}
        onCopyFile={(item) => {
          void copyHistoryFile(item.path)
            .then(() => showToast("Copied to clipboard"))
            .catch((err) => showToast(`Copy failed: ${String(err)}`));
        }}
        onRevealFile={(item) => revealFile(item.path)}
      />

      {waiting && (
        <UnsavedDialog
          onSave={() => {
            const { run } = waiting;
            setWaiting(null);
            void handleSave().then((didSave) => {
              if (didSave) run();
            });
          }}
          onDiscard={() => {
            const { run } = waiting;
            setWaiting(null);
            run();
          }}
          onKeepEditing={keepEditing}
        />
      )}

      {toast && (
        <div
          data-testid="toast"
          className="fixed bottom-16 left-1/2 -translate-x-1/2 z-50 px-3.5 py-1.5 rounded-full bg-[#18181E] border border-[#32323D] text-[12px] text-[#E2E8F0] shadow-xl pointer-events-none"
        >
          {toast}
        </div>
      )}
    </div>
  );
}
