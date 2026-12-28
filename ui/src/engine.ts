import { api, toApiError, type EngineInfo } from "./api";
import { button, h, preference, setChildren } from "./dom";

/** Shows whether Stockfish is ready, with a way to fix it when it isn't. */
export function engineStatus(
  onReady?: (info: EngineInfo) => void,
  onUnsupported?: () => void,
): HTMLElement {
  const box = h("section", { class: "engine", "aria-live": "polite" });

  const ready = (info: EngineInfo) => {
    box.className = "engine";
    setChildren(box, h("p", { class: "muted" }, `Opponent and coach: ${info.name}`));
    onReady?.(info);
  };

  const missing = (message: string) => {
    box.className = "engine notice warn";
    const input = h("input", {
      type: "text",
      id: "engine-path",
      placeholder: "/path/to/stockfish",
      autocomplete: "off",
      spellcheck: "false",
    });
    const error = h("p", { class: "error", role: "alert" });
    const form = h(
      "form",
      {
        class: "row",
        onsubmit: async (event: Event) => {
          event.preventDefault();
          try {
            ready(await api.setEngine(input.value));
          } catch (e) {
            error.textContent = toApiError(e).message;
          }
        },
      },
      input,
      h("button", { type: "submit" }, "Use this engine"),
    );
    setChildren(
      box,
      h("h2", {}, "Set up Stockfish"),
      h("p", {}, message),
      h(
        "p",
        {},
        "Download it from stockfishchess.org/download, then put it on your PATH as ",
        h("code", {}, "stockfish"),
        " or enter its location here.",
      ),
      h("label", { for: "engine-path" }, "Location of the Stockfish program"),
      form,
      error,
      button("Check again", check, "quiet"),
    );
  };

  const check = async () => {
    box.className = "engine";
    setChildren(box, h("p", { class: "muted" }, "Looking for Stockfish…"));
    try {
      ready(await api.engineInfo());
    } catch (e) {
      const error = toApiError(e);
      if (error.kind !== "unsupported") return missing(error.message);
      box.className = "engine notice";
      setChildren(box, h("p", {}, error.message));
      onUnsupported?.();
    }
  };
  void check();
  return box;
}

const LEVELS = [1320, 1500, 1700, 1900, 2100, 2400, 2700, 3000];

/** Lets the user pick the opponent's strength. The choice is remembered per `kind`. */
export function strengthPicker(kind: string) {
  const select = h("select", { id: "strength" }, h("option", { value: "" }, "Full strength"));
  const key = `strength-${kind}`;
  select.addEventListener("change", () => preference.set(key, select.value));
  return {
    field: h("div", { class: "field" }, h("label", { for: "strength" }, "Opponent strength"), select),
    setRange(range: [number, number] | null) {
      if (!range) return;
      const [min, max] = range;
      const levels = LEVELS.filter((elo) => elo > min && elo <= max);
      setChildren(
        select,
        h("option", { value: "" }, "Full strength"),
        [min, ...levels].map((elo) => h("option", { value: elo }, `Elo ${elo}`)),
      );
      select.value = preference.get(key) ?? "";
      if (select.selectedIndex < 0) select.value = "";
    },
    elo: () => (select.value ? Number(select.value) : undefined),
  };
}
