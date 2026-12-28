// Typed access to the Rust side. These types mirror the `Serialize` types in
// `trainer-core`; keep them in step.
import { invoke } from "@tauri-apps/api/core";

export type Side = "white" | "black";
export type Phase = "opening" | "opening-done" | "playing" | "over";
export type Grade =
  | "book" | "best" | "excellent" | "good" | "inaccuracy" | "mistake" | "blunder";

interface ScenarioBase {
  id: string;
  title: string;
  summary: string;
  plan: string[];
  student: Side;
}
export interface EndgameScenario extends ScenarioBase {
  kind: "endgame";
  positions: { name: string; fen: string }[];
}
export interface OpenerScenario extends ScenarioBase {
  kind: "opener";
  lines: { name: string; summary: string }[];
}
export type Scenario = EndgameScenario | OpenerScenario;

export interface Catalog {
  groups: { title: string; summary: string; scenarios: Scenario[] }[];
  problems: string[];
  user_dir: string | null;
}

export type Theme = "system" | "light" | "dark";

export type TextSize = "small" | "medium" | "large" | "extra-large";

export interface Settings {
  theme: Theme;
  text_size: TextSize;
}

export interface EngineInfo {
  name: string;
  path: string;
  elo_range: [number, number] | null;
}

export interface Move {
  san: string;
  uci: string;
  by: Side;
  number: number;
}

export interface Game {
  epoch: number;
  scenario: string | null;
  phase: Phase;
  fen: string;
  turn: Side;
  student: Side | null;
  check: boolean;
  dests: Record<string, string[]>;
  moves: Move[];
  outcome: { ending: string; winner: Side | null; text: string } | null;
  can_undo: boolean;
  opponent_to_move: boolean;
}

export interface Suggestion {
  uci: string;
  san: string;
  reasons: string[];
}

export interface MoveReview {
  ply: number;
  number: number;
  san: string;
  grade: Grade;
  headline: string;
  details: string[];
  better: Suggestion | null;
  eval: string | null;
}

export interface Hint {
  suggestion: Suggestion;
  stage: { title: string; text: string } | null;
  line: string | null;
  from_book: boolean;
  eval: string | null;
}

export interface Summary {
  headline: string;
  points: string[];
  grades: [Grade, number][];
  key_moments: MoveReview[];
  next_steps: string[];
}

export interface TrainingOptions {
  fen?: string;
  side?: Side;
  line?: number;
  elo?: number;
}

export interface ApiError {
  /** "stale": the game moved on while the engine was thinking. Safe to ignore. */
  /** "unsupported": this device can't run an engine at all. */
  kind: "engine" | "unsupported" | "stale" | "invalid";
  message: string;
}

export function toApiError(error: unknown): ApiError {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return error as ApiError;
  }
  return { kind: "invalid", message: String(error) };
}

export const api = {
  catalog: () => invoke<Catalog>("catalog"),
  settings: () => invoke<Settings>("settings"),
  setTheme: (theme: Theme) => invoke<void>("set_theme", { theme }),
  setTextSize: (size: TextSize) => invoke<void>("set_text_size", { size }),
  engineInfo: () => invoke<EngineInfo>("engine_info"),
  setEngine: (path: string) => invoke<EngineInfo>("set_engine", { path }),
  startGame: () => invoke<Game>("start_game"),
  startTraining: (id: string, options: TrainingOptions) =>
    invoke<Game>("start_training", { id, options }),
  checkSetup: (id: string, fen: string) =>
    invoke<{ error: string | null; warning: string | null }>("check_setup", { id, fen }),
  randomSetup: (id: string) => invoke<string>("random_setup", { id }),
  play: (uci: string) => invoke<Game>("play", { uci }),
  playOpponent: () => invoke<Game>("play_opponent"),
  undo: () => invoke<Game>("undo"),
  continueAfterOpening: () => invoke<Game>("continue_after_opening"),
  review: (epoch: number, ply: number) => invoke<MoveReview>("review", { epoch, ply }),
  hint: () => invoke<Hint>("hint"),
  summary: () => invoke<Summary>("summary"),
  exit: () => invoke<void>("exit"),
};
