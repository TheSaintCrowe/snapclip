interface TextDialogProps {
  editing: boolean;
  value: string;
  fontFamily: string;
  bold: boolean;
  onChange: (value: string) => void;
  onCancel: () => void;
  onDone: () => void;
}

export function TextDialog({ editing, value, fontFamily, bold, onChange, onCancel, onDone }: TextDialogProps) {
  return (
    <div className="fixed inset-0 z-30 bg-black/50 flex items-center justify-center">
      <div className="w-[340px] rounded-xl bg-[#121215] border border-[#2A2A32] p-4 shadow-2xl">
        <p className="text-[12px] font-medium text-[#E2E8F0] mb-2">{editing ? "Change Text" : "Add Text"}</p>
        <textarea
          data-testid="text-modal-input"
          autoFocus
          rows={3}
          onFocus={(e) => e.target.select()}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              onDone();
            }
            if (e.key === "Escape") {
              e.preventDefault();
              onCancel();
            }
          }}
          placeholder="Type here… Shift+Enter for a new line"
          style={{ fontFamily, fontWeight: bold ? 700 : 400 }}
          className="w-full px-3 py-2 resize-none rounded-lg bg-[#0B0B0D] border border-[#2A2A32] text-[13px] text-[#F2F3F5] focus:outline-none focus:border-[#E2E8F0]"
        />
        <div className="flex justify-end gap-2 mt-3">
          <button
            type="button"
            data-testid="text-modal-cancel"
            onClick={onCancel}
            className="h-7 px-3 rounded-lg text-[12px] text-[#9498A0] hover:text-[#F2F3F5]"
          >
            Cancel
          </button>
          <button
            type="button"
            data-testid="text-modal-commit"
            onClick={onDone}
            className="h-7 px-3 rounded-lg bg-[#E2E8F0] text-[#0B0B0D] text-[12px] font-semibold"
          >
            {editing ? "Done" : "Add"}
          </button>
        </div>
      </div>
    </div>
  );
}
