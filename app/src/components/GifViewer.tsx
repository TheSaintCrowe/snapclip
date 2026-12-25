import { Download, FolderOpen, Pin } from "lucide-react";
import type { ActiveCapture } from "../types/snapclip";
import { ViewerBar } from "./ViewerBar";

interface GifViewerProps {
  capture: ActiveCapture;
  copiedFlash: boolean;
  onBack: () => void;
  onCopy: () => void;
  onSave: () => void;
  onPin: () => void;
  onReveal: () => void;
}

export function GifViewer({ capture, copiedFlash, onBack, onCopy, onSave, onPin, onReveal }: GifViewerProps) {
  return (
    <main data-testid="gif-viewer" className="flex-1 min-h-0 bg-[#08080A] flex flex-col">
      <div className="flex-1 min-h-0 p-6 flex items-center justify-center">
        <img
          src={capture.dataUrl}
          alt={capture.name}
          data-testid="gif-viewer-image"
          draggable={false}
          className="max-w-full max-h-full object-contain rounded-lg border border-[#26262E]"
        />
      </div>
      <ViewerBar
        capture={capture}
        copiedFlash={copiedFlash}
        onBack={onBack}
        onCopy={onCopy}
        actions={[
          { id: "pin", label: "Pin on top", icon: Pin, run: onPin },
          { id: "reveal", label: "Show in folder", icon: FolderOpen, run: onReveal },
          { id: "save", label: "Save", icon: Download, run: onSave },
        ]}
      />
    </main>
  );
}
