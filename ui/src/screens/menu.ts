import { api, toApiError, type Catalog } from "../api";
import { button, h, setChildren } from "../dom";
import { engineStatus } from "../engine";
import { header, show } from "../nav";
import { showSettings } from "../settings";
import { showGame } from "./game";
import { showSetup } from "./setup";

export function showMenu() {
  show([
    h(
      "div",
      { class: "menu" },
      h("h1", {}, "Chess Trainer"),
      h(
        "nav",
        { "aria-label": "Main menu" },
        button("Play", startPlay, "primary big"),
        button("Train", showTraining, "big"),
        button("Settings", () => void showSettings(), "big"),
        button("Exit", () => void api.exit(), "big"),
      ),
    ),
  ]);
}

async function startPlay() {
  showGame({ game: await api.startGame(), restart: startPlay, leave: showMenu });
}

export function showTraining() {
  const list = h("div", { class: "groups" });
  show([
    header("Train", { label: "Menu", go: showMenu }),
    h("div", { class: "page" }, engineStatus(undefined, () => list.remove()), list),
  ]);
  api.catalog().then(
    (catalog) => renderCatalog(list, catalog),
    (e) => setChildren(list, h("p", { class: "error" }, toApiError(e).message)),
  );
}

function renderCatalog(list: HTMLElement, catalog: Catalog) {
  setChildren(
    list,
    catalog.groups.map((group) =>
      h(
        "section",
        {},
        h("h2", {}, group.title),
        h("p", { class: "muted" }, group.summary),
        h(
          "ul",
          { class: "cards" },
          group.scenarios.map((scenario) =>
            h(
              "li",
              {},
              h(
                "button",
                { type: "button", class: "card", onclick: () => showSetup(scenario) },
                h("strong", {}, scenario.title),
                h("span", {}, scenario.summary),
              ),
            ),
          ),
        ),
      ),
    ),
    catalog.problems.length > 0 &&
      h(
        "section",
        { class: "notice warn" },
        h("h2", {}, "Some scenario files couldn't be loaded"),
        h("ul", {}, catalog.problems.map((p) => h("li", {}, h("pre", {}, p)))),
      ),
  );
}
