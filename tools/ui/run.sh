#!/usr/bin/env bash
# Runs the release build and drives it, for checking the interface by hand or by script.
#
#   tools/ui/run.sh x11|wayland step...
#
# Steps, with coordinates in window pixels as they appear in a screenshot:
#   click:x,y   wait:seconds   shot:file.png
#   drag:x1,y1,x2,y2   key:Name   wheel:x,y,count   resize:w,h   (x11 only)
#
# The wayland mode needs WSL: it reaches the window through PowerShell, and its
# coordinates include the title bar and shadow.
#
# Settings are kept in target/ui-test, away from your own, and last between runs.
# Delete that directory to start fresh. The window size is one of them, so coordinates
# from an earlier run may be off if that run resized or maximized the window.
set -euo pipefail

usage() { sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p}' "$0"; exit 2; }
[[ $# -ge 1 && ( $1 == x11 || $1 == wayland ) ]] || usage
mode=$1; shift

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
app=$root/target/release/chess-trainer
state=$root/target/ui-test
[[ -x $app ]] || { echo "build it first: npm run tauri build -- --no-bundle" >&2; exit 1; }
# The window is found by its title, so another copy could get the clicks instead.
if pgrep -x -r D,R,S,T chess-trainer >/dev/null; then
  echo "Chess Trainer is already running; close it first" >&2; exit 1
fi

mkdir -p "$state"/{config,data,cache}
export XDG_CONFIG_HOME=$state/config XDG_DATA_HOME=$state/data XDG_CACHE_HOME=$state/cache
if [[ $mode == x11 ]]; then export GDK_BACKEND=x11; else export GDK_BACKEND=wayland; fi

"$app" >"$state/app.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true; wait $pid 2>/dev/null || true' EXIT
sleep 3

window() {
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w "$here/window.ps1")" "$@" </dev/null | tr -d '\r'
}

if [[ $mode == x11 ]]; then
  python3 "$here/x11.py" "$@"
else
  for step in "$@"; do
    value=${step#*:}
    case $step in
      wait:*) sleep "$value" ;;
      click:*) echo "$step: $(window -Click "$value")" ;;
      shot:*) touch "$value"; echo "$step: $(window -Shot "$(wslpath -w "$value")")" ;;
      *) echo "not a wayland step: $step" >&2; exit 2 ;;
    esac
  done
fi

sleep 0.5
if kill -0 $pid 2>/dev/null; then
  echo "app still open; stopping it (settings saved on exit are lost)"
else
  echo "app exited"
fi
