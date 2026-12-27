import { api, toApiError, type Settings, type TextSize, type Theme } from "../api";
import { h, setChildren } from "../dom";
import { header, show } from "../nav";
import { applyTheme } from "../theme";
import { showMenu } from "./menu";

const THEMES: [Theme, string][] = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

const TEXT_SIZES: [TextSize, string][] = [
  ["small", "Small"],
  ["medium", "Medium"],
  ["large", "Large"],
  ["extra-large", "Extra large"],
];

export function showSettings() {
  const page = h("div", { class: "page narrow" });
  show([header("Settings", { label: "Menu", go: showMenu }), page]);
  api.settings().then(
    (settings) => setChildren(page, sections(settings)),
    (e) => setChildren(page, h("p", { class: "error" }, toApiError(e).message)),
  );
}

/** Add new settings here. */
function sections(settings: Settings) {
  return [
    choice({
      title: "Theme",
      name: "theme",
      values: THEMES,
      current: settings.theme,
      note: "System follows your desktop's light or dark setting.",
      choose: (theme) => {
        applyTheme(theme);
        return api.setTheme(theme);
      },
    }),
    choice({
      title: "Text size",
      name: "text-size",
      values: TEXT_SIZES,
      current: settings.text_size,
      choose: api.setTextSize,
    }),
  ];
}

/** A group of radio buttons that applies and saves a choice right away. */
function choice<T extends string>(options: {
  title: string;
  name: string;
  values: [T, string][];
  current: T;
  note?: string;
  choose: (value: T) => Promise<void>;
}) {
  const error = h("p", { class: "message error", role: "alert" });
  const choose = async (value: T) => {
    error.textContent = "";
    try {
      await options.choose(value);
    } catch (e) {
      error.textContent = toApiError(e).message;
    }
  };
  return h(
    "fieldset",
    { class: "choices" },
    h("legend", {}, options.title),
    options.values.map(([value, label]) =>
      h(
        "label",
        {},
        h("input", {
          type: "radio",
          name: options.name,
          value,
          checked: value === options.current,
          onchange: () => void choose(value),
        }),
        label,
      ),
    ),
    options.note && h("p", { class: "muted" }, options.note),
    error,
  );
}
