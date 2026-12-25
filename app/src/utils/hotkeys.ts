type KeyPress = Pick<KeyboardEvent, "code" | "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

const SYMBOLS: Record<string, string> = {
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backquote: "`",
};

const NAMED =
  /^(F([1-9]|1\d|2[0-4])|Space|Enter|Tab|Backspace|Delete|Insert|Home|End|PageUp|PageDown|PrintScreen|Pause|ScrollLock|Arrow(Up|Down|Left|Right)|Numpad([0-9]|Add|Subtract|Multiply|Divide|Decimal|Enter))$/;

export function formatKeyEvent(e: KeyPress): string | null {
  if (["Control", "Shift", "Alt", "AltGraph", "Meta"].includes(e.key)) return null;
  const letterOrDigit = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code);
  const key = letterOrDigit
    ? (letterOrDigit[1] ?? letterOrDigit[2])
    : (SYMBOLS[e.code] ?? (NAMED.test(e.code) ? e.code : null));
  if (!key) return null;
  const parts: string[] = [];
  if (e.metaKey) parts.push("Win");
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  return [...parts, key].join("+");
}
