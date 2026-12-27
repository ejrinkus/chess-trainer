import { api, toApiError, type Settings, type TextSize, type Theme } from "./api";
import { button, h } from "./dom";
import { applyTheme } from "./theme";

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

/** Opens the settings on top of the current screen, which stays as it is. */
export async function showSettings() {
  const content = await api.settings().then(sections, (e) => [
    h("p", { class: "error", role: "alert" }, toApiError(e).message),
  ]);
  if (document.querySelector("dialog[open]")) return; // Clicked twice.
  const dialog = h(
    "dialog",
    { class: "settings", "aria-labelledby": "settings-title" },
    h(
      "div",
      { class: "settings-body" },
      h("h1", { id: "settings-title" }, "Settings"),
      content,
      h("div", { class: "row" }, button("Done", () => dialog.close(), "primary")),
    ),
  );
  dialog.addEventListener("close", () => dialog.remove());
  // The body fills the dialog, so a click on the dialog itself is outside the box.
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  // Escape should close only this, not a promotion choice waiting underneath.
  dialog.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if (event.key === "Escape") dialog.close();
  });
  document.body.append(dialog);
  dialog.showModal();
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
