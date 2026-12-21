#!/usr/bin/env bash
# Exercise the real planners, config files, saved settings and Docker argv offline.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
AUTO_YES=true
IS_TTY=false
ARCH=amd64
CONFIG_DIR="$BUILD_DIR/config"
APPS_DIR="$CONFIG_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
mkdir -p "$CONFIG_DIR" "$XNG_CONFIG_DIR"
AIRFRAMES_APP_SETTLE=0
APP_METHOD=docker
app_port_taken() { return 1; }
app_installed_how() { echo docker; }
ensure_docker() { return 0; }
apps_docker_init() { DOCKER=(docker); }
curl() { echo "Unexpected network" >&2; exit 1; }
sudo() {
  local arg
  for arg in "$@"; do [[ "$arg" != /* || "$arg" == "$BUILD_DIR/"* ]] || exit 1; done
  case "$1" in mkdir|install|tee|cat|mv|test) "$@" ;; *) exit 1 ;; esac
}
docker() {
  case "$1" in
    inspect) [[ "$*" != *managed-by* ]] || return 1; echo true ;;
    run) printf '%s\n' "$*" >> "$BUILD_DIR/log" ;;
    build) cp "${!#}/Dockerfile" "$BUILD_DIR/bridge" ;;
    pull) [[ "$*" != *airframes-local* ]] || exit 1 ;;
    network|rm) ;;
    *) exit 1 ;;
  esac
}
plan() { parse_args "$@"; plan_feeds; plan_apps; validate_feed_sources; }
reject() {
  if ( "$@" ) > "$BUILD_DIR/failure" 2>&1; then echo "Unexpected success $*" >&2; exit 1; fi
}

(
  plan hfdl-observer
  install_apps >/dev/null
  grep -Fq -- '-p 127.0.0.1:5542:5542/udp -p 127.0.0.1:8765:8765/tcp' "$BUILD_DIR/log"
  grep -Fq -- ':/run/hfdlobserver/settings.yaml:ro' "$BUILD_DIR/log"
  ! grep -q '/dev/bus/usb' "$BUILD_DIR/log"
  [ "$(app_url hfdl-observer)" = http://127.0.0.1:8765 ]
  app_port_planned 8765
  python3 - "$APPS_DIR"/hfdl-observer/settings-*.yaml <<'PY'
import json, sys
cfg = json.load(open(sys.argv[1]))
assert cfg["observer"]["local_receivers"] == []
assert cfg["observer"]["hfdl_listener"]["port"] == 5542
assert cfg["cui"]["secondary_displays"][0]["port"] == 8765
assert "dumphfdl" not in cfg
PY
)
echo "ok passive listener, local dashboard and no SDR assignment"
(
  plan xng hfdl-observer acarshub acars-router
  XNG_SDRS=("airspyhf|HF|0|Airspy HF+")
  XNG_JOBS=(hfdl)
  reject check_xng_observer 0.37.9
  check_xng_observer 0.38.0
  render_station_toml > "$BUILD_DIR/generated"
  grep -Fxq 'hfdl-output = ["udp://127.0.0.1:5542"]' "$BUILD_DIR/generated"
  grep -Fq 'tcp://feed.airframes.io:5556", "udp://127.0.0.1:25556' "$BUILD_DIR/generated"
  grep -Fxq 'transport = "quic"' "$BUILD_DIR/generated"
  sed 's|127.0.0.1:5542|other.local:9100|' "$BUILD_DIR/generated" > "$XNG_CONFIG_DIR/station.toml"
  station_settings merge "$BUILD_DIR/generated" > "$BUILD_DIR/merged"
  grep -Fxq 'hfdl-output = ["udp://other.local:9100", "udp://127.0.0.1:5542"]' "$BUILD_DIR/merged"
  cp "$BUILD_DIR/merged" "$XNG_CONFIG_DIR/station.toml"
  station_settings merge "$BUILD_DIR/generated" > "$BUILD_DIR/again"
  grep -Fxq 'hfdl-output = ["udp://other.local:9100", "udp://127.0.0.1:5542"]' "$BUILD_DIR/again"
)
echo "ok xng HFDL with QUIC, Hub, Router and a custom output"
(
  plan dumphfdl hfdl-observer
  SDR_SERIAL=RX1; SDR_INDEX=0
  prepare_datalink_receivers >/dev/null
  [ "${APPS_DONE[*]}" = hfdl-observer ]
  build_run_command dumphfdl > "$BUILD_DIR/native"
  grep -Fq 'feed.airframes.io,port=5556 --output decoded:json:udp:address=127.0.0.1,port=5542' "$BUILD_DIR/native"
  datalink_compose dumphfdl feed.airframes.io 5556 '10027 10030' > "$BUILD_DIR/compose"
  grep -Fq 'address=airframes-hfdl-observer,port=5542' "$BUILD_DIR/compose"
  DATALINK_DEST=acarshub
  datalink_compose dumphfdl feed.airframes.io 5556 '10027 10030' > "$BUILD_DIR/compose"
  grep -Fq 'address=airframes-acarshub,port=5556' "$BUILD_DIR/compose"
  grep -Fq 'address=airframes-hfdl-observer,port=5542' "$BUILD_DIR/compose"
  save_config dumphfdl >/dev/null
  SELECTED_APPS=(); DATALINK_DEST=""
  load_decoder_profile
  [ "$DATALINK_DEST" = acarshub ]
  classic_observer
)
echo "ok native and Docker dumphfdl, including saved local copies"

web=(hfdl-observer --set hfdl-observer.SOURCE=web888 --set hfdl-observer.HOST=192.0.2.55)
reject plan hfdl-observer --set hfdl-observer.SOURCE=web888
reject plan hfdl-observer --set hfdl-observer.AIRFRAMES=true
reject plan "${web[@]}" --set hfdl-observer.STATION='test bad'
reject plan "${web[@]}" --set hfdl-observer.RECEIVERS=14
reject plan "${web[@]}" --set hfdl-observer.RANKED=1,1
reject plan "${web[@]}" --set hfdl-observer.RANKED=1,12
reject plan "${web[@]}" --set hfdl-observer.PORT=65536
reject plan "${web[@]}" --set hfdl-observer.HUB=true acarshub --set acarshub.ENABLE_HFDL=false
(
  plan "${web[@]}" --feeds airframes --set hfdl-observer.STATION=TEST_1 \
    --set hfdl-observer.RANKED=9,1 --set hfdl-observer.RECEIVERS=2 --set hfdl-observer.HUB=true acarshub
  observer_settings > "$BUILD_DIR/settings"
  python3 - "$BUILD_DIR/settings" <<'PY'
import json, sys
cfg = json.load(open(sys.argv[1]))
assert cfg["receivers"]["web888"]["client"] == {"address":"192.0.2.55", "port":8073}
assert len(cfg["observer"]["local_receivers"]) == 2
assert cfg["observer"]["conductor"]["ranked_stations"][:2] == [9,1]
decoder = cfg["dumphfdl"]["default"]
assert decoder["station_id"] == "TEST_1" and decoder["airframes_enabled"]
assert decoder["output"] == [dict(address="airframes-acarshub", port=5556, protocol="udp", format="json")]
PY
  save_app_profile hfdl-observer
  APP_SET=(); APP_VALUES=(); FEEDS_ARG=""
  load_app_profile hfdl-observer
  observer_settings > "$BUILD_DIR/replayed"
  cmp "$BUILD_DIR/settings" "$BUILD_DIR/replayed"
  APP_SET=([hfdl-observer.SOURCE]=passive); APP_VALUES=()
  load_app_profile hfdl-observer
  plan_apps
  observer_passive
)
echo "ok Web-888 validation, explicit outputs and switching to passive"

bridge=(acars-bridge --set acars-bridge.AB_SOURCE=decoder.local --set acars-bridge.AB_SOURCE_PORT=15556)
reject plan acars-bridge
reject plan acars-bridge --set 'acars-bridge.AB_SOURCE=bad host' --set acars-bridge.AB_SOURCE_PORT=15556
reject plan "${bridge[@]}" --set acars-bridge.AB_DESTINATION=receiver.local
reject plan "${bridge[@]}" --set acars-bridge.AB_DESTINATION_PORT=4000
reject plan "${bridge[@]}" --set acars-bridge.AB_DESTINATION=decoder.local --set acars-bridge.AB_DESTINATION_PORT=15556
reject plan "${bridge[@]}" --set acars-bridge.AB_STAT_INTERVAL=0
(
  plan "${bridge[@]}"
  install_apps >/dev/null
  grep -Fq 'ghcr.io/sdr-enthusiasts/acars-bridge@sha256:' "$BUILD_DIR/bridge"
  grep -Fxq 'USER 65534:65534' "$BUILD_DIR/bridge"
  grep -Fxq 'AB_SOURCE_PROTOCOL=tcp' "$APPS_DIR/acars-bridge/env"
  ! grep -q ^AB_DESTINATION "$APPS_DIR/acars-bridge/env"
)
(
  plan "${bridge[@]}" hfdl-observer --set acars-bridge.AB_SOURCE_PROTOCOL=zmq \
    --set acars-bridge.AB_DESTINATION=airframes-hfdl-observer --set acars-bridge.AB_DESTINATION_PORT=5542
  install_apps >/dev/null
  grep -Fxq 'AB_DESTINATION_PROTOCOL=udp' "$APPS_DIR/acars-bridge/env"
  grep -Fxq 'AB_DESTINATION_PORT=5542' "$APPS_DIR/acars-bridge/env"
  grep -Fxq 'AB_SOURCE_PROTOCOL=zmq' "$APPS_DIR/acars-bridge/env"
)
echo "ok ACARS Bridge runtime, monitor-only mode, validated forwarding"
