#!/usr/bin/env bash
# Contract tests against a private station and stubbed release + service manager.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
CONFIG_DIR="$BUILD_DIR/managed"
APPS_DIR="$CONFIG_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
XNG_UNIT="$BUILD_DIR/xng-station.service"
XNG_LOCAL_BIN="$BUILD_DIR/xng-bin"
mkdir -p "$CONFIG_DIR" "$XNG_CONFIG_DIR"
toml="$XNG_CONFIG_DIR/station.toml"
sudo() {
  if [ "$1" = systemctl ]; then echo "$*" >> "$BUILD_DIR/unit.log"; return 0; fi
  local v
  for v in "$@"; do [[ "$v" != /* || "$v" == "$BUILD_DIR/"* ]] || exit 1; done
  case "$1" in mkdir|mktemp|install|mv|cp|rm|cat|tee) "$@" ;; *) exit 1 ;; esac
}
reject() {
  if ( "$@" ) > "$BUILD_DIR/rejected" 2>&1; then echo "unexpected success $1" >&2; exit 1; fi
}
curl() { echo "Unexpected network access" >&2; exit 1; }
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
STATION_IDENT=TEST
STATION_UUID=2f2fc6a8-47e7-4f12-8e1b-792ff7656771
STATION_SUFFIX=false
STATION_LAT=39.25
STATION_LON=-120.25
XNG_HTTP_PORT=8087
FEED_TRANSPORT=quic
WANT_XNG=true
XNG_SDRS=("airspy|WIDE|0|Airspy R2" "rtlsdr|NARROW|0|RTL-SDR")
XNG_MODES_ARG='WIDE=acars@131.55+131.725:vdl2@136.975,NARROW=airband@121.5'
default_jobs
apply_modes_arg
plan_channels
choose_airband_channels
render_station_toml > "$toml"
sed '/^mode = "acars"/a\
gain = 23.0\
airframes-station-id = "MIGRATED"
' "$toml" > "$BUILD_DIR/old"
cp "$BUILD_DIR/old" "$toml"
printf 'label = "Tower"\nsquelch = -30\n' >> "$toml"
XNG_SDRS=("rtlsdr|NARROW|0|RTL-SDR" "airspy|WIDE|0|Airspy R2" "rtlsdr|EXTRA|1|RTL-SDR")
station_settings detect > "$BUILD_DIR/detect"
grep -Fxq 'modes=NARROW=airband@121.5,WIDE=acars@131.55+131.725:vdl2@136.975,EXTRA=off' "$BUILD_DIR/detect"
RECONFIGURE=true
STATION_UUID=""; STATION_IDENT=""; STATION_LAT=""; STATION_LON=""; FEED_TRANSPORT=auto
load_station_identity
validate_station_identity
XNG_MODES_ARG="WIDE=acars@131.725"
restore_station_plan
[ "$STATION_LAT,$STATION_LON" = "39.2500,-120.2500" ]
[ "$FEED_TRANSPORT" = quic ]
AF_USERNAME=TEST
default_jobs
apply_modes_arg
plan_channels
choose_airband_channels
prepare_station_config "$BUILD_DIR/new"
python3 - "$BUILD_DIR/new" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    data = tomllib.load(f)
assert data["station-id"] == "TEST"
assert data["station-uuid"] == "2f2fc6a8-47e7-4f12-8e1b-792ff7656771"
assert data["outputs"]["http"] == "0.0.0.0:8087"
assert data["outputs"]["airframes"]["transport"] == "quic-only"
air, acars = data["session"]
channel, = air["airband"]["channel"]
assert channel["label"] == "Tower" and channel["squelch"] == -30
assert acars["gain"] == 23.0 and acars["airframes-station-id"] == "MIGRATED"
assert acars["channels"] == ["131.725"]
PY
(
  XNG_SDRS=("rtlsdr|EXTRA|0|RTL-SDR")
  XNG_MODES_ARG=
  reject station_settings restore
)
echo "ok radio reorder, partial edit, unchanged identity, custom ports, gain and ATC settings"

(
  XNG_CONFIG_DIR="$BUILD_DIR/pinned"
  mkdir "$XNG_CONFIG_DIR"
  saved="$XNG_CONFIG_DIR/station.toml"
  # No local viewers were selected on this invocation. Their existing
  # outputs must survive a rename and block incompatible version pins.
  sed '/^\[outputs\]$/a\
hfdl-output = ["udp://127.0.0.1:5542"]
' "$toml" > "$saved"
  printf '\n[outputs.airframes.acars]\ntargets = ["udp://feed.airframes.io:5550", "udp://127.0.0.1:5550"]\n' >> "$saved"
  cp "$saved" "$BUILD_DIR/pinned-before"
  XNG_VERSION=0.37.0
  PLAN_ONLY=true
  reject prepare_station_config "$BUILD_DIR/preview.toml"
  grep -q 'hfdl-output.*0.38.0' "$BUILD_DIR/rejected"
  XNG_VERSION=0.38.0
  prepare_station_config "$BUILD_DIR/preview.toml"
  grep -q '^hfdl-output ' "$BUILD_DIR/preview.toml"
  grep -q '^targets ' "$BUILD_DIR/preview.toml"
  cmp "$saved" "$BUILD_DIR/pinned-before"

  PLAN_ONLY=false
  COMMAND=update
  xng_runs_where() { echo native; }
  xng_installed_version() { echo 0.43.2; }
  activate_station() { echo "$3" > "$BUILD_DIR/activation"; }
  XNG_VERSION=0.37.0
  reject cmd_update
  grep -q 'hfdl-output.*0.38.0' "$BUILD_DIR/rejected"
  sed '/^hfdl-output/d' "$BUILD_DIR/pinned-before" > "$saved"
  XNG_VERSION=0.35.8
  reject cmd_update
  grep -q 'targets.*0.36.0' "$BUILD_DIR/rejected"
  [ ! -f "$BUILD_DIR/activation" ]
  XNG_VERSION=0.36.0
  cmd_update >/dev/null
  grep -qx 0.36.0 "$BUILD_DIR/activation"

  # A shared capture must not turn into two independent opens of one SDR.
  reject validate_xng_config_version 0.30.1 "$toml"
  grep -q 'shared SDR.*0.31.0' "$BUILD_DIR/rejected"
  validate_xng_config_version 0.31.0 "$toml"
  # UUID support predates transport selection. A UUID alone is valid on 0.28.
  sed '/^transport = /d' "$BUILD_DIR/new" > "$saved"
  XNG_VERSION=0.28.0
  FEED_TRANSPORT=auto
  cmd_update >/dev/null
  grep -qx 0.28.0 "$BUILD_DIR/activation"
  reject validate_xng_config_version 0.28.0 "$BUILD_DIR/new"
  grep -q 'transport.*0.29.0' "$BUILD_DIR/rejected"
)
echo "ok preview and update check saved station outputs and shared radios before activation"

bundled_catalog > "$BUILD_DIR/local"
catalog_check_file "$BUILD_DIR/local"
printf '{"schema":1,"installer":"4.1.1","clients":[{"id":"xng","version":"0.43.2"}]}' > "$BUILD_DIR/stale"
reject catalog_check_file "$BUILD_DIR/stale"
(
  curl() {
    if [[ "$*" == *'/releases/latest/download/catalog.json'* ]]; then cp "$BUILD_DIR/local" "${@: -1}"
    else cp "$BUILD_DIR/stale" "${@: -1}"; fi
  }
  mirror=$(fetch_catalog "$BUILD_DIR/remote")
  [[ $mirror == "https://github.com/$GITHUB_REPO/releases/latest/download/catalog.json" ]]
  cmp "$BUILD_DIR/local" "$BUILD_DIR/remote"
)
printf '{"schema":1,"installer":"5.1.0","clients":[{"id":"xng","version":"0.44.0"},{"id":"xng","version":"0.44.0"}]}' > "$BUILD_DIR/bad"
reject catalog_check_file "$BUILD_DIR/bad"
printf '{"schema":1,"installer":"$(whoami)","clients":[{"id":"xng","version":"0.44.0"}]}' > "$BUILD_DIR/bad"
reject catalog_check_file "$BUILD_DIR/bad"
(
  curl() {
    [[ "$*" == *'https://install.airframes.sh/catalog.json'* ]] || exit 1
    cp "$BUILD_DIR/local" "${@: -1}"
  }
  [ "$(fetch_catalog "$BUILD_DIR/remote")" = https://install.airframes.sh/catalog.json ]
)
(
  curl() {
    local args="$*"
    if [[ "$args" == *'install.airframes.sh/catalog.json'* ]]; then cp "$BUILD_DIR/bad" "${@: -1}"
    elif [[ "$args" == *'raw.githubusercontent.com'* ]]; then cp "$BUILD_DIR/local" "${@: -1}"
    else exit 1; fi
  }
  CATALOG_ACTION=check; JSON_OUTPUT=true
  xng_latest_version() { echo 0.44.0; }
  xng_installed_version() { echo 0.43.2; }
  cmd_catalog > "$BUILD_DIR/comparison"
  python3 - "$BUILD_DIR/comparison" <<'PY'
import sys, json
d = json.load(open(sys.argv[1]))
assert "raw.githubusercontent.com" in d["source"]
assert d["changes"] == [dict(id="xng", current="0.43.2", available="0.44.0", installed=True)]
PY
)
echo "ok bundled catalog, validation, mirror fallback and structured candidate comparison"

(
  SELECTED_DECODERS=(dumpvdl2)
  STATION_IDENT=LEGACY; SELECTED_REGION=europe; SELECTED_METHOD=source
  SDR_SERIAL=RXA; SDR_INDEX=0; SDR_DEVICE=RXA
  save_config dumpvdl2 >/dev/null
  SELECTED_REGION=""; SELECTED_METHOD=binary; SDR_DEVICE=""; STATION_IDENT=""
  load_decoder_profile
  [ "$SDR_DEVICE:$SELECTED_METHOD:$SELECTED_REGION:$STATION_IDENT" = RXA:source:europe:LEGACY ]
  [ "$FREQUENCIES" = "${VDL2_FREQS[europe]}" ]
)
echo "ok legacy decoder profile keeps serial, region, frequencies and method"

echo old-unit > "$XNG_UNIT"; echo old-binary > "$XNG_LOCAL_BIN"
have_systemd() { return 0; }
xng_installed_version() { echo 0.43.2; }
xng_runs_where() { echo native; }
install_xng_native() {
  [ "$2" = stage ] && [ ! -f "$BUILD_DIR/unit.log" ] || exit 1
  XNG_STAGED="$BUILD_DIR/new-binary"
  echo new-binary > "$XNG_STAGED"
}
install_xng_service_native() { echo new-unit > "$XNG_UNIT"; }
verify_xng_station() { XNG_HEALTH=failed; }
cp "$toml" "$BUILD_DIR/before"
if activate_station native native 0.44.0 "$BUILD_DIR/new"; then exit 1; fi
grep -q new-binary "$XNG_LOCAL_BIN"
rollback_station
cmp "$BUILD_DIR/before" "$toml"
grep -qx old-unit "$XNG_UNIT"
grep -qx old-binary "$XNG_LOCAL_BIN"
grep -q 'start xng-station' "$BUILD_DIR/unit.log"
[ -z "$XNG_ROLLBACK" ]
(
  xng_latest_version() { echo 0.42.0; }
  activate_station() { echo "downgrade attempted" >&2; exit 1; }
  cmd_update
  xng_latest_version() { return 1; }
  reject cmd_update
)
(
  curl() { return 22; }
  reject verify_release_file https://github.com/airframesio/xng/releases/download/v0.43.2 xng.tar.gz "$BUILD_DIR/new"
)
echo "ok failed activation restores unit, executable and station. Offline, stale and unverifiable releases rejected"
