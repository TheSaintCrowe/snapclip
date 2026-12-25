import { useEffect } from "react";

export function useImageDrop(onImage: (file: File, fallbackName?: string) => void, onPasted: () => void) {
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      const items = Array.from(e.clipboardData?.items ?? []);
      for (const item of items) {
        const file = item.type.startsWith("image/") ? item.getAsFile() : null;
        if (file) {
          e.preventDefault();
          onImage(file, "clipboard-capture.png");
          onPasted();
          return;
        }
      }
    };
    const onDragOver = (e: DragEvent) => e.preventDefault();
    const onDrop = (e: DragEvent) => {
      e.preventDefault();
      const file = e.dataTransfer?.files?.[0];
      if (file) onImage(file, file.name);
    };

    window.addEventListener("paste", onPaste);
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("paste", onPaste);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("drop", onDrop);
    };
  }, [onImage, onPasted]);
}
