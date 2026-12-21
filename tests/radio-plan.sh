#!/usr/bin/env bash
# Offline fixtures. Never open a receiver or contact a directory.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
AUTO_YES=true
IS_TTY=false
STATION_IDENT=TEST
STATION_UUID=11111111-2222-4333-8444-555555555555
STATION_SUFFIX=false
XNG_SDRS=("airspy|R2.01|0|Airspy R2" "rtlsdr|00000001|0|RTL-SDR")
TOML="$BUILD_DIR/station.toml"
fetch_airband_directory() { echo "121.500|TEST TWR|5"; echo "121.800|TEST GND|5"; }
fail() { echo "FAIL $*" >&2; exit 1; }
plan() {
  XNG_MODES_ARG="$1"
  AIRBAND_CHANNELS=()
  default_jobs
  apply_modes_arg
  plan_channels
  choose_airband_channels
  render_station_toml > "$TOML"
}
reject() {
  if ( plan "$1" ) >"$BUILD_DIR/err" 2>&1; then fail "accepted $1"; fi
  grep -qiF "$2" "$BUILD_DIR/err" || { cat "$BUILD_DIR/err"; fail "missing diagnostic '$2' for $1"; }
}
plan 'R2.01=acars@131.55+131.725:vdl2@136.65+136.975,00000001=ais:vdes'
[[ "$(xng_job_spec 0)" == acars@131.55+131.725:vdl2@136.65+136.975 ]]
[[ "$(xng_job_spec 1)" == ais:vdes ]]
xng_has_job acars
xng_has_job vdl2
xng_has_job vdes
if xng_has_job vd; then fail "partial mode name"; fi
xng_plan_lines >"$BUILD_DIR/review"
grep -Fq 'acars@131.55+131.725:vdl2@136.65+136.975' "$BUILD_DIR/review"
python3 - "$TOML" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    s = tomllib.load(f)["session"]
assert [c["mode"] for c in s] == ["acars", "vdl2", "ais", "vdes"]
assert [c["sdr"] for c in s] == ["driver=airspy,serial=R2.01"]*2 + ["driver=rtlsdr,serial=00000001"]*2
assert s[0]["channels"] == ["131.55", "131.725"]
assert s[1]["channels"] == ["136.65", "136.975"]
assert "channels" not in s[2] and "channels" not in s[3]
PY
echo "ok shared selectors, mode discovery, automatic and manual channels"

# Optional schema smoke test with a real xng binary. Its parser validates
# every session before opening any SDR. A deliberately incomplete final
# session stops it exactly there (no hardware access, no network activity).
if [ -n "${XNG_TEST_BIN:-}" ]; then
  printf '\n[[session]]\nmode = "ais"\n' >> "$TOML"
  if "$XNG_TEST_BIN" station "$TOML" >"$BUILD_DIR/parser" 2>&1; then fail "sentinel ignored"; fi
  grep -q 'session 5: exactly one' "$BUILD_DIR/parser" || { cat "$BUILD_DIR/parser"; fail "xng schema"; }
  echo "ok xng station parser reached sentinel after four sessions"
fi

reject '1=acars:vdl2' 'channel span'
reject '1=acars@129.1+132.5' 'channel span'
reject '1=acars@131.55+131.550' 'duplicate acars'
reject '1=acars@131.55++131.725' 'Invalid channel'
reject '1=acars@131.5+NaN' 'Invalid channel'
reject '1=acars@0' 'Invalid acars'
reject '1=acars@131.55:acars@131.725' 'repeats acars'
reject '1=acars,00000001=ais' 'assigned twice'
reject '1=acars:' 'Malformed'
reject '1=acars,0=off:ais' 'off by itself'
reject '1=off@162' 'off by itself'
reject '1=ble' 'cannot run ble'
reject '1=bogus' 'unknown mode'
reject '1=ais@2400' 'Invalid ais'
reject '1=aprs@2400' 'tuning range'
XNG_VERSION=0.30.1
reject '1=ais:vdes' '0.31.0'
XNG_VERSION=
XNG_SDRS[0]="airspy|R2.01|0|Airspy Mini"
reject '0=acars@131.55:vdl2@136.975' 'channel span'
XNG_SDRS[0]="airspy|R2.01|0|Airspy R2"
reject '0=adsb:vdl2' 'dedicated'
reject '0=uat:ais' 'dedicated'
reject '0=off,1=off' 'at least one available'
reject '00000000=acars' 'no SDR'
ADSB_SOFTWARE=(readsb) ADSB_DEVICES=(00000001)
reject '1=ais' 'already in use'
ADSB_SOFTWARE=() ADSB_DEVICES=()
echo "ok malformed, incompatible and conflicting assignments rejected"

MIGRATING=true
MIG_FROM=(acarsdec) MIG_MODE=(acars) MIG_IDENT=(TEST-ACARS)
MIG_GAIN=(42) MIG_CHANNELS=(131.225,131.725)
plan '0=acars@131.55+131.725:vdl2,1=off'
grep -qxF 'airframes-station-id = "TEST-ACARS"' "$TOML"
grep -qxF 'gain = 42.0' "$TOML"
grep -qxF 'channels = ["131.55", "131.725"]' "$TOML"
[[ "$(grep -c '^channels =' "$TOML")" == 1 ]]
plan '0=vdl2:acars,1=off'
grep -qxF 'channels = ["131.225", "131.725"]' "$TOML"
MIGRATING=false
MIG_FROM=() MIG_MODE=() MIG_IDENT=() MIG_GAIN=() MIG_CHANNELS=()
echo "ok migrated gain and ident preserved, explicit channels override inherited list"

AF_USERNAME=test
plan '0=airband@121.5+121.8,1=off'
grep -qxF 'label = "TEST GND"' "$TOML"
plan '0=airband,1=off'
grep -qxF 'label = "TEST TWR"' "$TOML"
reject '0=airband@125.3' 'verify'
reject '0=airband@121.5,1=airband@121.500' 'assigned twice'
fetch_airband_directory() { touch "$BUILD_DIR/fetched"; return 1; }
XNG_SAVED_AIRBAND[0]='[{"freq":"131.5M","label":"Home tower"}]'
plan '0=airband@131.500:acars@131.55,1=off'
[[ ! -e "$BUILD_DIR/fetched" ]]
python3 - "$TOML" <<'PY'
import sys, tomllib
with open(sys.argv[1], "rb") as f:
    s = tomllib.load(f)["session"]
assert s[0]["airband"]["channel"] == [{"freq": "131.500", "label": "Home tower"}]
assert s[1]["mode"] == "acars" and s[1]["channels"] == ["131.55"]
PY
echo "ok ATC directory, duplicate stream detection and offline saved labels"

XNG_SDRS=("rtlsdr|DUP|0|RTL-SDR" "rtlsdr|DUP|1|RTL-SDR")
reject 'DUP=acars' 'Ambiguous SDR serial'
reject '0=acars,1=off' 'Ambiguous rtlsdr serial'
XNG_SDRS=("rtlsdr|unknown|0|RTL-SDR")
plan '0=ais:vdes'
[[ "$(grep -c '^sdr = "driver=rtlsdr"$' "$TOML")" == 2 ]]
echo "ok duplicate serials and lone unnamed radio"
