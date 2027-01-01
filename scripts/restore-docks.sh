#!/usr/bin/env bash
# startup hook: bring the docks back after a herdr server restart. herdr
# restores a plugin pane as a plain shell that keeps the "Beads" label, so each
# of those is replaced with a new dock.
#
# The hook also runs on a live handoff, where docks keep running and a shell may
# hold the user's work. Only a shell that started moments ago and sits at its
# prompt is replaced.
set -uo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
# shellcheck source=lib.sh
. "$DIR/lib.sh"

# Oldest shell, in seconds, that can come from this restart.
FRESH=30
# How long to wait for a shell to finish its startup files.
WAIT=20

fresh_docks() {
  local pane rest state age
  dockless_beads_panes | while read -r pane rest; do
    read -r state age <<<"$(pane_shell_state "$pane")"
    [ -n "${state:-}" ] && [ "$age" -le "$FRESH" ] && echo "$pane $rest"
  done
}

at_prompt() {
  local i
  for ((i = 0; i < WAIT * 2; i++)); do
    case "$(pane_shell_state "$1")" in
      shell*) return 0 ;;
      busy*) sleep 0.5 ;;
      *) return 1 ;;
    esac
  done
  return 1
}

# A pane is still turning into a shell for a moment after the restore.
sleep 1
LOST="$(fresh_docks)"
[ -n "$LOST" ] || exit 0

WAS="$(focused_tab_id)"

while read -r PANE CWD; do
  at_prompt "$PANE" </dev/null || continue
  FOCUS="$(tab_focus "$PANE" </dev/null)"
  # Split the new dock off the old pane, then close that one: the dock takes
  # over its place and size.
  DOCK="$(split_dock "$PANE" "$CWD" nofocus </dev/null)"
  [ -n "$DOCK" ] || continue
  "$HERDR_BIN" pane close "$PANE" </dev/null >/dev/null 2>&1
  [ "$FOCUS" = "$PANE" ] && FOCUS="$DOCK"
  [ -n "$FOCUS" ] && focus_pane "$FOCUS" </dev/null
done <<<"$LOST"

[ -n "$WAS" ] && "$HERDR_BIN" tab focus "$WAS" >/dev/null 2>&1
exit 0
