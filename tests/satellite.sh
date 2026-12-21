#!/usr/bin/env bash
# Offline planner and launch tests. No package manager, Docker daemon or radio.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
AUTO_YES=true
IS_TTY=false
APP_METHOD=native
APPS_DIR="$BUILD_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
RTLSDR_SERIALS=(TEST01 TEST02)
STATION_IDENT=""
native_supported() { return 0; }
sudo() {
  case "$1" in
    systemctl) echo "$*" >>"$BUILD_DIR/systemd" ;;
    tee) if [[ "$2" == /etc/systemd/system/* ]]; then cat > "$BUILD_DIR/${2##*/}"; else "$@"; fi ;;
    rm) [[ "$3" == "$BUILD_DIR/"* && "${4:-$BUILD_DIR/}" == "$BUILD_DIR/"* ]] || exit 1
        "$@" ;;
    install|chmod|mkdir) "$@" ;;
    *) echo "unexpected sudo $*" >&2; exit 1 ;;
  esac
}
trap 'echo "FAIL line $LINENO" >&2' ERR
fail() { echo "FAIL $*" >&2; exit 1; }
reject() {
  if ( "$@" ) >/dev/null 2>&1; then fail "accepted $*"; fi
}
XNG_SDRS=("rtlsdr|TEST01|0|RTL-SDR" "hackrf|TEST02|0|HackRF")
station() {
  XNG_MODES_ARG="$1"
  XNG_JOBS=(off off)
  XNG_MHZ=()
  apply_modes_arg
  plan_channels
  render_station_toml > "$BUILD_DIR/station.toml"
}
station 'TEST01=aero-l@1545.075,1=drone-rf'
grep -Fqx 'channels = ["1545.075"]' "$BUILD_DIR/station.toml"
grep -Fqx 'center = "2440"' "$BUILD_DIR/station.toml"
grep -Fqx 'sample-rate = 20000000' "$BUILD_DIR/station.toml"
station '0=aero-c@1545.67,1=rid-bt@2426'
grep -Fqx 'channels = ["2426"]' "$BUILD_DIR/station.toml"
grep -Fqx 'sample-rate = 4000000' "$BUILD_DIR/station.toml"
station '0=vor@113.2,1=ils@110.3'
station '0=dme@1000,1=ils@334.7'
station '0=ft4,1=wspr'
station '0=ft8'
for arg in 0=vor 0=vor@110.3 0=aero-c@3600 1=ils@113.2 1=ils@329.3x 1=rid-bt@2403 0=rid-bt 0=ft8@0 1=aero-l@0; do
  reject station "$arg"
done
echo "ok station modes and receiver frequencies"

for a in jaero iridium-toolkit iridium-sniffer gr-iridium sdrreceiver aero-cli inmarsat-sniffer; do
  mkdir -p "$APPS_DIR/$a" "$BUILD_DIR/img-$a"
  satellite_context "$a" "$BUILD_DIR/img-$a"
  bash -n "$BUILD_DIR/img-$a/build.sh"
  grep -q "${APP_REVISION[$a]}" "$BUILD_DIR/img-$a/build.sh"
  grep -q "git ca-certificates " "$BUILD_DIR/img-$a/Dockerfile"
done
echo "ok seven pinned Docker contexts"

SELECTED_APPS=(iridium-sniffer gr-iridium)
APP_SET=([iridium-sniffer.RUN]=feed)
reject plan_apps
APP_SET[iridium-sniffer.STATION]='bad;command'
reject plan_apps
APP_SET[iridium-sniffer.STATION]=TEST
APP_SET[gr-iridium.RUN]=local
APP_SET[gr-iridium.SDR]=TEST01
plan_apps
[ "${APP_VALUES[iridium-sniffer.SDR]}" = TEST02 ]
[ "${APP_VALUES[gr-iridium.SDR]}" = TEST01 ]
for a in "${SELECTED_APPS[@]}"; do
  app_resolve "$a"
  satellite_config "$a"
  bash -n "$APPS_DIR/$a/start"
done
grep -q 'driver=rtlsdr,serial=TEST01' "$APPS_DIR/gr-iridium/receiver.conf"
grep -q 'iridium-sniffer TEST02 feed TEST' "$APPS_DIR/iridium-sniffer/start"
APP_SDR_TAKEN=()
reserve_satellites
[ "${APP_SDR_TAKEN[1]}" = iridium-sniffer ]
[ "${APP_SDR_TAKEN[0]}" = gr-iridium ]
SELECTED_APPS=(aero-cli)
APP_SET=([aero-cli.RUN]=local [aero-cli.BAND]=C [aero-cli.MHZ]=1545.67)
reject plan_apps
echo "ok service serial reservation, identity and conflicts"

APPS_DIR="$BUILD_DIR/fresh"
mkdir -p "$APPS_DIR/aero-cli"
APP_SDR_TAKEN=()
APP_VALUES=()
plan_apps
app_resolve aero-cli
satellite_config aero-cli
bash -n "$APPS_DIR/aero-cli/start"
grep -Fqx '1\frequency=1545670000' "$APPS_DIR/aero-cli/receiver.ini"
grep -Fqx 'zmq_address=tcp://127.0.0.1:6004' "$APPS_DIR/aero-cli/receiver.ini"
echo "ok downconverted Aero receiver configuration"

# Stub the programs, then execute the actual rendered scripts without a radio.
mkdir "$BUILD_DIR/bin"
cat >"$BUILD_DIR/bin/mock" <<'EOF'
#!/bin/bash
echo "$0 $*" >> "$LOG"
# The real publisher stays up until the decoder exits. Otherwise wait -n
# can kill the mock decoder before its argument check has been recorded.
if [ "${0##*/}" = aero-publish ]; then exec sleep 10; fi
EOF
chmod +x "$BUILD_DIR/bin/mock"
for cmd in inmarsat-sniffer iridium-sniffer aero-publish aero-decode iridium-extractor iridium-parser iridium-toolkit iridium-acars-to-airframes; do
  ln -s mock "$BUILD_DIR/bin/$cmd"
done
export LOG="$BUILD_DIR/commands"
run_mock() {
  sed -e "s|/usr/local/bin:/usr/bin:/bin|$BUILD_DIR/bin:/usr/bin:/bin|" \
      -e "s|/opt/airframes/gr-iridium/toolkit|$BUILD_DIR/bin|" "$1/start" > "$1/check"
  bash "$1/check"
}
run_mock "$APPS_DIR/aero-cli"
grep -q -- '--burst' "$LOG"
run_mock "$BUILD_DIR/apps/gr-iridium"
grep -q 'iridium-toolkit -m acars' "$LOG"
if grep -Eq 'feed.airframes.io|iridium-acars-to-airframes|--feed' "$LOG"; then fail "unrequested feed"; fi
run_mock "$BUILD_DIR/apps/iridium-sniffer"
grep -q -- '--feed --station=TEST' "$LOG"
echo "ok local and opt-in forwarding commands"

# Simulate a mixed station, with the second radio reserved by serial for xng.
APPS_DIR="$BUILD_DIR/mixed"
APP_SDR_TAKEN=()
APP_VALUES=()
WANT_XNG=true
XNG_MODES_ARG=TEST02=vor@113.2
APP_SET=([aero-cli.RUN]=feed [aero-cli.STATION]=TEST [aero-cli.MHZ]=1545.075)
plan_apps
[ "${APP_VALUES[aero-cli.SDR]}" = TEST01 ]
app_resolve aero-cli
mkdir -p "$APPS_DIR/aero-cli"
SDR_UDEV_RULE="$BUILD_DIR/udev"
touch "$SDR_UDEV_RULE"
satellite_native_start aero-cli
grep -q "^ExecStart=/bin/bash $APPS_DIR/aero-cli/start" "$BUILD_DIR/airframes-aero-cli.service"
grep -qx 'DynamicUser=yes' "$BUILD_DIR/airframes-aero-cli.service"
grep -qx 'systemctl restart airframes-aero-cli' "$BUILD_DIR/systemd"
run_mock "$APPS_DIR/aero-cli"
grep -q -- '-s TEST -f jsondump=udp://feed.airframes.io:5571' "$LOG"
echo "ok explicit xng assignment, native unit and Aero feeding"

# No need to contact a real Docker daemon to test the lifecycle.
docker() {
  echo "$*" >>"$BUILD_DIR/docker"
  case "$*" in
    "inspect -f {{.State.Status}}"*) echo running ;;
    "inspect -f "*managed-by*) echo "${CONTAINER_OWNER:-airframes-installer:gr-iridium}" ;;
    "image inspect -f "*managed-by*) echo "airframes-installer:gr-iridium" ;;
  esac
}
DOCKER=(docker)
AIRFRAMES_APP_SETTLE=0
APPS_DIR="$BUILD_DIR/containers"
APP_SDR_TAKEN=()
APP_VALUES=()
APP_METHOD=docker
SELECTED_APPS=(gr-iridium)
APP_SET=([gr-iridium.RUN]=feed [gr-iridium.STATION]=TEST)
plan_apps
image=$(app_image gr-iridium)
install_satellite_docker gr-iridium "$image"
grep -q "^build -t $image " "$BUILD_DIR/docker"
grep -q "^run .*--restart unless-stopped .* $image /bin/bash /station/start" "$BUILD_DIR/docker"
run_mock "$APPS_DIR/gr-iridium"
grep -q 'iridium-toolkit -m acars -a json --station TEST' "$LOG"
grep -q 'iridium-acars-to-airframes' "$LOG"
CONTAINER_OWNER=someone-else reject satellite_docker_stop gr-iridium
CONTAINER_OWNER=airframes-installer:jaero reject satellite_docker_stop gr-iridium
! grep -q '^rm ' "$BUILD_DIR/docker" || fail "removed an unowned container"
APP_VALUES[gr-iridium.RUN]=manual
install_satellite_docker gr-iridium "$image"
grep -qx 'rm -f airframes-gr-iridium' "$BUILD_DIR/docker"
[ ! -f "$APPS_DIR/gr-iridium/serial" ]
[ "$(app_state gr-iridium)" = installed ]
remove_app gr-iridium docker
grep -qx "image rm $image" "$BUILD_DIR/docker"
[ ! -d "$APPS_DIR/gr-iridium" ]
echo "ok Docker service, gr-iridium feeding, ownership, manual mode and removal"

WANT_XNG=false
RTLSDR_SERIALS=(unknown DUP DUP GOOD)
APP_SET=([gr-iridium.RUN]=local)
APP_SDR_TAKEN=()
plan_apps
[ "${APP_VALUES[gr-iridium.SDR]}" = GOOD ]
RTLSDR_SERIALS=(DUP DUP)
reject plan_apps
echo "ok unavailable and duplicate serials"

APPS_DIR="$BUILD_DIR/sniffers"
mkdir -p "$APPS_DIR/inmarsat-sniffer" "$APPS_DIR/iridium-sniffer"
RTLSDR_SERIALS=(TEST01)
APP_SET=([inmarsat-sniffer.RUN]=local)
SELECTED_APPS=(inmarsat-sniffer)
APP_SDR_TAKEN=()
reject plan_apps
APP_SET[inmarsat-sniffer.SAT]=F1
APP_SET[inmarsat-sniffer.MODE]=stdc
reject plan_apps
APP_SET[inmarsat-sniffer.SAT]=AF1
APP_SET[inmarsat-sniffer.MODE]=full
reject plan_apps
mkdir -p "$AIRFRAMES_SYSFS_USB/hackrf"
echo 1d50 > "$AIRFRAMES_SYSFS_USB/hackrf/idVendor"
echo 6089 > "$AIRFRAMES_SYSFS_USB/hackrf/idProduct"
echo ABC123 > "$AIRFRAMES_SYSFS_USB/hackrf/serial"
APP_SET[inmarsat-sniffer.SDR]=TEST01
reject plan_apps
unset 'APP_SET[inmarsat-sniffer.SDR]'
plan_apps
app_resolve inmarsat-sniffer
satellite_config inmarsat-sniffer
run_mock "$APPS_DIR/inmarsat-sniffer"
grep -q 'inmarsat-sniffer -i hackrf-ABC123 --satellite=AF1 --mode=full -r 12000000$' "$LOG"
APP_SET[inmarsat-sniffer.RUN]=feed
APP_SET[inmarsat-sniffer.STATION]=TEST
reject plan_apps
APP_SET[inmarsat-sniffer.MODE]=aero
APP_SET[inmarsat-sniffer.SDR]=TEST01
plan_apps
app_resolve inmarsat-sniffer
satellite_config inmarsat-sniffer
printf '#!/bin/sh\necho "192.0.2.5 STREAM feed.airframes.io"\n' > "$BUILD_DIR/bin/getent"
chmod +x "$BUILD_DIR/bin/getent"
run_mock "$APPS_DIR/inmarsat-sniffer"
grep -q 'soapy:driver=rtlsdr,serial=TEST01 .*--station-id=TEST --udp=192.0.2.5:5571' "$LOG"
APP_SDR_TAKEN=()
APP_SET=([iridium-sniffer.RUN]=local)
SELECTED_APPS=(iridium-sniffer)
plan_apps
app_resolve iridium-sniffer
satellite_config iridium-sniffer
run_mock "$APPS_DIR/iridium-sniffer"
grep -q 'iridium-sniffer -i hackrf-ABC123 -r 10000000 .*--acars-json$' "$LOG"
echo "ok Inmarsat plans, HackRF selection and opt-in UDP destination"

dpkg() { echo "$ARCH_TEST"; }
SELECTED_APPS=(hfdl-autopilot)
ARCH_TEST=arm64
reject plan_app_methods
APP_METHOD=native
ARCH_TEST=amd64
reject plan_app_methods
for ARCH_TEST in arm64 armhf; do
  plan_app_methods
  [ "${APP_HOW[hfdl-autopilot]}" = native ]
done
echo "ok archived scheduler limited to native ARM releases"
