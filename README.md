# chess-trainer

A desktop app for practicing chess endgames and openings against Stockfish, with
live feedback on your moves and hints that explain themselves.

- **Play:** a normal game for two people on one board.
- **Train:** practice an endgame from a standard, custom or random position, or play
  through an opening. The computer plays the other side at the strength you choose.
- **Hint:** request a hint for the next move based on the drill you're practicing. Also provides
  an explanation on why the move is preferred, and a description of your current goal based on the
  current stage of the game.
- **Feedback:** a rating for each move as you play (optional), and a full review.
- **Settings:** theme (light, dark or system) and text size. Also under the gear on every screen.
  - **Theme**: light, dark, or follow the system settings

## Setup

You need:

- **Rust**, through [rustup](https://rustup.rs). The right version installs itself.
- **Node.js** 22.12 or newer, with npm.
- **Tauri's system libraries.** On Arch: `sudo pacman -S --needed webkit2gtk-4.1 gtk3 librsvg base-devel`.
  For other systems see [Tauri's prerequisites](https://tauri.app/start/prerequisites/).
- **Stockfish**, from [stockfishchess.org](https://stockfishchess.org/download/). Put it on
  your `PATH` as `stockfish`, or enter its location on the Train screen. Two-player games
  work without it.

Then:

```sh
npm install
npm run app            # development, reloads on changes
npm run tauri build    # release build: target/release/chess-trainer, and packages
```

## Adding scenarios

Each scenario is one TOML file. See [scenarios/README.md](scenarios/README.md).

## How it's built

| Path | What it does |
| --- | --- |
| `crates/trainer-core` | All the chess logic, with no UI code |
| `crates/trainer-core/src/engine.rs` | Runs Stockfish as a separate process, over the UCI protocol |
| `crates/trainer-core/src/scenario.rs` | Loads scenario files. A new *kind* of training starts here, in `Kind` |
| `crates/trainer-core/src/features.rs`, `coach.rs` | Turn positions and engine scores into explanations |
| `crates/trainer-core/src/trainer.rs` | The interface that the app calls |
| `scenarios` | The endgames and openings |
| `src-tauri` | The desktop window; forwards commands to `trainer-core` |
| `ui` | The interface, in TypeScript with [chessground](https://github.com/lichess-org/chessground) |

Run the checks with:

```sh
cargo test                      # tests that need Stockfish are skipped if it's missing
cargo clippy --all-targets
npm run build                   # also type-checks the interface
```

Set `CHESS_TRAINER_ENGINE` to use a particular engine, for the app or the tests.

## License

GPL-3.0-or-later. The app builds on [shakmaty](https://github.com/niklasf/shakmaty) and
chessground, which are licensed the same way.
