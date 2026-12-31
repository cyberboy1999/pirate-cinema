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
ffmpeg -hide_banner -loglevel error -xerror -f lavfi -i testsrc2=size=320x180:rate=24 -f lavfi -i sine=frequency=440:sample_rate=44100 -t 40 -c:v libx264 -preset ultrafast -g 48 -pix_fmt yuv420p -c:a aac -movflags +faststart -y "$profile/owned-fixture.mp4"
ffmpeg -hide_banner -loglevel error -xerror -ss 1 -i "$profile/owned-fixture.mp4" -map 0:v:0 -map 0:a:0 -f null -
# Start only the private loopback tracker and seed the isolated profile.
seed_script="$(dirname "$(realpath "$0")")/smoke_owned_fixture.py"
python3 -u "$seed_script" serve "$profile/owned-fixture.mp4" "$PIRATE_CINEMA_DATA_DIR" >"$profile/seed.log" 2>&1 & seed_pid=$!
openbox >"$profile/openbox.log" 2>&1 & wm_pid=$!
app_pid=''
cleanup() {
  if [[ -n "$app_pid" ]] && kill -0 "$app_pid" 2>/dev/null; then kill "$app_pid" 2>/dev/null || true; fi
  kill "$wm_pid" "$seed_pid" 2>/dev/null || true
  cat "$profile/seed.log" || true
}
trap cleanup EXIT
for _ in $(seq 1 60); do
  [[ -f "$PIRATE_CINEMA_DATA_DIR/owned-fixture.ready" ]] && break
  kill -0 "$seed_pid" 2>/dev/null || { cat "$profile/seed.log"; exit 1; }
  sleep .25
done
[[ -f "$PIRATE_CINEMA_DATA_DIR/owned-fixture.ready" ]]
for _ in $(seq 1 30); do wmctrl -m >/dev/null 2>&1 && break; sleep .2; done
wmctrl -m >/dev/null
chmod 755 "$image"
run_playback() {
  local mode="$1" win='' marker
  export PIRATE_CINEMA_SMOKE_PLAYBACK="$mode"
  : >"$PIRATE_CINEMA_SMOKE_TRACE"
  "$image" --appimage-extract-and-run >"$profile/app.log" 2>&1 & app_pid=$!
  for _ in $(seq 1 160); do
    kill -0 "$app_pid" 2>/dev/null || { print_diagnostics; exit 1; }
    ! grep -qx playback_failed "$PIRATE_CINEMA_SMOKE_TRACE" || { print_diagnostics; exit 1; }
    win="$(wmctrl -l | awk '/Pirate Cinema [0-9]+\.[0-9]+\.[0-9]+/ {print $1; exit}')"
    if [[ -n "$win" ]] && grep -qx ui_ready "$PIRATE_CINEMA_SMOKE_TRACE" && grep -qx playback_paused "$PIRATE_CINEMA_SMOKE_TRACE"; then break; fi
    sleep 1
  done
  [[ -n "$win" ]] && grep -qx ui_ready "$PIRATE_CINEMA_SMOKE_TRACE" && grep -qx playback_paused "$PIRATE_CINEMA_SMOKE_TRACE" || { print_diagnostics; exit 1; }
  if [[ "$mode" == initial ]]; then
    for marker in playback_started backward_seeked playback_resumed; do
      grep -qx "$marker" "$PIRATE_CINEMA_SMOKE_TRACE" || { echo "Missing marker $marker"; print_diagnostics; exit 1; }
    done
  else
    grep -qx resume_verified "$PIRATE_CINEMA_SMOKE_TRACE" || { print_diagnostics; exit 1; }
  fi
  wmctrl -ic "$win"
  for _ in $(seq 1 20); do kill -0 "$app_pid" 2>/dev/null || break; sleep 1; done
  if kill -0 "$app_pid" 2>/dev/null; then echo 'Application did not close normally'; print_diagnostics; exit 1; fi
  wait "$app_pid" || { print_diagnostics; exit 1; }
  app_pid=''
  cat "$PIRATE_CINEMA_SMOKE_TRACE"
  for marker in close_requested progress_flushed shutdown_worker_finished close_enqueued; do
    grep -qx "$marker" "$PIRATE_CINEMA_SMOKE_TRACE" || { echo "Missing lifecycle marker: $marker"; exit 1; }
  done
}
run_playback initial
PIRATE_CINEMA_SMOKE_RESUME="$(python3 -B "$seed_script" verify "$PIRATE_CINEMA_DATA_DIR")"
export PIRATE_CINEMA_SMOKE_RESUME
run_playback resume
python3 -B "$seed_script" verify "$PIRATE_CINEMA_DATA_DIR" resume
echo 'PASS: accepted AppImage; actual owned media playback, backward seek, persisted resume and normal close.'
