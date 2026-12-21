#!/usr/bin/env bash
# Offline tests, including the real app argument and profile renderers.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
AUTO_YES=true
IS_TTY=false
APP_METHOD=docker
APPS_DIR="$BUILD_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
AIRFRAMES_APP_SETTLE=0
RTLSDR_SERIALS=(RX01 RX02)
PLANE_KEY=bb00dd44-cfeb-4190-8a3c-d53bd1397355
STATION_UUID=199431e5-4dfa-4c87-8a97-0072813b875c
native_supported() { return 0; }
app_port_taken() { return 1; }
app_installed_how() { echo docker; }
host_address() { echo localhost; }
sudo() {
  # Only permit file operations in this test's private temporary directory.
  local v
  for v in "$@"; do [[ "$v" != /* || "$v" == "$BUILD_DIR/"* ]] || exit 1; done
  case "$1" in mkdir|cat|install|mv|tee) "$@" ;; *) exit 1 ;; esac
}
docker() {
  case "$1" in
    inspect) [[ "$*" != *managed-by* ]] || return 1; echo true ;;
    run) printf '%s\n' "$*" >> "$BUILD_DIR/run" ;;
    pull|network|rm) ;;
    *) exit 1 ;;
  esac
}
plan() { parse_args "$@"; plan_feeds; plan_apps; validate_feed_sources; }
reject() {
  if (plan "$@") >"$BUILD_DIR/rejected" 2>&1; then echo "unexpected success" >&2; exit 1; fi
}

(
  plan xng --feeds airframes
  [ ${#SELECTED_APPS[@]} -eq 0 ] && [ "$WANT_ADSB" = false ]
)
(
  plan dumpvdl2 --feeds airframes
  [ ${#SELECTED_APPS[@]} -eq 0 ]
)
reject xng --feeds airplanes-live
reject xng --feeds airframes,adsb-fi
reject adsb --feeds airplanes-live
reject readsb --feeds airframes
reject readsb --feeds bogus
reject readsb --feeds airplanes-live,airplanes-live
reject readsb --feeds none
reject readsb --feeds airplanes-live --lat 100 --lon 10 --alt 10
reject readsb --feeds plane-watch --planewatch-key PRIVATE
! grep -q PRIVATE "$BUILD_DIR/rejected"
reject readsb --feeds plane-watch --planewatch-key 00000000-0000-0000-0000-000000000000
reject readsb --feeds plane-watch --planewatch-key "$PLANE_KEY" --set plane-watch.BEASTHOST='bad host'
reject airplanes-live --feeds airplanes-live --set airplanes-live.BEASTPORT=70000
(
  plan readsb --feeds airplanes-live,plane-watch --planewatch-key "$PLANE_KEY" \
    --lat 38.6 --lon -120.9 --alt 245 --set plane-watch.ENABLE_MLAT=false
  [ "$(app_env_value plane-watch API_KEY "")" = "$PLANE_KEY" ]
  [ "$(app_env_value plane-watch ENABLE_MLAT true)" = false ]
  [ -z "$(app_env_value plane-watch LAT "")" ]
  [ "$(app_env_value airplanes-live BEASTHOST "")" = airframes-readsb ]
  [ "$(app_env_value airplanes-live ALT "")" = 245m ]
  [ "$(app_env_value airplanes-live ULTRAFEEDER_CONFIG "")" = "adsb,feed.airplanes.live,30004,beast_reduce_plus_out;mlat,feed.airplanes.live,31090,39003" ]
  apps_plan_lines > "$BUILD_DIR/summary"
  grep -q 'MLAT off' "$BUILD_DIR/summary"
  grep -q 'shares antenna position' "$BUILD_DIR/summary"
  ! grep -q "$PLANE_KEY" "$BUILD_DIR/summary"
)
(
  plan --feeds airplanes-live --set airplanes-live.BEASTHOST=receiver.local --set airplanes-live.BEASTPORT=31000
  [ "$(app_env_value airplanes-live BEASTHOST "")" = receiver.local ]
  [ "$(app_env_value airplanes-live ULTRAFEEDER_CONFIG "")" = "adsb,feed.airplanes.live,30004,beast_reduce_plus_out" ]
)
(
  plan readsb --app-method native --feeds airplanes-live
  [ "$(app_env_value airplanes-live BEASTHOST "")" = 127.0.0.1 ]
)
echo "ok Airframes, Beast input, explicit MLAT and private key handling"

reject ultrafeeder --app-method native --feeds adsb-fi
reject ultrafeeder readsb --feeds adsb-fi
reject ultrafeeder --feeds adsb-lol,
(
  plan ultrafeeder --feeds adsb-fi,adsb-lol,theairtraffic
  [ ! -e "$APPS_DIR/ultrafeeder" ]
  install_app ultrafeeder > /dev/null
  settings=$(grep '^ULTRAFEEDER_CONFIG=' "$APPS_DIR/ultrafeeder/env")
  for host in feed.adsb.fi in.adsb.lol feed.theairtraffic.com; do
    [[ "$settings" == *"adsb,$host,30004,beast_reduce_plus_out,uuid="* ]]
  done
  [[ "$settings" != *"$STATION_UUID"* && "$settings" != *mlat* && "$settings" != *airplanes.live* ]]
  [ "$(sort -u "$APPS_DIR/ultrafeeder/"*.uuid | wc -l)" -eq 3 ]
  save_app_profile ultrafeeder
  FEEDS_ARG=""; APP_SET=(); APP_VALUES=()
  load_app_profile ultrafeeder
  plan_feeds
  [ "ULTRAFEEDER_CONFIG=$(ultrafeeder_routes)" = "$settings" ]
  FEEDS_ARG=none
  plan_feeds
  [ -z "$(ultrafeeder_routes)" ]
)
echo "ok separate Ultrafeeder identities survive replay"

reject --feeds marinetraffic --set ais-catcher.MARINETRAFFIC=receiver.example:10110
reject ais-catcher --set ais-catcher.MARINETRAFFIC=receiver.example:10110
reject ais-catcher --feeds marinetraffic
reject ais-catcher --feeds aishub,vesselfinder --set ais-catcher.AISHUB=example.org:1234 --set ais-catcher.VESSELFINDER=EXAMPLE.ORG:1234
for dest in 'host:0' 'other:65536' '-u:10110' 'a..b:12' 'a:123:123' 'bad ip:10' '255.1.2.600:543' $'a\n-u bad:12' 'h:abc' 'h:12;cmd'; do
  reject ais-catcher --feeds aishub --set "ais-catcher.AISHUB=$dest"
done
(
  plan ais-catcher --feeds marinetraffic,vesselfinder,aishub \
    --set ais-catcher.MARINETRAFFIC=mt.example:10110 --set ais-catcher.VESSELFINDER=vf.example:10120 \
    --set ais-catcher.AISHUB=192.0.2.5:10130
  install_app ais-catcher > /dev/null
  grep -q -- '-u mt.example 10110 -u vf.example 10120 -u 192.0.2.5 10130$' "$BUILD_DIR/run"
  app_resolve ais-catcher
  ais_catcher_command > "$BUILD_DIR/config.cmd"
  grep -qx -- '-u vf.example 10120' "$BUILD_DIR/config.cmd"
  save_app_profile ais-catcher
  FEEDS_ARG=""; APP_SET=(); APP_VALUES=()
  load_app_profile ais-catcher
  plan_feeds
  [ "${AIS_DESTINATIONS[*]}" = "mt.example:10110 vf.example:10120 192.0.2.5:10130" ]
  FEEDS_ARG=none; APP_SET=(); APP_VALUES=()
  load_app_profile ais-catcher
  plan_feeds
  [ ${#AIS_DESTINATIONS[@]} -eq 0 ]
)
echo "ok AIS-Catcher native and Docker UDP routes, validation and removal"
