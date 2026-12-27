import type { Theme } from "./api";

/** The rules for `data-theme` at the top of styles.css do the rest. */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
}
