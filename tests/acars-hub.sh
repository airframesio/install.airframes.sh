#!/usr/bin/env bash
# Exercise the real setup, config and update paths in a private directory.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
AUTO_YES=true
IS_TTY=false
CONFIG_DIR="$BUILD_DIR/config"
APPS_DIR="$CONFIG_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
mkdir -p "$CONFIG_DIR" "$XNG_CONFIG_DIR"
AIRFRAMES_APP_SETTLE=0
APP_METHOD=docker
STATION_IDENT=TEST
native_supported() { return 0; }
app_port_taken() { return 1; }
app_installed_how() { echo docker; }
host_address() { echo localhost; }
ensure_docker() { return 0; }
apps_docker_init() { DOCKER=(docker); }
curl() { echo "Unexpected network" >&2; exit 1; }
sudo() {
  local arg
  for arg in "$@"; do [[ "$arg" != /* || "$arg" == "$BUILD_DIR/"* ]] || exit 1; done
  case "$1" in mkdir|install|tee|cat|mv|grep) "$@" ;; *) exit 1 ;; esac
}
docker() {
  case "$1" in
    inspect) [[ "$*" != *managed-by* ]] || return 1; echo true ;;
    run) printf '%s\n' "$*" >> "$BUILD_DIR/log" ;;
    pull|network|rm) ;;
    *) exit 1 ;;
  esac
}
plan() { parse_args "$@"; plan_apps; }
reject() {
  if ( "$@" ) > "$BUILD_DIR/failure" 2>&1; then echo "Unexpected success $1" >&2; exit 1; fi
}
station() {
  XNG_SDRS=("airspy|WIDE|0|Airspy R2" "airspyhf|HF|0|Airspy HF+")
  XNG_JOBS=("acars:vdl2" "hfdl")
  check_xng_datalink 0.43.2
  render_station_toml
}
(
  plan xng acarshub
  station > "$XNG_CONFIG_DIR/station.toml"
  grep -Fxq 'transport = "quic"' "$XNG_CONFIG_DIR/station.toml"
  grep -Fxq 'targets = ["udp://feed.airframes.io:5550", "udp://127.0.0.1:5550"]' "$XNG_CONFIG_DIR/station.toml"
  grep -Fxq 'targets = ["udp://feed.airframes.io:5552", "udp://127.0.0.1:5555"]' "$XNG_CONFIG_DIR/station.toml"
  grep -Fxq 'targets = ["tcp://feed.airframes.io:5556", "udp://127.0.0.1:5556"]' "$XNG_CONFIG_DIR/station.toml"
  reject check_xng_datalink 0.35.8
  SELECTED_APPS+=(acars-router)
  plan_apps
  station > "$BUILD_DIR/both"
  station_settings merge "$BUILD_DIR/both" > "$BUILD_DIR/merged"
  grep -Fq 'udp://127.0.0.1:25555' "$BUILD_DIR/merged"
  sed 's|127.0.0.1:5555|another-receiver:5555|' "$XNG_CONFIG_DIR/station.toml" > "$BUILD_DIR/custom"
  mv "$BUILD_DIR/custom" "$XNG_CONFIG_DIR/station.toml"
  reject station_settings merge "$BUILD_DIR/both"
  grep -q another-receiver "$XNG_CONFIG_DIR/station.toml"
)
echo 'ok xng copies, QUIC fallback, custom targets and version checks'
(
  plan xng acarshub --set acarshub.ENABLE_HFDL=false
  XNG_JOBS=(hfdl)
  reject check_xng_datalink 0.43.2
)
reject plan dumpvdl2 acarshub --set acarshub.VDLM_CONNECTIONS=tcp://other:1234
reject plan acars-router --set acars-router.AR_SEND_UDP_VDLM2='receiver:65536'
reject plan acars-router --set acars-router.AR_SEND_UDP_HFDL='127.0.0.1:5556'
reject plan acarsdec acarshub
for method in binary source package; do
  (
    plan acarsdec --method "$method"
    SDR_INDEX=0
    prepare_datalink_receivers
    build_run_command acarsdec | grep -Fq ' -j feed.airframes.io:5550 '
    DATALINK_DEST=acars-router
    app_state() { echo running; }
    reject prepare_datalink_receivers
    grep -q 'missing the acarsdec route' "$BUILD_DIR/failure"
  )
done
echo 'ok native acarsdec feeds Airframes directly and verifies routed feeds'
(
  plan acarsdec acars-router acarshub --set 'acars-router.AR_SEND_UDP_VDLM2=other:1234'
  prepare_datalink_receivers > /dev/null
  install_apps > /dev/null
  [ "$(wc -l < "$BUILD_DIR/log")" -eq 2 ]
  grep -q -- '-p 127.0.0.1:25556:5556/udp' "$BUILD_DIR/log"
  grep -q -- '/data:/run/acars' "$BUILD_DIR/log"
  grep -Fxq 'ENABLE_HFDL=true' "$APPS_DIR/acarshub/env"
  grep -Fxq 'AR_SEND_UDP_ACARS=feed.airframes.io:5550;airframes-acarshub:5550' "$APPS_DIR/acars-router/env"
  grep -Fxq 'AR_SEND_UDP_VDLM2=other:1234;airframes-acarshub:5555' "$APPS_DIR/acars-router/env"
  grep -Fxq 'AR_SEND_UDP_HFDL=airframes-acarshub:5556' "$APPS_DIR/acars-router/env"
  ! grep -q '^AR_RECV_ZMQ_VDLM2=$' "$APPS_DIR/acars-router/env"
  SDR_INDEX=0
  build_run_command acarsdec | grep -q ' -j 127.0.0.1:25550 '
)
echo 'ok receiver staging, ACARS Router targets and Hub data directory'
(
  plan dumpvdl2 dumphfdl acarshub
  SDR_SERIAL=RX1; SDR_INDEX=0
  build_run_command dumpvdl2 | grep -q 'feed.airframes.io,port=5552 --output decoded:json:udp:address=127.0.0.1,port=5555'
  build_run_command dumphfdl | grep -q 'feed.airframes.io,port=5556 --output decoded:json:udp:address=127.0.0.1,port=5556'
  save_config dumpvdl2 >/dev/null
  DATALINK_DEST=""
  SELECTED_DECODERS=(dumpvdl2)
  load_decoder_profile
  [ "$DATALINK_DEST" = acarshub ]
)
(
  plan acarsdec dumpvdl2 dumphfdl acarshub --method docker
  STATION_IDENT='West "Gate" $1'
  SDR_INDEX=0; SDR_SERIAL=RX1
  for decoder in acarsdec dumpvdl2 dumphfdl; do
    datalink_compose "$decoder" feed.airframes.io "${DECODER_FEED_PORT[$decoder]}" '131.55 131.725' > "$BUILD_DIR/$decoder.yml"
    python3 - "$BUILD_DIR/$decoder.yml" "$decoder" <<'PY'
import json,sys
text=open(sys.argv[1]).read()
args=json.loads(text.split('command: ')[1].splitlines()[0])
assert args.count("--output")==2
assert 'West "Gate" $$1' in args
assert 'feed.airframes.io' in text and 'airframes-acarshub' in text
assert 'name: airframes' in text
if sys.argv[2]=="dumpvdl2":
    assert args[-2:]==['131550000', '131725000']
PY
  done
)
echo 'ok native and Docker decoder outputs, preserved profile and quoted argv'
(
  printf '{"installMethod": "binary", "localDatalink": "acars-router"}\n' > "$CONFIG_DIR/acarsdec.json"
  reject plan acars-router
  SELECTED_APPS=(acars-router)
  reject cmd_remove_apps
  rm "$CONFIG_DIR/acarsdec.json"
)
echo 'ok Router protects live ACARS forwarding'
(
  # Simulate upgrading a legacy container with the database inside it.
  plan acarshub
  docker() {
    printf '%s\n' "$*" >> "$BUILD_DIR/upgrade"
    case "$1" in
      inspect) if [[ "$*" == *managed-by* ]]; then echo airframes-installer:acarshub; else echo true; fi ;;
      cp)
        [ "$3" = "$BUILD_DIR/old-acarshub" ] || exit 1
        [ "$copy_ok" = true ] || return 1
        mkdir "$3"; echo saved > "$3/messages.db" ;;
      rename|stop|start|rm|pull|network) ;;
      run) [ "$start_ok" = true ] ;;
      *) exit 1 ;;
    esac
  }
  copy_ok=false; start_ok=true
  reject install_app acarshub
  grep -qx 'start airframes-acarshub' "$BUILD_DIR/upgrade"
  [ ! -d "$APPS_DIR/acarshub/data" ]
  copy_ok=true; start_ok=false
  reject install_app acarshub
  [ ! -d "$APPS_DIR/acarshub/data" ]
  start_ok=true
  install_app acarshub >/dev/null
  grep -qx saved "$APPS_DIR/acarshub/data/messages.db"
)
echo 'ok preserving a legacy Hub database on upgrade, failed copy and failed start'
