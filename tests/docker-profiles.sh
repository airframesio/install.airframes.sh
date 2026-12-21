#!/usr/bin/env bash
# Model an ordinary login with no Docker group membership or live daemon.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
CONFIG_DIR="$BUILD_DIR/config"
APPS_DIR="$CONFIG_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_APP_SETTLE=0
AUTO_YES=true
APP_METHOD=docker
APP_HOW[tar1090]=docker
SELECTED_APPS=(tar1090)
APP_SET[tar1090.TZ]=Europe/Paris
APP_VALUES[tar1090.TZ]=Europe/Paris
dir="$APPS_DIR/tar1090"
trace="$BUILD_DIR/log"
present=false
mock_owner=airframes-installer:tar1090
mock_running=true
access=sudo
readonly_scan=false
id() { if [ "$1" = -u ]; then echo 1000; else command id "$@"; fi; }
timeout() { shift; "$@"; }
xng_runs_where() { :; }
have_systemd() { return 1; }
native_supported() { return 1; }
sdr_detect_lines() { :; }
detect_existing_setup() { :; }
detect_xng_sdrs() { :; }
detect_region_from_timezone() { echo global; }
port_in_use() { "$present"; }
host_address() { echo localhost; }
ensure_docker() { :; }
sudo() {
  local v
  echo "sudo $*" >> "$trace"
  if [ "$1" = -n ]; then
    shift
    [ "$1" = docker ] && [ "$access" = sudo ] || return 1
    privileged=yes "$@"
    return
  fi
  if "$readonly_scan"; then echo 'Unexpected sudo prompt' >&2; exit 1; fi
  case "$1" in
    docker) [ "$access" = sudo ] || return 1; privileged=yes "$@" ;;
    mkdir|cat|install|mv|tee|rm)
      for v in "$@"; do [[ "$v" != /* || "$v" == "$BUILD_DIR/"* ]] || exit 1; done
      "$@" ;;
    *) exit 1 ;;
  esac
}
docker() {
  [ "$access" = direct ] || [ "${privileged:-}" = yes ] || return 1
  echo "docker $*" >> "$trace"
  case "$1" in
    ps) if "$present"; then echo airframes-tar1090; fi ;;
    inspect)
      if [ -n "${socket_error:-}" ]; then echo 'Cannot open socket: No such file or directory' >&2; return 1; fi
      if ! "$present" || [ "${!#}" != airframes-tar1090 ]; then echo "No such object: ${!#}" >&2; return 1; fi
      case "$3" in
        *managed-by*) echo "$mock_owner" ;;
        '{{.State.Running}}') echo "$mock_running" ;;
        *) return 1 ;;
      esac ;;
    pull|network|info) ;;
    run) present=true ;;
    rm) present=false ;;
    *) return 1 ;;
  esac
}

install_apps > /dev/null
grep -Fxq docker "$dir/method"
python3 - "$dir" <<'PY'
import pathlib, sys
d = pathlib.Path(sys.argv[1])
assert (d/'method').stat().st_mode & 0o777 == 0o644
for name in ('profile', 'env'):
    assert (d/name).stat().st_mode & 0o777 == 0o600
PY
echo "ok Docker method receipt is readable and settings stay private"

scan() {
  : > "$trace"
  readonly_scan=true cmd_detect > "$BUILD_DIR/result"
  if grep '^sudo ' "$trace" | grep -qv '^sudo -n docker '; then exit 1; fi
  [ "$(grep -c '^sudo -n docker ps ' "$trace" || true)" -le 1 ]
  if grep -q Europe/Paris "$BUILD_DIR/result"; then exit 1; fi
}
scan
grep -Fxq 'app=tar1090|running|docker|no' "$BUILD_DIR/result"
grep -Fxq 'app_profile=tar1090' "$BUILD_DIR/result"
grep -q '^sudo -n docker inspect -f .*managed-by' "$trace"
if app_port_taken tar1090 8082; then exit 1; fi
mock_running=false
scan
grep -Fxq 'app=tar1090|stopped|docker|no' "$BUILD_DIR/result"
access=direct
scan
if grep -q '^sudo ' "$trace"; then exit 1; fi
echo "ok password-free inventory detects running and stopped containers"

access=denied
scan
grep -Fxq 'app=tar1090|unknown|docker|no' "$BUILD_DIR/result"
grep -Fxq 'app_profile=tar1090' "$BUILD_DIR/result"
[ "$(grep -c '^sudo -n ' "$trace")" = 1 ]
rm "$dir/method"
scan
grep -Fxq 'app=tar1090|unknown|docker|no' "$BUILD_DIR/result"
APP_METHOD=""; APP_SET=(); APP_VALUES=()
access=sudo
load_app_profile tar1090
[ "$APP_METHOD" = docker ] && [ "${APP_SET[tar1090.TZ]}" = Europe/Paris ] || exit 1
present=false
scan
grep -Fxq 'app=tar1090|missing|docker|no' "$BUILD_DIR/result"
echo "ok saved Docker profile survives blocked access and a missing method receipt"

present=true
mock_running=true
mock_owner=airframes-installer:acarshub
scan
grep -Fxq 'app=tar1090|none||no' "$BUILD_DIR/result"
if grep -q '^app_profile=tar1090' "$BUILD_DIR/result"; then exit 1; fi
if cmd_remove_apps > /dev/null 2>&1; then exit 1; fi
mock_owner=""
if cmd_remove_apps > /dev/null 2>&1; then exit 1; fi
if socket_error=yes cmd_remove_apps > /dev/null 2>&1; then exit 1; fi
access=denied
if cmd_remove_apps > /dev/null 2>&1; then exit 1; fi
if grep -q '^docker rm ' "$trace"; then exit 1; fi
[ -f "$dir/profile" ]
access=sudo
mock_owner=airframes-installer:tar1090
cmd_remove_apps > /dev/null
[ ! -d "$dir" ]
grep -Fxq 'docker rm -f airframes-tar1090' "$trace"
mkdir -p "$dir"
echo docker > "$dir/method"
cmd_remove_apps > /dev/null
[ ! -d "$dir" ]
echo "ok refusing unverified, unlabelled or wrong-owner removals"
