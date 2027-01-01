#!/usr/bin/env bash
# Shared helpers for the herdr-beads launcher scripts.
# herdr launches plugins with a minimal PATH; set it and resolve herdr.
# `pane list` emits JSON on stdout by default (no --json flag). Fields we use:
# result.panes[].{pane_id, cwd, focused, workspace_id, terminal_title[_stripped]}.
#
# NOTE: the JSON is piped in on stdin, so the Python program MUST come via -c
# (a `python3 - <<HEREDOC` would consume stdin as the program and drop the pipe).

export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:${PATH:-}"
HERDR_BIN="${HERDR_BIN_PATH:-herdr}"

# cwd of the focused pane (the user's repo) - passed to the board via --env as a
# hint, which the board trusts. With no focused pane it prints nothing and the
# board resolves the repo itself: the first listed pane may be in any workspace.
focused_cwd() {
  "$HERDR_BIN" pane list 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for p in (d.get("result") or {}).get("panes") or []:
    if p.get("focused"):
        print(p.get("cwd") or p.get("foreground_cwd") or "")
        break
' 2>/dev/null || true
}

# pane_ids of beads panes carrying $1 in their OSC title (set by the binary:
# "herdr-beads-dock" / "herdr-beads-board"). $2 narrows the search: "ws" to the
# current HERDR_WORKSPACE_ID, "tab" to the current HERDR_TAB_ID. Used to toggle
# a surface open/closed. The dock is per-tab, so it must use "tab": a workspace
# holds many tabs, and a workspace-wide match closes another tab's dock.
beads_panes_by_title() {
  "$HERDR_BIN" pane list 2>/dev/null | MARKER="$1" SCOPE="${2:-}" python3 -c '
import json, os, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
marker = os.environ.get("MARKER", "")
scope = os.environ.get("SCOPE", "")
ws = os.environ.get("HERDR_WORKSPACE_ID", "")
tab = os.environ.get("HERDR_TAB_ID", "")
for p in (d.get("result") or {}).get("panes") or []:
    title = (p.get("terminal_title") or "") + " " + (p.get("terminal_title_stripped") or "")
    if marker not in title:
        continue
    if scope == "ws" and ws and p.get("workspace_id") != ws:
        continue
    if scope == "tab" and tab and p.get("tab_id") != tab:
        continue
    pid = p.get("pane_id")
    if pid:
        print(pid)
' 2>/dev/null || true
}

# pane_id of the focused pane.
focused_pane_id() {
  "$HERDR_BIN" pane list 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for p in (d.get("result") or {}).get("panes") or []:
    if p.get("focused") and p.get("pane_id"):
        print(p["pane_id"])
        break
' 2>/dev/null || true
}

# pane_id and cwd of the first pane of tab $1, which for a fresh tab is its
# root pane. Printed as "<pane_id> <cwd>".
first_pane_in_tab() {
  "$HERDR_BIN" pane list 2>/dev/null | TAB="$1" python3 -c '
import json, os, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
tab = os.environ.get("TAB", "")
for p in (d.get("result") or {}).get("panes") or []:
    if p.get("tab_id") == tab and p.get("pane_id"):
        print(p["pane_id"], p.get("cwd") or p.get("foreground_cwd") or "")
        break
' 2>/dev/null || true
}

# Split a dock off pane $1 and print its pane_id. $2 is a cwd hint for the
# board, $3 is "focus" or "nofocus".
split_dock() {
  local target="$1" cwd="$2" focus_flag="--focus"
  [ "${3:-focus}" = "nofocus" ] && focus_flag="--no-focus"

  local out
  out="$("$HERDR_BIN" plugin pane open \
    --plugin herdr-beads \
    --entrypoint dock \
    --placement split \
    --direction right \
    --target-pane "$target" \
    ${cwd:+--env "HERDR_BEADS_CWD=$cwd"} \
    "$focus_flag" 2>/dev/null)"

  printf '%s' "$out" | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
def find(o):
    if isinstance(o, dict):
        if "pane_id" in o and isinstance(o["pane_id"], str):
            return o["pane_id"]
        for v in o.values():
            r = find(v)
            if r:
                return r
    elif isinstance(o, list):
        for v in o:
            r = find(v)
            if r:
                return r
    return None
p = find(d)
if p:
    print(p)
' 2>/dev/null || true
}

# Split the dock off pane $1, dock it on the LEFT edge, narrow it to a sidebar.
# Takes the same arguments as split_dock.
#
# herdr's `pane split` only goes right/down, so the new pane is swapped left
# until it reaches the edge. Every step targets the dock by id rather than the
# focused pane, so this works whether or not the dock took focus.
open_dock_at() {
  local dock
  dock="$(split_dock "$@")"
  [ -n "$dock" ] || return 0

  for _ in 1 2 3 4 5 6; do
    "$HERDR_BIN" pane neighbor --direction left --pane "$dock" >/dev/null 2>&1 || break
    "$HERDR_BIN" pane swap --direction left --pane "$dock" >/dev/null 2>&1 || break
  done

  # The dock sits on the LEFT now, so shrink its inner (right) edge.
  "$HERDR_BIN" pane resize --direction left --amount 0.18 --pane "$dock" >/dev/null 2>&1
}

# tab_id of the focused tab in this workspace.
focused_tab_id() {
  "$HERDR_BIN" tab list ${HERDR_WORKSPACE_ID:+--workspace "$HERDR_WORKSPACE_ID"} 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for t in (d.get("result") or {}).get("tabs") or []:
    if t.get("focused") and t.get("tab_id"):
        print(t["tab_id"])
        break
' 2>/dev/null || true
}

# What runs in pane $1: "shell <seconds the shell has run>" for a shell sitting
# at its prompt, "busy <seconds>" while it runs something else, and nothing for
# a pane that was not started as a shell.
pane_shell_state() {
  local info name pid alone age
  info="$("$HERDR_BIN" pane process-info --pane "$1" 2>/dev/null | python3 -c '
import json, sys
try:
    i = json.load(sys.stdin)["result"]["process_info"]
except Exception:
    sys.exit(0)
pid = i.get("shell_pid")
if pid:
    procs = i.get("foreground_processes") or []
    print(pid, int([p.get("pid") for p in procs] == [pid]))
' 2>/dev/null || true)"
  read -r pid alone <<<"$info"
  [ -n "${pid:-}" ] || return 0

  read -r age name <<<"$(ps -o etime= -o comm= -p "$pid" 2>/dev/null)"
  name="${name##*/}"
  case "${name#-}" in
    sh | bash | zsh | fish | dash | ksh | mksh | tcsh | csh | nu | elvish) ;;
    *) return 0 ;;
  esac
  # etime is [[dd-]hh:]mm:ss.
  age="$(printf '%s' "$age" | awk -F'[-:]' '{ s = $NF + 60 * $(NF-1)
    if (NF > 2) s += 3600 * $(NF-2)
    if (NF > 3) s += 86400 * $(NF-3)
    print s }')"
  if [ "$alone" = 1 ]; then echo "shell $age"; else echo "busy $age"; fi
}

# Panes herdr labels "Beads" that do not run the dock, as
# "<pane_id> <cwd>".
dockless_beads_panes() {
  "$HERDR_BIN" pane list 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
panes = (d.get("result") or {}).get("panes") or []
for p in panes:
    if p.get("label") == "Beads" and "herdr-beads" not in (p.get("terminal_title") or ""):
        print(p["pane_id"], p.get("cwd") or "")
' 2>/dev/null || true
}

# The pane that has the focus within the tab of pane $1, which may be a
# background tab.
tab_focus() {
  "$HERDR_BIN" pane layout --pane "$1" 2>/dev/null | python3 -c '
import json, sys
try:
    print(json.load(sys.stdin)["result"]["layout"].get("focused_pane_id") or "")
except Exception:
    pass
' 2>/dev/null || true
}

# Give pane $1 the focus within its tab. herdr only moves focus from a pane to
# its neighbour, so find a neighbour that leads to it.
focus_pane() {
  local pair near
  for pair in left:right right:left up:down down:up; do
    [ "$(tab_focus "$1")" = "$1" ] && return 0
    near="$("$HERDR_BIN" pane neighbor --direction "${pair%:*}" --pane "$1" 2>/dev/null | python3 -c '
import json, sys
try:
    print(json.load(sys.stdin)["result"]["neighbor"].get("neighbor_pane_id") or "")
except Exception:
    pass
' 2>/dev/null || true)"
    [ -n "$near" ] || continue
    "$HERDR_BIN" pane focus --direction "${pair#*:}" --pane "$near" >/dev/null 2>&1
  done
}
