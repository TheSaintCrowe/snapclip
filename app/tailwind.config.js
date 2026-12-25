export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        app: "#0B0B0D",
        panel: "#121215",
        surface: "#17171B",
        elevated: "#1C1C21",
        hover: "#222228",
        line: "#28282F",
        "line-subtle": "#1E1E24",
        stage: "#08080A",
        ink: "#F2F3F5",
        muted: "#9498A0",
        dim: "#5E626B",
        accent: "#E2E8F0",
        "accent-fg": "#0B0B0D",
        rec: "#EF4444",
      },
      fontFamily: {
        sans: ["Inter", "Segoe UI", "system-ui", "-apple-system", "sans-serif"],
        mono: ["JetBrains Mono", "Cascadia Mono", "Consolas", "monospace"],
      },
    },
  },
  plugins: [],
};
