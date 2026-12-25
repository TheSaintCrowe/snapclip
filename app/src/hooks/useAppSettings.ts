import { useCallback, useEffect, useState } from "react";
import {
  getAppSettings,
  getSnippingToolStatus,
  pickSaveFolder,
  saveAppSettings,
  setShowTrayIcon,
  setSnippingToolReplacement,
  setStartWithWindows,
} from "../api/bridge";
import { DEFAULT_SETTINGS, type AppSettings, type SnippingToolStatus } from "../types/snapclip";

export function useAppSettings(showToast: (message: string) => void) {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [delaySecs, setDelaySecs] = useState(0);
  const [snippingStatus, setSnippingStatus] = useState<SnippingToolStatus>({
    enabled: false,
    active: false,
    supported: true,
    method: "WH_KEYBOARD_LL",
  });

  useEffect(() => {
    getAppSettings()
      .then((loaded) => {
        setSettings(loaded);
        setDelaySecs(loaded.defaultDelaySecs);
      })
      .catch(() => {});
    getSnippingToolStatus().then(setSnippingStatus).catch(() => {});
  }, []);

  const reloadSettings = useCallback(() => {
    getAppSettings().then(setSettings).catch(() => {});
  }, []);

  const saveSettings = useCallback(
    async (next: AppSettings): Promise<string | null> => {
      const before = settings;
      setSettings(next);
      try {
        setSettings(await saveAppSettings(next));
        return null;
      } catch (err) {
        setSettings(before);
        const hotkeysChanged = next.hotkeys !== before.hotkeys;
        if (!hotkeysChanged) showToast(`Failed to save settings: ${String(err)}`);
        return String(err);
      }
    },
    [settings, showToast]
  );

  const toggleSnippingTool = useCallback(
    async (enabled: boolean) => {
      try {
        setSnippingStatus(await setSnippingToolReplacement(enabled));
        setSettings((prev) => ({ ...prev, replaceSnippingTool: enabled }));
        showToast(enabled ? "Win+Shift+S now routes to SnapClip" : "Windows Snipping Tool restored");
      } catch (err) {
        showToast(`Could not update shortcut hook: ${String(err)}`);
      }
    },
    [showToast]
  );

  const toggleStartWithWindows = useCallback(
    async (enabled: boolean) => {
      try {
        const applied = await setStartWithWindows(enabled);
        setSettings((prev) => ({ ...prev, startWithWindows: applied }));
      } catch (err) {
        showToast(`Could not update startup setting: ${String(err)}`);
      }
    },
    [showToast]
  );

  const toggleTrayIcon = useCallback(
    async (enabled: boolean) => {
      try {
        setSettings(await setShowTrayIcon(enabled));
        showToast(enabled ? "System tray icon enabled" : "System tray icon hidden");
      } catch (err) {
        showToast(`Could not update tray setting: ${String(err)}`);
      }
    },
    [showToast]
  );

  const changeSaveFolder = useCallback(async () => {
    try {
      const folder = await pickSaveFolder();
      if (folder) {
        setSettings((prev) => ({ ...prev, capturesDir: folder }));
        showToast("Updated save folder");
      }
    } catch (err) {
      showToast(`Could not pick folder: ${String(err)}`);
    }
  }, [showToast]);

  return {
    settings,
    delaySecs,
    setDelaySecs,
    snippingStatus,
    reloadSettings,
    saveSettings,
    toggleSnippingTool,
    toggleStartWithWindows,
    toggleTrayIcon,
    changeSaveFolder,
  };
}
