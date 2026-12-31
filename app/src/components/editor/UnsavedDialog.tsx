import { useEffect, useRef } from "react";

interface UnsavedDialogProps {
  onSave: () => void;
  onDiscard: () => void;
  onKeepEditing: () => void;
}

export function UnsavedDialog({ onSave, onDiscard, onKeepEditing }: UnsavedDialogProps) {
  const boxRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        // Close after this key press is over, so the editor underneath still sees the dialog.
        window.setTimeout(onKeepEditing, 0);
        return;
      }
      if (e.key !== "Tab") return;
      // Keep Tab inside the dialog so it cannot reach the editor's buttons.
      e.preventDefault();
      const buttons = Array.from(boxRef.current?.querySelectorAll("button") ?? []);
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      const next = (at + (e.shiftKey ? buttons.length - 1 : 1)) % buttons.length;
      buttons[next]?.focus();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onKeepEditing]);

  return (
    <div
      data-testid="unsaved-modal"
      data-blocks-shortcuts
      className="fixed inset-0 z-[60] bg-black/50 flex items-center justify-center"
    >
      <div
        ref={boxRef}
        role="dialog"
        aria-modal="true"
        aria-label="Unsaved edits"
        className="w-[340px] rounded-xl bg-[#121215] border border-[#2A2A32] p-4 shadow-2xl"
      >
        <p className="text-[12px] font-medium text-[#E2E8F0] mb-1">Save your edits?</p>
        <p className="text-[12px] text-[#9498A0]">This picture has changes you haven't saved or copied.</p>
        <div className="flex items-center gap-2 mt-4">
          <button
            type="button"
            data-testid="unsaved-discard"
            onClick={onDiscard}
            className="h-7 px-3 rounded-lg text-[12px] text-[#9498A0] hover:text-white hover:bg-[#DC2626]"
          >
            Discard
          </button>
          <button
            type="button"
            data-testid="unsaved-keep"
            onClick={onKeepEditing}
            className="ml-auto h-7 px-3 rounded-lg text-[12px] text-[#9498A0] hover:text-[#F2F3F5]"
          >
            Keep editing
          </button>
          <button
            type="button"
            data-testid="unsaved-save"
            autoFocus
            onClick={onSave}
            className="h-7 px-3 rounded-lg bg-[#E2E8F0] text-[#0B0B0D] text-[12px] font-semibold"
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
