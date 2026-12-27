import { api, toApiError, type Theme } from "../api";
import { h, setChildren } from "../dom";
import { header, show } from "../nav";
import { applyTheme } from "../theme";
import { showMenu } from "./menu";

const THEMES: [Theme, string][] = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

export function showSettings() {
  // Add new settings to this page as further sections.
  const page = h("div", { class: "page narrow" });
  show([header("Settings", { label: "Menu", go: showMenu }), page]);
  api.settings().then(
    (settings) => setChildren(page, themeSetting(settings.theme)),
    (e) => setChildren(page, h("p", { class: "error" }, toApiError(e).message)),
  );
}

function themeSetting(current: Theme) {
  const error = h("p", { class: "message error", role: "alert" });
  const choose = async (theme: Theme) => {
    applyTheme(theme);
    error.textContent = "";
    try {
      await api.setTheme(theme);
    } catch (e) {
      error.textContent = toApiError(e).message;
    }
  };
  return h(
    "fieldset",
    { class: "choices" },
    h("legend", {}, "Theme"),
    THEMES.map(([theme, label]) =>
      h(
        "label",
        {},
        h("input", {
          type: "radio",
          name: "theme",
          value: theme,
          checked: theme === current,
          onchange: () => void choose(theme),
        }),
        label,
      ),
    ),
    h("p", { class: "muted" }, "System follows your desktop's light or dark setting."),
    error,
  );
}
