import { Chessground } from "chessground";
import type { Key, Role } from "chessground/types";
import { api, toApiError, type Game, type Grade, type Hint, type Move, type MoveReview, type Scenario, type Side, type Suggestion, type Summary } from "../api";
import { button, h, preference, setChildren } from "../dom";
import { header, show } from "../nav";

interface GameOptions {
  game: Game;
  /** Missing for a plain game between two people. */
  scenario?: Scenario;
  restart: () => void | Promise<void>;
  leave: () => void;
}

const GRADES: Record<Grade, { label: string; mark: string }> = {
  book: { label: "Book", mark: "≡" },
  best: { label: "Best", mark: "★" },
  excellent: { label: "Excellent", mark: "✓" },
  good: { label: "Good", mark: "✓" },
  inaccuracy: { label: "Inaccuracy", mark: "?!" },
  mistake: { label: "Mistake", mark: "?" },
  blunder: { label: "Blunder", mark: "??" },
};

const PROMOTIONS: [Role, string][] = [["queen", "q"], ["rook", "r"], ["bishop", "b"], ["knight", "n"]];
const name = (side: Side) => (side === "white" ? "White" : "Black");

export function showGame({ game: first, scenario, restart, leave }: GameOptions) {
  let game = first;
  let closed = false;
  const reviews = new Map<number, MoveReview>();
  let live = preference.get("live-feedback") !== "off";

  const boardElement = h("div", { class: "board" });
  const promotion = h("div", { class: "promotion cg-wrap", hidden: true });
  const status = h("p", { class: "status", role: "status" });
  const coach = h("div", { class: "coach", "aria-live": "polite" });
  const moveList = h("ol", { class: "moves", "aria-label": "Moves" });

  const hintButton = button("Hint", () => void showHint(), "primary");
  const feedbackButton = button("Feedback", () => void showSummary());
  const undoButton = button("Take back", () => void undo());
  const liveToggle = h("input", { type: "checkbox", id: "live" });
  liveToggle.checked = live;
  liveToggle.addEventListener("change", () => {
    live = liveToggle.checked;
    preference.set("live-feedback", live ? "on" : "off");
    if (live) reviewLastMove();
    else clearCoach();
    renderMoves();
  });

  show([
    header(scenario?.title ?? "Play", { label: scenario ? "Setup" : "Menu", go: leave }),
    h(
      "div",
      { class: "split" },
      h("div", { class: "board-column" }, h("div", { class: "board-frame" }, boardElement, promotion)),
      h(
        "div",
        { class: "panel" },
        status,
        h(
          "div",
          { class: "row" },
          scenario && hintButton,
          scenario && feedbackButton,
          undoButton,
          button("Flip board", () => board.toggleOrientation()),
          button("Restart", () => void restart()),
        ),
        scenario &&
          h("label", { class: "toggle", for: "live" }, liveToggle, "Rate my moves as I play"),
        coach,
        moveList,
        scenario &&
          h(
            "details",
            { class: "plan-details" },
            h("summary", {}, "The plan"),
            h("ol", { class: "plan" }, scenario.plan.map((step) => h("li", {}, step))),
          ),
      ),
    ),
  ], () => {
    closed = true;
    board.destroy();
  });

  const board = Chessground(boardElement, {
    orientation: game.student ?? "white",
    movable: { free: false, showDests: true, events: { after: onMove } },
    premovable: { enabled: false },
    drawable: { enabled: true },
  });

  // --- Game flow ---------------------------------------------------------

  /** Takes over a new state, unless a newer one has arrived already. */
  function accept(next: Game): boolean {
    const older =
      next.epoch < game.epoch ||
      (next.epoch === game.epoch && next.moves.length < game.moves.length);
    if (closed || older) return false;
    if (next.epoch !== game.epoch) {
      for (const ply of reviews.keys()) if (ply >= next.moves.length) reviews.delete(ply);
    }
    game = next;
    render();
    return true;
  }

  async function onMove(from: Key, to: Key) {
    const role = board.state.pieces.get(to)?.role;
    const promotes = role === "pawn" && (to[1] === "8" || to[1] === "1");
    const suffix = promotes ? await askPromotion() : "";
    if (suffix === null) return render(); // Cancelled: put the pawn back.
    try {
      if (!accept(await api.play(from + to + suffix))) return;
    } catch (e) {
      render();
      return showError(e);
    }
    clearCoach();
    if (scenario && live) reviewLastMove();
    void advance();
  }

  /** Lets the opponent move, or wraps up when the opening or game has ended. */
  async function advance() {
    if (game.opponent_to_move) {
      try {
        if (!accept(await api.playOpponent())) return;
      } catch (e) {
        return showError(e, () => void advance());
      }
    }
    if (scenario && (game.phase === "over" || game.phase === "opening-done")) await showSummary();
  }

  async function undo() {
    try {
      if (accept(await api.undo())) clearCoach();
    } catch (e) {
      showError(e);
    }
  }

  async function continueGame() {
    try {
      if (!accept(await api.continueAfterOpening())) return;
    } catch (e) {
      return showError(e);
    }
    clearCoach();
    void advance();
  }

  function askPromotion(): Promise<string | null> {
    return new Promise((resolve) => {
      const finish = (choice: string | null) => {
        promotion.hidden = true;
        document.removeEventListener("keydown", onKey);
        resolve(choice);
      };
      const onKey = (event: KeyboardEvent) => {
        if (event.key === "Escape") finish(null);
      };
      document.addEventListener("keydown", onKey);
      setChildren(
        promotion,
        PROMOTIONS.map(([role, letter]) => {
          const piece = document.createElement("piece");
          piece.className = `${game.turn} ${role}`;
          return h("button", { type: "button", "aria-label": `Promote to ${role}`, onclick: () => finish(letter) }, piece);
        }),
        button("Cancel", () => finish(null), "quiet"),
      );
      promotion.hidden = false;
      promotion.querySelector("button")?.focus();
    });
  }

  // --- Coaching ----------------------------------------------------------

  /** Runs engine work for the current position and drops the result if it's outdated. */
  async function forThisGame<T>(work: Promise<T>, onlyThisMove: boolean): Promise<T | undefined> {
    const { epoch, moves } = game;
    const outdated = () =>
      closed || game.epoch !== epoch || (onlyThisMove && game.moves.length !== moves.length);
    try {
      const result = await work;
      return outdated() ? undefined : result;
    } catch (e) {
      if (!outdated()) showError(e);
      return undefined;
    }
  }

  function reviewLastMove() {
    const ply = game.moves.findLastIndex((m) => m.by === game.student);
    if (ply < 0) return;
    void forThisGame(api.review(game.epoch, ply), false).then((review) => {
      if (!review) return;
      reviews.set(ply, review);
      renderMoves();
      // Don't cover a hint or the final feedback with a late review.
      const latest = game.moves.findLastIndex((m) => m.by === game.student) === ply;
      const paused = game.phase === "over" || game.phase === "opening-done";
      if (live && latest && !paused && !coach.dataset.pinned) {
        setChildren(coach, reviewCard(review));
      }
    });
  }

  async function showHint() {
    pinCoach(h("p", { class: "muted" }, "Looking for the best plan…"));
    hintButton.disabled = true;
    const hint = await forThisGame(api.hint(), true);
    if (closed) return;
    renderControls();
    if (!hint) return;
    pinCoach(hintCard(hint));
    const { uci } = hint.suggestion;
    board.setAutoShapes([
      { orig: uci.slice(0, 2) as Key, dest: uci.slice(2, 4) as Key, brush: "green" },
    ]);
  }

  async function showSummary() {
    pinCoach(h("p", { class: "muted" }, "Reviewing your moves…"));
    feedbackButton.disabled = true;
    const summary = await forThisGame(api.summary(), true);
    if (closed) return;
    renderControls();
    if (summary) pinCoach(summaryCard(summary));
  }

  /** Shows something the user asked for, which live reviews shouldn't replace. */
  function pinCoach(content: Node) {
    coach.dataset.pinned = "yes";
    board.setAutoShapes([]);
    setChildren(coach, content);
  }

  function clearCoach() {
    delete coach.dataset.pinned;
    board.setAutoShapes([]);
    setChildren(coach);
  }

  function showError(e: unknown, retry?: () => void) {
    const error = toApiError(e);
    if (closed || error.kind === "stale") return;
    pinCoach(
      h(
        "section",
        { class: "notice warn", role: "alert" },
        h("p", {}, error.message),
        error.kind === "engine" && h("p", {}, "You can set up the engine on the Train screen."),
        retry && button("Try again", () => { clearCoach(); retry(); }),
      ),
    );
  }

  // --- Rendering ---------------------------------------------------------

  function render() {
    const last = game.moves.at(-1);
    const mover = game.phase === "over" || game.phase === "opening-done" ? undefined : (game.student ?? game.turn);
    board.set({
      fen: game.fen,
      turnColor: game.turn,
      check: game.check,
      lastMove: last ? [last.uci.slice(0, 2) as Key, last.uci.slice(2, 4) as Key] : [],
      movable: { color: mover, dests: new Map(Object.entries(game.dests)) as Map<Key, Key[]> },
    });
    status.textContent = statusText();
    renderControls();
    renderMoves();
  }

  function statusText(): string {
    if (game.outcome) return game.outcome.text;
    if (game.phase === "opening-done") return "The opening is over.";
    const check = game.check ? " Check!" : "";
    if (!game.student) return `${name(game.turn)} to move.${check}`;
    return game.opponent_to_move
      ? "Your opponent is thinking…"
      : `Your move. You play ${name(game.student)}.${check}`;
  }

  function renderControls() {
    const active = game.phase === "opening" || game.phase === "playing";
    hintButton.disabled = !active || game.opponent_to_move;
    feedbackButton.disabled = !game.moves.some((m) => m.by === game.student);
    undoButton.disabled = !game.can_undo;
  }

  function renderMoves() {
    const rows: { number: number; white?: Node; black?: Node }[] = [];
    game.moves.forEach((move, ply) => {
      if (rows.at(-1)?.number !== move.number) rows.push({ number: move.number });
      rows.at(-1)![move.by] = moveCell(move, ply);
    });
    setChildren(
      moveList,
      rows.map((row) =>
        h(
          "li",
          {},
          h("span", { class: "number" }, `${row.number}.`),
          row.white ?? h("span", {}, "…"),
          row.black ?? h("span", {}),
        ),
      ),
    );
    moveList.scrollTop = moveList.scrollHeight;
  }

  function moveCell(move: Move, ply: number) {
    const review = live ? reviews.get(ply) : undefined;
    if (!review) return h("span", {}, move.san);
    const grade = GRADES[review.grade];
    return h(
      "button",
      {
        type: "button",
        class: "move",
        title: `${grade.label}: ${review.headline}`,
        onclick: () => pinCoach(reviewCard(review)),
      },
      move.san,
      h("span", { class: `mark ${review.grade}`, "aria-label": grade.label }, grade.mark),
    );
  }

  function reasons(suggestion: Suggestion) {
    return suggestion.reasons.length > 0 && h("ul", {}, suggestion.reasons.map((r) => h("li", {}, r)));
  }

  function reviewCard(review: MoveReview) {
    return h(
      "section",
      { class: `feedback ${review.grade}` },
      h("h2", {}, `${review.number}${game.moves[review.ply]?.by === "black" ? "…" : "."} ${review.san}: ${GRADES[review.grade].label}`),
      review.headline !== "Book move" && h("p", {}, `${review.headline}.`.replace(/([.!?])\.$/, "$1")),
      review.details.map((d) => h("p", {}, d)),
      review.better &&
        h("div", {}, h("p", {}, h("strong", {}, `Better: ${review.better.san}`)), reasons(review.better)),
      review.eval && h("p", { class: "muted" }, `${review.eval}.`),
    );
  }

  function hintCard(hint: Hint) {
    return h(
      "section",
      { class: "feedback hint" },
      hint.stage && [h("h2", {}, hint.stage.title), h("p", {}, hint.stage.text)],
      h("p", {}, h("strong", {}, `${hint.from_book ? "Book move" : "Try"}: ${hint.suggestion.san}`)),
      reasons(hint.suggestion),
      hint.line && h("p", { class: "muted" }, `It could continue ${hint.line}.`),
      hint.eval && h("p", { class: "muted" }, `${hint.eval}.`),
    );
  }

  function summaryCard(summary: Summary) {
    return h(
      "section",
      { class: "feedback summary" },
      h("h2", {}, summary.headline),
      h(
        "ul",
        { class: "tally" },
        summary.grades.map(([grade, count]) =>
          h("li", {}, h("span", { class: `mark ${grade}` }, GRADES[grade].mark), ` ${count} ${GRADES[grade].label.toLowerCase()}`),
        ),
      ),
      summary.points.map((p) => h("p", {}, p)),
      summary.key_moments.length > 0 && [
        h("h3", {}, "Worth another look"),
        h(
          "ul",
          {},
          summary.key_moments.map((m) =>
            h(
              "li",
              {},
              h("strong", {}, `${m.number}. ${m.san}`),
              ` ${m.headline}.`,
              m.details[0] && ` ${m.details[0]}`,
              m.better && ` Better was ${m.better.san}.`,
            ),
          ),
        ),
      ],
      summary.next_steps.length > 0 && [
        h("h3", {}, "What to do next"),
        h("ul", {}, summary.next_steps.map((s) => h("li", {}, s))),
      ],
      game.phase === "opening-done" &&
        h("div", { class: "row" }, button("Play on", () => void continueGame(), "primary"), button("Start again", () => void restart())),
      game.phase === "over" &&
        h("div", { class: "row" }, button("Practice again", () => void restart(), "primary")),
    );
  }

  render();
  void advance();
}
