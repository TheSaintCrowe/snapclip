import { Copy, FolderOpen, Trash2, X } from "lucide-react";
import { HistoryThumb } from "./HistoryThumb";
import type { HistoryItem } from "../types/snapclip";

interface HistoryDrawerProps {
  open: boolean;
  items: HistoryItem[];
  onClose: () => void;
  onOpenItem: (item: HistoryItem) => void;
  onDeleteItem: (id: string) => void;
  onCopyFile: (item: HistoryItem) => void;
  onRevealFile: (item: HistoryItem) => void;
}

function formatSize(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

export function HistoryDrawer({
  open,
  items,
  onClose,
  onOpenItem,
  onDeleteItem,
  onCopyFile,
  onRevealFile,
}: HistoryDrawerProps) {
  const openRow = (item: HistoryItem) => {
    onOpenItem(item);
    onClose();
  };

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-40 flex justify-end">
      <div className="flex-1 bg-black/45 backdrop-blur-[1px]" onClick={onClose} />
      <aside
        data-testid="history-drawer"
        className="w-[360px] h-full bg-[#121215] border-l border-[#27272A] shadow-2xl flex flex-col"
      >
        <div className="h-11 px-4 border-b border-[#24242C] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span className="text-[13px] font-semibold text-[#F2F3F5]">History</span>
            <span className="text-[11px] text-[#8E939E] tabular-nums">({items.length})</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close history"
            className="w-7 h-7 rounded-lg flex items-center justify-center text-[#8E939E] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-3 space-y-2">
          {items.length === 0 ? (
            <div className="h-full flex flex-col items-center justify-center text-center px-6">
              <p className="text-[13px] font-medium text-[#D4D6DC] mb-1">No captures yet</p>
              <p className="text-[12px] text-[#7A7F8A]">
                Screenshots you take or save appear here automatically.
              </p>
            </div>
          ) : (
            items.map((item) => (
              <div
                key={item.id}
                className="rounded-xl bg-[#16161B] border border-[#26262E] hover:border-[#3A3A46] p-2.5 transition-colors"
              >
                <div
                  className="flex gap-2.5 cursor-pointer"
                  data-testid="history-row"
                  onClick={(e) => {
                    if ((e.target as HTMLElement).closest("[data-history-action]")) return;
                    openRow(item);
                  }}
                >
                  <button
                    type="button"
                    className="w-20 h-14 shrink-0 rounded-lg bg-[#0B0B0D] border border-[#24242C] overflow-hidden flex items-center justify-center"
                  >
                    <HistoryThumb item={item} />
                  </button>
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="text-[12px] font-medium text-[#F2F3F5] truncate">
                        {item.filename}
                      </span>
                      <span className="px-1.5 py-0.5 rounded bg-[#22222A] text-[10px] uppercase text-[#A0A5B1]">
                        {item.kind}
                      </span>
                    </div>
                    <p className="text-[11px] text-[#8E939E] tabular-nums mt-0.5">
                      {item.width} × {item.height} · {formatSize(item.byteSize)}
                    </p>
                    <div className="flex items-center gap-1 mt-1.5">
                      <button
                        type="button"
                        data-history-action="true"
                        onClick={() => onCopyFile(item)}
                        title="Copy"
                        className="h-6 px-2 rounded bg-[#1E1E25] hover:bg-[#282832] text-[11px] text-[#D4D6DC] flex items-center gap-1"
                      >
                        <Copy className="w-3 h-3" />
                        <span>Copy</span>
                      </button>
                      <button
                        type="button"
                        data-history-action="true"
                        onClick={() => onRevealFile(item)}
                        title="Reveal in Folder"
                        className="h-6 px-2 rounded bg-[#1E1E25] hover:bg-[#282832] text-[11px] text-[#D4D6DC] flex items-center gap-1"
                      >
                        <FolderOpen className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        data-history-action="true"
                        onClick={() => onDeleteItem(item.id)}
                        title="Delete"
                        className="h-6 px-2 rounded bg-[#1E1E25] hover:bg-[#2C1618] text-[11px] text-[#9498A0] hover:text-[#FCA5A5] ml-auto"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            ))
          )}
        </div>
      </aside>
    </div>
  );
}
