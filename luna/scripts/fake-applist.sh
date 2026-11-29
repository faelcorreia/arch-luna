#!/usr/bin/env bash
# Sourced by shot.sh (SHOT_FAKE=1) and flow-check.sh; defines functions only. The apps of the fake paired host come from
# the dev server `serve_applist_for_screenshots` (luna/src/adapters/applist/tests.rs, an ignored test): it listens on
# 127.0.0.1:47984 (the HTTPS port of the apps request), so nothing of a real Sunshine is used. It writes the test
# Moonlight.conf (identity, pinned srvcert of "Gaming PC" at 127.0.0.1) once it listens; the conf is then whole.
#   fake_applist_start <conf> <dir>   starts it in the background and waits for the conf; <dir> holds its log and stop file
#   fake_applist_stop                 asks it to stop (the stop file) and waits for it; does nothing when none runs
#   fake_serverinfo_start <dir>       starts a stub `GET /serverinfo` answer on 127.0.0.1:47989 (the online check of the
#                                     adapter), so the fake host "Gaming PC" shows Online; <dir> holds the C source,
#                                     binary and log. It is only used with FAKE_HOST_ONLINE=1 (shot.sh).
#   fake_serverinfo_stop              kills that stub; does nothing when none runs
# Needs cargo, so it runs inside the dev container. A port already in use (another server on 47984) fails at start.

FAKE_APPLIST_PID=""
FAKE_APPLIST_STOP=""
FAKE_SERVERINFO_PID=""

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

# The online check of the adapter is a plain `GET /serverinfo` on port 47989: any "HTTP/1.x 200" answer counts, so a
# few lines of C stand for the Sunshine of the fake host. gcc is already in the dev container.
fake_serverinfo_start() {
  local dir="$1"
  cat > "$dir/fake-serverinfo.c" <<'C'
#include <arpa/inet.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    if (s < 0) return 1;
    int one = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof addr);
    addr.sin_family = AF_INET;
    addr.sin_port = htons(47989);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (bind(s, (struct sockaddr *)&addr, sizeof addr) < 0) return 1;
    if (listen(s, 16) < 0) return 1;
    static const char reply[] = "HTTP/1.0 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    for (;;) {
        int c = accept(s, 0, 0);
        if (c < 0) continue;
        char req[512];
        (void)read(c, req, sizeof req);
        (void)write(c, reply, sizeof reply - 1);
        close(c);
    }
}
C
  gcc -O2 -o "$dir/fake-serverinfo" "$dir/fake-serverinfo.c" || return 1
  "$dir/fake-serverinfo" >"$dir/fake-serverinfo.log" 2>&1 &
  FAKE_SERVERINFO_PID=$!
  for _ in $(seq 1 50); do
    if (exec 3<>/dev/tcp/127.0.0.1/47989) 2>/dev/null; then exec 3>&-; return 0; fi
    if ! kill -0 "$FAKE_SERVERINFO_PID" 2>/dev/null; then
      cat "$dir/fake-serverinfo.log" >&2
      echo "fake-serverinfo: the stub exited before it listened on 127.0.0.1:47989" >&2
      FAKE_SERVERINFO_PID=""
      return 1
    fi
    sleep 0.1
  done
  echo "fake-serverinfo: the stub did not listen on 127.0.0.1:47989 in time" >&2
  fake_serverinfo_stop
  return 1
}

fake_serverinfo_stop() {
  [ -n "$FAKE_SERVERINFO_PID" ] || return 0
  kill "$FAKE_SERVERINFO_PID" 2>/dev/null || true
  wait "$FAKE_SERVERINFO_PID" 2>/dev/null || true
  FAKE_SERVERINFO_PID=""
}
