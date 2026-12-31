#!/usr/bin/env bash
# Run inside the disposable Arch CI container, with an isolated X11 window manager.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted ]] || { echo "CI-only smoke test" >&2; exit 1; }
image="$(realpath "${1:?pass an exact AppImage}")"
python3 - "$image" <<'PYTHON'
import hashlib,json,os,sys
from pathlib import Path
p=Path(sys.argv[1])
record=json.loads((p.parent/'provenance.json').read_text())
with p.open('rb') as f: digest=hashlib.file_digest(f,'sha256').hexdigest()
assert record['name']==p.name and record['source']==os.environ['GITHUB_SHA'] and record['sha256']==digest
PYTHON
profile="$(mktemp -d "${RUNNER_TEMP:-/tmp}/pirate-cinema-appimage-XXXXXXXX")"
export PIRATE_CINEMA_DATA_DIR="$profile/profile" XDG_DATA_HOME="$profile/data" XDG_CACHE_HOME="$profile/cache" XDG_CONFIG_HOME="$profile/config"
mkdir -p "$PIRATE_CINEMA_DATA_DIR" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
printf '%s' '{"onboarding_complete":true,"close_to_tray":false,"language":"en"}' > "$PIRATE_CINEMA_DATA_DIR/settings.json"
export PIRATE_CINEMA_SMOKE_TRACE="$profile/lifecycle.log"
touch "$PIRATE_CINEMA_SMOKE_TRACE"
print_diagnostics() {
  echo '--- application lifecycle ---'
  cat "$PIRATE_CINEMA_SMOKE_TRACE"
  echo '--- application log (last 80 lines) ---'
  tail -80 "$profile/app.log" 2>/dev/null || true
  echo '--- current windows ---'
  wmctrl -lp || true
}
# AppImage uses the host FFmpeg; verify the precise decode/seek dependencies with owned synthetic media.
ffmpeg -hide_banner -loglevel error -xerror -f lavfi -i testsrc2=size=128x72:rate=15 -f lavfi -i sine=frequency=440:sample_rate=44100 -t 2 -c:v libx264 -pix_fmt yuv420p -c:a aac -y "$profile/fixture.mp4"
ffmpeg -hide_banner -loglevel error -xerror -ss 1 -i "$profile/fixture.mp4" -map 0:v:0 -map 0:a:0 -f null -
# A window manager handles WM_DELETE_WINDOW; no timer-based success while the app merely lives.
openbox >"$profile/openbox.log" 2>&1 &
wm_pid=$!
app_pid=''
cleanup() {
  if [[ -n "$app_pid" ]] && kill -0 "$app_pid" 2>/dev/null; then kill "$app_pid" 2>/dev/null || true; fi
  kill "$wm_pid" 2>/dev/null || true
}
trap cleanup EXIT
for _ in $(seq 1 30); do wmctrl -m >/dev/null 2>&1 && break; sleep .2; done
wmctrl -m >/dev/null
chmod 755 "$image"
"$image" --appimage-extract-and-run >"$profile/app.log" 2>&1 & app_pid=$!
win=''
for _ in $(seq 1 60); do
  kill -0 "$app_pid" 2>/dev/null || { print_diagnostics; exit 1; }
  win="$(wmctrl -l | awk '/Pirate Cinema [0-9]+\.[0-9]+\.[0-9]+/ {print $1; exit}')"
  if [[ -n "$win" && -s "$PIRATE_CINEMA_DATA_DIR/history.sqlite" ]] && grep -qx ui_ready "$PIRATE_CINEMA_SMOKE_TRACE"; then break; fi
  sleep 1
done
[[ -n "$win" && -s "$PIRATE_CINEMA_DATA_DIR/history.sqlite" ]] && grep -qx ui_ready "$PIRATE_CINEMA_SMOKE_TRACE" || { echo 'Window/database/rendered UI not ready'; print_diagnostics; exit 1; }
python3 - "$PIRATE_CINEMA_DATA_DIR/history.sqlite" <<'PYTHON'
import sqlite3,sys
with sqlite3.connect(sys.argv[1]) as db:
    assert db.execute('PRAGMA quick_check').fetchone()==('ok',)
PYTHON
wmctrl -ic "$win"
for _ in $(seq 1 20); do kill -0 "$app_pid" 2>/dev/null || break; sleep 1; done
if kill -0 "$app_pid" 2>/dev/null; then echo "Application did not close normally"; print_diagnostics; exit 1; fi
wait "$app_pid" || { print_diagnostics; exit 1; }
app_pid=''
cat "$PIRATE_CINEMA_SMOKE_TRACE"
for marker in close_requested progress_flushed shutdown_worker_finished close_enqueued; do
  grep -qx "$marker" "$PIRATE_CINEMA_SMOKE_TRACE" || { echo "Missing lifecycle marker: $marker"; exit 1; }
done
echo 'PASS: accepted AppImage; host H.264/AAC synthetic seek/decode; isolated window/history startup and normal close.'
