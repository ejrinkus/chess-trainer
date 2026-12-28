# Scenarios

Each `.toml` file is one scenario, and each directory is a group on the Train screen.
Drop in a file and it appears; no code changes are needed.

Files here are built into the app. You can also add your own without rebuilding, in
`~/.config/io.github.ejrinkus.chess-trainer/scenarios/<group>/<name>.toml` on Linux. A copy
unpacked from a release uses the `scenarios` folder next to the program instead. A file
with the same group and name as a built-in one replaces it. Mistakes are reported on the
Train screen, and `cargo test` checks the built-in files.

A group's title, summary and position in the list come from `_group.toml`:

```toml
title = "Traps"
summary = "Punish common mistakes."
order = 3
```

## Fields for every scenario

| Field | Meaning |
| --- | --- |
| `kind` | `"endgame"` or `"opener"` |
| `title`, `summary` | Shown in the list |
| `order` | Position within the group (optional) |
| `student` | `"white"` or `"black"`: the side the user plays |
| `plan` | The overall strategy, one step per entry (optional) |

## Endgames: win from a position

This works for any "win from here" practice, not only endgames.

```toml
kind = "endgame"
title = "One rook"
summary = "Box the king in."
student = "white"
max_moves = 16            # most moves needed with perfect play (optional)
corners = "any"           # or "bishop-color", if mate only works in those corners

# The first position is the default.
positions = [
  { name = "Open board", fen = "8/8/8/4k3/8/8/8/R3K3 w - - 0 1" },
]

# Hints show the first phase whose conditions all hold. End with one without conditions.
[[phases]]
title = "Rook under attack"
advice = "Move the rook far along the line it's guarding."
when = { loose_piece = true }

[[phases]]
title = "Squeeze the box"
advice = "Shrink the box whenever the rook can do it safely."
```

Conditions for `when`. The numbers take a `_min` or `_max` ending, such as `room_max = 20`:

| Condition | Measures |
| --- | --- |
| `room` | Squares the enemy king can reach if your pieces stay put |
| `king_distance` | Moves between the kings |
| `edge_distance` | Steps from the enemy king to the nearest edge |
| `corner_distance` | Steps from the enemy king to the nearest corner allowed by `corners` |
| `enemy_pieces` | Enemy pieces other than the king |
| `bishops_adjacent` | `true` if your two bishops are side by side |
| `opposition` | `true` if the kings face each other, one square apart |
| `loose_piece` | `true` if one of your pieces can be captured profitably |

## Openers: play known moves

This also suits traps: each line is a sequence from the starting position.

```toml
kind = "opener"
title = "Italian Game"
summary = "Quick development."
student = "white"

[[lines]]
name = "Giuoco Piano"
summary = "Shown when the line is completed."
moves = "e4 e5 Nf3 Nc6 Bc4 Bc5"

# Why a move is played. The key is every move up to and including it.
[notes]
"e4 e5 Nf3" = "Develops a piece and attacks the e5 pawn."
```

Lines can share moves; the opponent picks between them.

## Other kinds

Something that works differently, such as puzzles with a single solution, needs a new
variant of `Kind` in `crates/trainer-core/src/scenario.rs`. The compiler then points out
each place that has to handle it.
