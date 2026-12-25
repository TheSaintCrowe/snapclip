export function formatTime(ms: number, tenths = false): string {
  const total = Math.max(0, ms) / 1000;
  const h = Math.floor(total / 3600);
  const m = Math.floor(total / 60) % 60;
  const s = Math.floor(total % 60);
  const minutes = h > 0 ? `${h}:${String(m).padStart(2, "0")}` : String(m);
  const rest = tenths ? `.${Math.floor((total * 10) % 10)}` : "";
  return `${minutes}:${String(s).padStart(2, "0")}${rest}`;
}
