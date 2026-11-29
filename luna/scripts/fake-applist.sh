#!/usr/bin/env bash
# Sourced by shot.sh (SHOT_FAKE=1) and flow-check.sh; defines functions only. The apps of the fake paired host come from
# the dev server `serve_applist_for_screenshots` (luna/src/adapters/applist/tests.rs, an ignored test): it listens on
# 127.0.0.1:47984 (the HTTPS port of the apps request), so nothing of a real Sunshine is used. It writes the test
# Moonlight.conf (identity, pinned srvcert of "Gaming PC" at 127.0.0.1) once it listens; the conf is then whole.
#   fake_applist_start <conf> <dir>   starts it in the background and waits for the conf; <dir> holds its log and stop file
#   fake_applist_stop                 asks it to stop (the stop file) and waits for it; does nothing when none runs
# Needs cargo, so it runs inside the dev container. A port already in use (another server on 47984) fails at start.

FAKE_APPLIST_PID=""
FAKE_APPLIST_STOP=""

fake_applist_start() {
  local conf="$1" dir="$2"
  FAKE_APPLIST_STOP="$dir/applist.stop"
  FAKE_APPLIST_CONF="$conf" FAKE_APPLIST_STOP="$FAKE_APPLIST_STOP" \
    cargo test -q serve_applist_for_screenshots -- --ignored >"$dir/fake-applist.log" 2>&1 &
  FAKE_APPLIST_PID=$!
  # The first run compiles the test binary, which takes minutes on a cold cache: the wait is long on purpose.
  for _ in $(seq 1 1200); do
    if [ -s "$conf" ]; then return 0; fi
    if ! kill -0 "$FAKE_APPLIST_PID" 2>/dev/null; then
      cat "$dir/fake-applist.log" >&2
      echo "fake-applist: the apps server exited before it wrote $conf" >&2
      FAKE_APPLIST_PID=""
      return 1
    fi
    sleep 0.5
  done
  cat "$dir/fake-applist.log" >&2
  echo "fake-applist: the apps server did not write $conf in time" >&2
  fake_applist_stop
  return 1
}

fake_applist_stop() {
  [ -n "$FAKE_APPLIST_PID" ] || return 0
  touch "$FAKE_APPLIST_STOP"
  wait "$FAKE_APPLIST_PID" 2>/dev/null || true
  FAKE_APPLIST_PID=""
}
