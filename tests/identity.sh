#!/usr/bin/env bash
# Offline registration, UUID routing, version compatibility and gateway status.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
fail() { echo "FAIL $*" >&2; exit 1; }
reject() {
  if ( "$@" ) >/dev/null 2>&1; then fail "accepted $*"; fi
}
XNG_CONFIG_DIR="$BUILD_DIR/xng"
mkdir -p "$XNG_CONFIG_DIR"
toml="$XNG_CONFIG_DIR/station.toml"
uuid_a=57d0d635-68a8-4af2-b580-69e79a9be9a6
uuid_b=3f2b8c1e-7d4a-4c9e-9b1f-2a6e5d4c3b2a
WANT_XNG=true
AUTO_YES=true
IS_TTY=false
XNG_SDRS=("rtlsdr|SDR1|0|RTL-SDR")
XNG_JOBS=(vdl2)

(
  parse_args xng --station-id test-station --station-uuid "${uuid_a^^}" --transport quic
  load_station_identity
  validate_station_identity
  render_station_toml > "$toml"
  grep -Fxq 'station-id = "TEST-STATION"' "$toml"
  grep -Fxq "station-uuid = \"$uuid_a\"" "$toml"
  grep -Fxq 'auto-suffix = false' "$toml"
  grep -Fxq 'transport = "quic-only"' "$toml"
  reject validate_xng_identity_version 0.27.0
  reject validate_xng_identity_version 0.28.0
  validate_xng_identity_version 0.29.0
)
cat >>"$toml" <<EOF
airframes-station-id = "OLD-NAME"
airframes-station-uuid = "$uuid_b"
[outputs.airband.atc]
station-uuid = "$uuid_b"
EOF
(
  load_station_identity
  validate_station_identity
  [ "$STATION_UUID:$STATION_IDENT:$FEED_TRANSPORT" = "$uuid_a:TEST-STATION:quic" ]
  parse_args xng --station-uuid legacy --station-id renamed --transport udp
  load_station_identity
  validate_station_identity
  [ -z "$STATION_UUID" ] && [ "$STATION_SUFFIX" = true ] || fail "legacy override"
  [ "$STATION_IDENT:$FEED_TRANSPORT" = RENAMED:ports ]
  render_station_toml > "$BUILD_DIR/legacy"
  grep -Fxq 'transport = "ports"' "$BUILD_DIR/legacy"
  if grep -q 'station-uuid' "$BUILD_DIR/legacy"; then fail "stale pin"; fi
)
(
  COMMAND=update
  load_station_identity
  validate_station_identity
  reject validate_xng_identity_version 0.23.1
  validate_xng_identity_version 0.43.2
)
echo "ok station UUID scope, reconfiguration and pinned versions"

for bad in not-a-uuid 00000000-0000-0000-0000-000000000000 "${uuid_a/4af2/0af2}" "${uuid_a/b580/1580}" "$uuid_a"$'\n'; do
  STATION_UUID="$bad" reject validate_station_identity
done
FEED_TRANSPORT=banana reject validate_station_identity
WANT_XNG=false STATION_UUID="$uuid_a" reject validate_station_identity
WANT_XNG=false FEED_TRANSPORT_SET=true FEED_TRANSPORT=quic reject validate_station_identity
STATION_IDENT=Z reject validate_station_identity
STATION_IDENT='bad"key' reject validate_station_identity
(
  validate_xng_identity_version 0.23.1
  STATION_IDENT=KE-HOME
  render_station_toml > "$BUILD_DIR/old"
  if grep -E 'transport|station-uuid' "$BUILD_DIR/old"; then fail "unsupported keys in old TOML"; fi
)
echo "ok invalid UUIDs and names rejected, legacy decoder and version gates"

AF_ACCESS_TOKEN=fake-access
STATION_IDENT=XX-KSEA
response="{\"station\":{\"ident\":\"KE-RENAMED\",\"uuid\":\"$uuid_b\"},\"created\":false}"
af_post() {
  [ "$1" = /feeder/station ] && [ "$3" = fake-access ] || fail "unexpected request"
  printf '%s' "$2" > "$BUILD_DIR/request.json"
  AF_HTTP="${test_http:-200}"; AF_BODY="$response"
}
(
  # The existing UUID wins over a different API response.
  load_station_identity
  validate_station_identity
  reject register_station
  grep -Fq "\"uuid\": \"$uuid_a\"" "$BUILD_DIR/request.json"
  test_http=409 reject register_station
  response='{"station":{"ident":"XX","uuid":"invalid"}}' reject register_station
)
mv "$toml" "$BUILD_DIR/original"
(
  # New signed-in station adopts the UUID and name returned by Airframes.
  register_station >/dev/null
  [ "$STATION_UUID:$STATION_IDENT" = "$uuid_b:KE-RENAMED" ]
  grep -Fq '"source_type": "vdl"' "$BUILD_DIR/request.json"
  render_station_toml > "$BUILD_DIR/signed-in"
  grep -Fxq 'transport = "quic"' "$BUILD_DIR/signed-in"
  grep -Fxq 'auto-suffix = false' "$BUILD_DIR/signed-in"
  grep -Fxq "station-uuid = \"$uuid_b\"" "$BUILD_DIR/signed-in"
)
(
  # A legacy station retains its original per-mode slots on sign-in.
  cp "$BUILD_DIR/old" "$toml"
  COMMAND=signin
  load_station_identity
  register_station >/dev/null
  [ -z "$STATION_UUID" ]
  grep -Fq '"ident": "XX-KSEA-VDL2"' "$BUILD_DIR/request.json"
  if grep -q '"uuid"' "$BUILD_DIR/request.json"; then fail "legacy slot remapped"; fi
)
(
  XNG_JOBS=(adsb)
  af_post() { fail "registered ADS-B as Airframes"; }
  register_station
)
echo "ok API source type, rename, UUID conflict, legacy sign-in and ADS-B exclusion"

curl() {
  printf '%s\n' '{"enabled":true,"connected":true,"transport":"tcp","account":{"username":"PRIVATE"},"feeds":[{"state":"open"},{"state":"refused","refused":{"message":"SECRET"}}]}'
}
report=$(xng_gateway_status)
[[ "$report" == *"connected over TLS/TCP"*"1 open, 1 refused"* ]]
[[ "$report" != *PRIVATE* && "$report" != *SECRET* ]]
echo "ok gateway status reports negotiated transport and redacts remote details"
