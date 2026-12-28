# chess-trainer

A desktop chess trainer (Rust + Tauri 2, plain TypeScript + Vite + chessground, Stockfish over
UCI). It began as a way to learn the two-bishop mate; the core idea is feedback and hints that
explain *why*, not only which move.

Read these as needed; this file doesn't repeat them:

- `README.md`: features, setup, and a table of what lives where.
- `scenarios/README.md`: the scenario file format.
- `tools/release/README.md`: versions, releases and the Android signing key.

## Commands

```sh
npm run app                               # development, reloads on changes
npm run tauri build -- --no-bundle        # release binary: target/release/chess-trainer
cargo test --workspace                    # about 10 s once built
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run build                             # type-checks and builds the interface
```

- Run all of the checks before committing.
- Every pull request must raise `version` in the top-level `Cargo.toml`, or CI fails.
- Tests in `with_engine.rs` pass without testing anything if Stockfish isn't found. It's looked
  for in `$CHESS_TRAINER_ENGINE`, then `PATH`, then `~/.local/bin` and other usual places.
- Don't set `CARGO_TARGET_DIR=target` for the Tauri build: it runs from `src-tauri`, so the
  output lands in `src-tauri/target`.

## Decisions already made

- **Tauri** for the shell; **Stockfish is installed by the user**, not bundled.
- **GPL-3.0-or-later**, because shakmaty and chessground are GPL.
- **Mobile builds have no engine yet**, so Train only shows a message there. iOS can't start other
  programs, and Android only ones inside the package. The next step is to build Stockfish in.
- **The `.ipa` is unsigned**, because signing needs a paid Apple account.
- Live feedback on each move, with a toggle, and a full review afterwards.
- After an opener ends, the user gets feedback and can keep playing.
- **New content should be a new TOML file, not code.** The planned additions are more endgames
  and openers, then puzzles and traps. Traps fit the `opener` kind; puzzles need a new `Kind`.
- Settings live in one dialog, opened from the menu or the gear on every other screen.
- American spelling in the interface and docs.

## How it fits together

`ui` calls a command in `src-tauri/src/lib.rs`, which forwards to `Trainer` in
`crates/trainer-core/src/trainer.rs`. Keep chess logic out of the other two layers.

- **Two engine processes.** The opponent may be Elo-limited (Stockfish 19 accepts 1320 to 3190);
  the analyst always runs at full strength. Each searches for 400 ms per position.
- **No lock on the game is held during a search.** A result is dropped with `Error::Stale` if the
  game's epoch or ply has moved on. Engine commands use `in_background` in `lib.rs`.
- **Explanations** come from comparing `Features` before and after a move, plus the scenario's
  phases (endgames) or notes (openers).
- **`ui/src/api.ts` mirrors the Rust `Serialize` types by hand.** Change both together.
- **User data** is in `~/.config/io.github.ejrinkus.chess-trainer/`: `settings.toml` and
  `scenarios/<group>/<name>.toml`. If there's a `settings.toml` next to the program, as in a
  release archive, that directory is used instead (`portable.rs`). A few small interface
  preferences are in `localStorage`.

To add a setting: a field in `Settings` and `SettingsView` plus a setter that uses
`change_settings` (`trainer.rs`), a command registered in `lib.rs`, the type and call in
`api.ts`, a section in `sections()` in `ui/src/settings.ts`, and a case in `tests/settings.rs`.

## Things that have gone wrong before

- **Room for the enemy king** (`features.rs`): your own pieces count as walls unless they can be
  captured right now. Otherwise the king seems to escape through a distant rook.
- **Engine scores in simple endgames** can look small although the position is won, so pawnless
  endings are judged as won or drawn by `is_decisive` in `coach.rs`.
- **Themes** use the `data-theme` rules at the top of `styles.css`. Setting `colorScheme` from a
  script doesn't work, because the build rewrites `light-dark()`.
- **Text size** is a webview zoom of the whole interface. Check layout changes at Extra large and
  at the minimum window size (480x560): buttons have been pushed off-screen, and board
  coordinates have drifted.
- **The settings dialog** opens over a live game, so it stops key events from reaching the game.
- **Window size** on Linux is saved by `window_size.rs` through GTK. Under Wayland the
  window-state plugin made the window grow at every launch, so on Linux it only handles the
  maximized state and position. Saving happens on a normal exit, not when the app is killed.
- **Window position** can't be read or set under Wayland.
- **Title-bar buttons**: GTK draws the title bar under Wayland, and `titlebar.rs` adds the
  minimize and maximize buttons that the default layout leaves out.

## Checking the interface

The user runs this on Arch under WSL2 (WSLg, Wayland) with a scaled 4K monitor. Unit tests don't
cover the interface, so try changes in the real app:

```sh
tools/ui/run.sh x11 click:560,300 wait:1 shot:/tmp/menu.png
tools/ui/run.sh wayland shot:/tmp/window.png
```

It runs the release binary, so build first. Its settings are kept in `target/ui-test`, away from
the user's own. The steps are listed at the top of `run.sh`.

- **`x11`** is for layout and behavior: it can also drag, type, scroll and resize.
- **`wayland`** is what the user actually sees. Use it for the title bar, window size and
  maximizing, which differ from X11. It only clicks and takes screenshots.
- It refuses to start while the app is already running, since the clicks could go to that window.
  If that's the user's copy, ask them to close it.
- Add `wait` steps after anything slow, and check a screenshot before trusting a click.
- To test saved state, finish by clicking Exit in the app. Otherwise the script stops the app and
  the window size isn't saved.

## Status

As of 2026-12-27, everything in the original request is done: two-player games, six endgames,
five openers, custom and random starting positions, hints, feedback, and opponent strength.
Theme, text size, the settings gear, title-bar buttons and remembered window size came after.
`main` only accepts pull requests, which are squashed. Merging one publishes a release.

Not tested yet:

- Windows and macOS, including restoring the window position there. Restoring it under X11 hasn't
  been tested either.
- In the real app: the Random button, the strength menu and the minimize button.
