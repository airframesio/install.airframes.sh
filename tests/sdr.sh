#!/usr/bin/env bash
# Synthetic USB topology, no devices, network calls, Docker or package manager.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
reject() {
  if ( "$@" ) > "$BUILD_DIR/rejected" 2>&1; then
    echo "Expected rejection from $*" >&2
    exit 1
  fi
}
sudo() {
  [ "$1" = tee ] && [[ "$2" == "$BUILD_DIR/"* ]] || exit 1
  "$@"
}
native_supported() { return 0; }
adsb_source_ready() { return 1; }
OS=linux
AUTO_YES=true
APP_METHOD=native
CONFIG_DIR="$BUILD_DIR"
APPS_DIR="$BUILD_DIR/apps"
XNG_CONFIG_DIR="$BUILD_DIR/xng"
AIRFRAMES_SYSFS_USB="$BUILD_DIR/usb"
mkdir -p "$APPS_DIR" "$AIRFRAMES_SYSFS_USB/usb1" "$XNG_CONFIG_DIR"
echo 480 > "$AIRFRAMES_SYSFS_USB/usb1/speed"
radio() {
  local dev="$AIRFRAMES_SYSFS_USB/$1"
  mkdir -p "$dev"
  echo "${2%:*}" > "$dev/idVendor"
  echo "${2#*:}" > "$dev/idProduct"
  echo "$3" > "$dev/serial"
  echo "$4" > "$dev/speed"
  echo "${5:-}" > "$dev/product"
}
radio 1-1.1 0bda:2838 00000008 480 'RTL-SDR Blog V4'
radio 1-1.2 0bda:2832 SECOND 480
radio 2-1 1d50:60a1 'AIRSPY SN:26A464DC28874393' 480 'Airspy Mini'
radio 2-2 03eb:800c 'AIRSPY HF+ SN: aa11' 480
radio 3-3 1df7:3060 'ABC' 12
radio 4-1 1d50:6089 $'bad|serial\nhardware_note=forged' 480
radio 4-2 0000:0000 IGNORE 480
detect_rtlsdr_serials
detect_xng_sdrs
[ "${#XNG_SDRS[@]}" = 6 ]
[ "${XNG_SDRS[0]}" = 'rtlsdr|00000008|0|RTL-SDR Blog V4' ]
[ "${XNG_SDRS[2]}" = 'airspy|26A464DC28874393|0|Airspy Mini' ]
[ "${XNG_SDRS[3]}" = 'airspyhf|AA11|0|Airspy HF+' ]
[ "${XNG_SDRS[4]}" = 'sdrplay|ABC|0|SDRplay RSPdx-R2' ]
[ "${XNG_SDRS[5]}" = 'hackrf|unknown|0|HackRF' ]
sdr_detect_lines > "$BUILD_DIR/usb-lines"
grep -qxF 'usb=0|1-1.1|480' "$BUILD_DIR/usb-lines"
grep -qF '2 radios share USB bus 1 (about 35 MB/s' "$BUILD_DIR/usb-lines"
grep -qF 'SDR 4 negotiated only 12 Mbit/s' "$BUILD_DIR/usb-lines"
grep -qF 'SDR 5 has no usable serial' "$BUILD_DIR/usb-lines"
RTLSDR_ORDER_KNOWN=true
RTLSDR_SERIALS=(SECOND 00000008)
detect_xng_sdrs
[ "${SDR_USB_PORT[1]}" = "1-1.1" ]
[ "${SDR_USB_PORT[0]}" = "1-1.2" ]
echo "ok USB paths, labels, device order, serial normalization and advisories"

(
  parse_args dumpvdl2 dumphfdl --device dumphfdl=SECOND,dumpvdl2=00000008
  check_sdr_for_decoders
  select_decoder_sdr dumpvdl2
  [[ "$(build_run_command dumpvdl2)" == *'--rtlsdr 1 '* ]]
  select_decoder_sdr dumphfdl
  [[ "$(build_run_command dumphfdl)" == *'driver=rtlsdr,serial=SECOND '* ]]
  reject adsb_pick_device
  SDR_DEVICE=dumpvdl2=SECOND,dumphfdl=0
  reject check_sdr_for_decoders
  SDR_DEVICE=dumpvdl2=ABSENT
  reject check_sdr_for_decoders
  SDR_DEVICE=acarsdec=SECOND
  reject check_sdr_for_decoders
  SDR_DEVICE='SECOND;bad'
  reject check_sdr_for_decoders
)
(
  parse_args acarsdec dumpvdl2
  check_sdr_for_decoders
  [ "${CLASSIC_INDEX[acarsdec]}" != "${CLASSIC_INDEX[dumpvdl2]}" ]
  SELECTED_DECODERS+=(vdlm2dec)
  reject check_sdr_for_decoders
)
(
  ADSB_SOFTWARE=(readsb)
  ADSB_DEVICES=(SECOND)
  parse_args acarsdec
  check_sdr_for_decoders
  [ "$SDR_SERIAL" = 00000008 ]
  SDR_DEVICE=SECOND; SDR_DEVICE_SET_BY_USER=true
  reject check_sdr_for_decoders
)
(
  ACARS_SOFTWARE=(docker:airframes-dumpvdl2)
  printf '{\n  "sdrType": "rtlsdr",\n  "device": "SECOND"\n}\n' > "$CONFIG_DIR/dumpvdl2.json"
  parse_args acarsdec
  check_sdr_for_decoders
  [ "$SDR_SERIAL" = 00000008 ]
  SDR_DEVICE_SET_BY_USER=true; SDR_DEVICE=SECOND
  reject check_sdr_for_decoders
  SELECTED_DECODERS=(dumpvdl2)
  check_sdr_for_decoders
  [ "$SDR_SERIAL" = SECOND ]
  SELECTED_DECODERS=(); SELECTED_APPS=(rtl-433)
  plan_apps
  [ "${APP_VALUES[rtl-433.RTL_433_SERIAL]}" = 00000008 ]
)
echo "ok classic assignments, deduplication and ADS-B exclusion"

(
  parse_args acarsdec --device SECOND rtl-433
  plan_apps
  [ "${APP_VALUES[rtl-433.RTL_433_SERIAL]}" = 00000008 ]
  check_sdr_for_decoders
  [ "$SDR_SERIAL" = SECOND ]
  APP_SET[rtl-433.RTL_433_SERIAL]=SECOND
  reject plan_apps
)
(
  parse_args rtl-433 --set rtl-433.RTL_433_SERIAL=0
  plan_apps
  [ "${APP_VALUES[rtl-433.RTL_433_SERIAL]}" = SECOND ]
  mkdir -p "$APPS_DIR/rtl-433"
  save_app_serial rtl-433
  APP_SDR_TAKEN=(); APP_SET=(); SELECTED_APPS=(dump978)
  RTLSDR_SERIALS=(00000008 SECOND)
  plan_apps
  [ "${APP_SDR_TAKEN[1]}" = rtl-433 ]
  [ "${APP_VALUES[dump978.DUMP978_RTLSDR_DEVICE]}" = 00000008 ]
  SELECTED_APPS=(readsb)
  reject plan_apps
  rm "$APPS_DIR/rtl-433/serial"
)
(
  parse_args xng --modes SECOND=acars rtl-433 --set rtl-433.RTL_433_SERIAL=SECOND
  reject plan_apps
  APP_SET[rtl-433.RTL_433_SERIAL]=AA11
  reject plan_apps
  APP_SET[rtl-433.RTL_433_SERIAL]=missing
  reject plan_apps
  APP_SET=()
  plan_apps
  [ "${APP_VALUES[rtl-433.RTL_433_SERIAL]}" = 00000008 ]
)
(
  parse_args readsb
  echo 'sdr = "driver=rtlsdr,serial=SECOND"' > "$XNG_CONFIG_DIR/station.toml"
  plan_apps
  [ "${APP_VALUES[readsb.READSB_RTLSDR_DEVICE]}" = 00000008 ]
  APP_SET[readsb.READSB_RTLSDR_DEVICE]=SECOND
  reject plan_apps
  rm "$XNG_CONFIG_DIR/station.toml"
)
(
  RTLSDR_SERIALS=(DUP DUP)
  detect_xng_sdrs
  sdr_detect_lines > "$BUILD_DIR/dup"
  grep -qF 'both report DUP' "$BUILD_DIR/dup"
  parse_args readsb
  reject plan_apps
  APP_SET[readsb.READSB_RTLSDR_DEVICE]=DUP
  reject plan_apps
)
(
  parse_args acarsdec adsb --adsb-device SECOND
  check_sdr_for_decoders
  adsb_pick_device
  [ "$SDR_SERIAL" = 00000008 ]
  [ "$ADSB_SDR_DEVICE" = SECOND ]
)
(
  parse_args ais-catcher readsb
  RTLSDR_SERIALS=(SECOND)
  plan_apps
  [ "${APP_VALUES[readsb.READSB_RTLSDR_DEVICE]}" = SECOND ]
  [ "${APP_VALUES[ais-catcher.AIS_SERIAL]}" = 26A464DC28874393 ]
  mkdir -p "$APPS_DIR/ais-catcher"
  save_app_serial ais-catcher
  collect_old_decoders() { OLD_DECODERS=($'docker\tairframes-ais-catcher\tAIS-catcher\tais'); }
  find_old_decoders
  [ "${#OLD_DECODERS[@]}" = 0 ]
)
echo "ok mixed deployments, stable app serials, duplicate detection and reserved radios"
