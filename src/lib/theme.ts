export type ThemeKey = "light" | "black" | "green";

export interface Theme {
  label: string;
  brandIconBg: string;
  brandIconColor: string;
  pageBg: string;
  windowBg: string;
  windowBorder: string;
  shadow: string;
  card: string;
  cardBorder: string;
  input: string;
  inputBorder: string;
  text: string;
  text2: string;
  textMuted: string;
  textFaint: string;
  divider: string;
  toggleOff: string;
  icon: string;
  iconHoverBg: string;
  dropdownBg: string;
  dropdownHoverBg: string;
  toastBg: string;
  toastText: string;
  toastBorder: string;
  scrollClass: "fn-scroll-dark" | "fn-scroll-light";
}

export const THEMES: Record<ThemeKey, Theme> = {
  green: {
    label: "Зелёная",
    brandIconBg: "linear-gradient(135deg,#22c55e,#4ade80)",
    brandIconColor: "#ffffff",
    pageBg: "#000",
    windowBg:
      "radial-gradient(circle at 20% 15%, rgba(34,197,94,0.07), transparent 55%), radial-gradient(circle at 85% 85%, rgba(74,222,128,0.05), transparent 55%), linear-gradient(180deg, #040705, #000000)",
    windowBorder: "rgba(74,222,128,0.18)",
    shadow: "0 40px 90px -20px rgba(0,0,0,0.7)",
    card: "rgba(255,255,255,0.035)",
    cardBorder: "rgba(255,255,255,0.07)",
    input: "rgba(0,0,0,0.25)",
    inputBorder: "rgba(255,255,255,0.08)",
    text: "#fff",
    text2: "#d8d6e2",
    textMuted: "rgba(255,255,255,0.45)",
    textFaint: "rgba(255,255,255,0.3)",
    divider: "rgba(255,255,255,0.06)",
    toggleOff: "rgba(255,255,255,0.08)",
    icon: "rgba(255,255,255,0.55)",
    iconHoverBg: "rgba(255,255,255,0.08)",
    dropdownBg: "#0c1210",
    dropdownHoverBg: "rgba(255,255,255,0.06)",
    toastBg: "rgba(10,16,12,0.95)",
    toastText: "#fff",
    toastBorder: "rgba(255,255,255,0.1)",
    scrollClass: "fn-scroll-dark",
  },
  black: {
    label: "Чёрная",
    brandIconBg: "linear-gradient(135deg,#f4f4f5,#a1a1aa)",
    brandIconColor: "#09090b",
    pageBg: "#000",
    windowBg: "linear-gradient(180deg, #1c1c1f, #0e0e10)",
    windowBorder: "rgba(255,255,255,0.1)",
    shadow: "0 40px 90px -20px rgba(0,0,0,0.75)",
    card: "rgba(255,255,255,0.045)",
    cardBorder: "rgba(255,255,255,0.08)",
    input: "rgba(0,0,0,0.3)",
    inputBorder: "rgba(255,255,255,0.09)",
    text: "#fff",
    text2: "#d8d6e2",
    textMuted: "rgba(255,255,255,0.45)",
    textFaint: "rgba(255,255,255,0.3)",
    divider: "rgba(255,255,255,0.07)",
    toggleOff: "rgba(255,255,255,0.09)",
    icon: "rgba(255,255,255,0.55)",
    iconHoverBg: "rgba(255,255,255,0.08)",
    dropdownBg: "#141416",
    dropdownHoverBg: "rgba(255,255,255,0.07)",
    toastBg: "rgba(20,20,22,0.96)",
    toastText: "#fff",
    toastBorder: "rgba(255,255,255,0.1)",
    scrollClass: "fn-scroll-dark",
  },
  light: {
    label: "Светлая",
    brandIconBg: "linear-gradient(135deg,#13161a,#3c4147)",
    brandIconColor: "#ffffff",
    pageBg: "#e9ebee",
    windowBg: "linear-gradient(180deg, #ffffff, #f4f6f7)",
    windowBorder: "rgba(16,20,18,0.1)",
    shadow: "0 30px 70px -20px rgba(16,20,18,0.3)",
    card: "rgba(16,20,18,0.035)",
    cardBorder: "rgba(16,20,18,0.09)",
    input: "rgba(16,20,18,0.045)",
    inputBorder: "rgba(16,20,18,0.1)",
    text: "#13161a",
    text2: "#3c4147",
    textMuted: "rgba(19,22,26,0.55)",
    textFaint: "rgba(19,22,26,0.4)",
    divider: "rgba(16,20,18,0.09)",
    toggleOff: "rgba(16,20,18,0.14)",
    icon: "rgba(19,22,26,0.5)",
    iconHoverBg: "rgba(16,20,18,0.06)",
    dropdownBg: "#fff",
    dropdownHoverBg: "rgba(16,20,18,0.05)",
    toastBg: "rgba(20,22,24,0.94)",
    toastText: "#fff",
    toastBorder: "rgba(255,255,255,0.1)",
    scrollClass: "fn-scroll-light",
  },
};

export const THEME_KEYS: ThemeKey[] = ["light", "black", "green"];

export function themeToCssVars(t: Theme): string {
  return [
    `--fn-brand-icon-bg:${t.brandIconBg}`,
    `--fn-brand-icon-color:${t.brandIconColor}`,
    `--fn-page-bg:${t.pageBg}`,
    `--fn-window-bg:${t.windowBg}`,
    `--fn-window-border:${t.windowBorder}`,
    `--fn-shadow:${t.shadow}`,
    `--fn-card:${t.card}`,
    `--fn-card-border:${t.cardBorder}`,
    `--fn-input:${t.input}`,
    `--fn-input-border:${t.inputBorder}`,
    `--fn-text:${t.text}`,
    `--fn-text2:${t.text2}`,
    `--fn-text-muted:${t.textMuted}`,
    `--fn-text-faint:${t.textFaint}`,
    `--fn-divider:${t.divider}`,
    `--fn-toggle-off:${t.toggleOff}`,
    `--fn-icon:${t.icon}`,
    `--fn-icon-hover-bg:${t.iconHoverBg}`,
    `--fn-dropdown-bg:${t.dropdownBg}`,
    `--fn-dropdown-hover-bg:${t.dropdownHoverBg}`,
    `--fn-toast-bg:${t.toastBg}`,
    `--fn-toast-text:${t.toastText}`,
    `--fn-toast-border:${t.toastBorder}`,
    "--fn-accent-1:#22c55e",
    "--fn-accent-2:#4ade80",
    "--fn-accent-grad:linear-gradient(135deg,#22c55e,#4ade80)",
    `--bg:${t.pageBg}`,
    "--bg-deep:#000",
    `--card:${t.card}`,
    `--card-stats:${t.card}`,
    `--border:${t.cardBorder}`,
    `--border-soft:${t.cardBorder}`,
    `--border-input:${t.inputBorder}`,
    "--accent:#22c55e",
    "--accent-2:#4ade80",
    "--green:#4ade80",
    "--green-soft:#86efac",
    `--text:${t.text}`,
    `--text-2:${t.text2}`,
    `--text-muted:${t.textMuted}`,
    `--text-icon:${t.icon}`,
    "--danger:#fb7185",
  ].join(";");
}
