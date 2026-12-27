import { Chessground } from "chessground";
import type { Color, Role } from "chessground/types";
import { api, toApiError, type EndgameScenario, type OpenerScenario, type Scenario, type Side, type TrainingOptions } from "../api";
import { button, h } from "../dom";
import { engineStatus, strengthPicker } from "../engine";
import { header, show } from "../nav";
import { showGame } from "./game";
import { showTraining } from "./menu";

export function showSetup(scenario: Scenario) {
  if (scenario.kind === "endgame") showEndgameSetup(scenario);
  else showOpenerSetup(scenario);
}

function startTraining(scenario: Scenario, options: TrainingOptions) {
  const start = async () => {
    const game = await api.startTraining(scenario.id, options);
    showGame({ game, scenario, restart: start, leave: () => showSetup(scenario) });
  };
  return start();
}

function planList(scenario: Scenario) {
  return h(
    "section",
    {},
    h("h2", {}, "The plan"),
    h("ol", { class: "plan" }, scenario.plan.map((step) => h("li", {}, step))),
  );
}

const ROLES: Role[] = ["king", "queen", "rook", "bishop", "knight", "pawn"];

function showEndgameSetup(scenario: EndgameScenario) {
  let turn: Side = "white";
  const boardElement = h("div", { class: "board" });
  const message = h("p", { class: "message", role: "status" });
  const startButton = button("Start", () => void begin(), "primary");
  const strength = strengthPicker("endgame");

  const turnSelect = h(
    "select",
    { id: "turn" },
    h("option", { value: "white" }, "White"),
    h("option", { value: "black" }, "Black"),
  );
  turnSelect.addEventListener("change", () => {
    turn = turnSelect.value as Side;
    void check();
  });

  const presets = h(
    "div",
    { class: "row", role: "group", "aria-label": "Starting positions" },
    scenario.positions.map((p) => button(p.name, () => load(p.fen))),
    button("Random", () => void random()),
  );

  show([
    header(scenario.title, { label: "Train", go: showTraining }),
    h(
      "div",
      { class: "split" },
      h(
        "div",
        { class: "board-column" },
        palette("black"),
        boardElement,
        palette("white"),
      ),
      h(
        "div",
        { class: "panel" },
        h("p", {}, scenario.summary),
        h("h2", {}, "Starting position"),
        presets,
        h("p", { class: "muted" }, "Drag pieces to move them, drag them off the board to remove them, or drag new ones in."),
        h(
          "div",
          { class: "row" },
          h("div", { class: "field" }, h("label", { for: "turn" }, "First to move"), turnSelect),
          strength.field,
        ),
        message,
        h("div", { class: "row" }, startButton),
        planList(scenario),
        engineStatus((info) => strength.setRange(info.elo_range)),
      ),
    ),
  ], () => board.destroy());

  const board = Chessground(boardElement, {
    orientation: scenario.student,
    movable: { free: true, color: "both" },
    premovable: { enabled: false },
    draggable: { deleteOnDropOff: true, showGhost: true },
    drawable: { enabled: false },
    highlight: { lastMove: false, check: false },
    events: { change: () => void check() },
  });

  function palette(color: Color) {
    const place = (role: Role) => (event: Event) => {
      event.preventDefault();
      board.dragNewPiece({ color, role }, event as MouseEvent, true);
    };
    return h(
      "div",
      { class: "palette cg-wrap", "aria-label": `Spare ${color} pieces` },
      ROLES.map((role) => {
        const piece = document.createElement("piece");
        piece.className = `${color} ${role}`;
        piece.addEventListener("mousedown", place(role));
        piece.addEventListener("touchstart", place(role), { passive: false });
        return piece;
      }),
    );
  }

  const fen = () => `${board.getFen()} ${turn === "white" ? "w" : "b"} - - 0 1`;

  function load(position: string) {
    turn = position.split(" ")[1] === "b" ? "black" : "white";
    turnSelect.value = turn;
    board.set({ fen: position });
    void check();
  }

  async function random() {
    try {
      load(await api.randomSetup(scenario.id));
    } catch (e) {
      report(toApiError(e).message, true);
    }
  }

  function report(text: string, isError: boolean) {
    message.textContent = text;
    message.classList.toggle("error", isError);
  }

  async function check() {
    const checked = fen();
    const result = await api.checkSetup(scenario.id, checked);
    if (checked !== fen()) return; // Changed again meanwhile.
    startButton.disabled = result.error !== null;
    report(result.error ?? result.warning ?? "", result.error !== null);
  }

  async function begin() {
    try {
      await startTraining(scenario, { fen: fen(), elo: strength.elo() });
    } catch (e) {
      report(toApiError(e).message, true);
    }
  }

  load(scenario.positions[0].fen);
}

function showOpenerSetup(scenario: OpenerScenario) {
  const strength = strengthPicker("opener");
  const message = h("p", { class: "message error", role: "alert" });
  const lineSelect = h(
    "select",
    { id: "line" },
    h("option", { value: "" }, "Any line (your opponent chooses)"),
    scenario.lines.map((line, i) => h("option", { value: i }, line.name)),
  );
  const sideSelect = h(
    "select",
    { id: "side" },
    h("option", { value: "white" }, "White"),
    h("option", { value: "black" }, "Black"),
  );
  sideSelect.value = scenario.student;

  const begin = async () => {
    try {
      await startTraining(scenario, {
        side: sideSelect.value as Side,
        line: lineSelect.value ? Number(lineSelect.value) : undefined,
        elo: strength.elo(),
      });
    } catch (e) {
      message.textContent = toApiError(e).message;
    }
  };

  show([
    header(scenario.title, { label: "Train", go: showTraining }),
    h(
      "div",
      { class: "page narrow" },
      h("p", {}, scenario.summary),
      h("div", { class: "field" }, h("label", { for: "line" }, "Line to practice"), lineSelect),
      h("div", { class: "field" }, h("label", { for: "side" }, "You play"), sideSelect),
      strength.field,
      h("p", { class: "muted" }, "Your opponent follows the opening first. The strength applies once the opening is over."),
      message,
      h("div", { class: "row" }, button("Start", () => void begin(), "primary")),
      planList(scenario),
      engineStatus((info) => strength.setRange(info.elo_range)),
    ),
  ]);
}
