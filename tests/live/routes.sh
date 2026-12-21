#!/usr/bin/env bash
# Run in an isolated Linux container with no USB passthrough and no network.
# Load generated files in a real release, then exercise the shared-radio
# runtime with silent sample data. No antenna or live feed is involved.
set -euo pipefail
script=${1:-/t/installer}
binary=${2:-/usr/local/bin/xng}
if [ ! -e /sys/class/net/lo ] || [ -e /dev/bus/usb ] ||
   find /sys/class/net -maxdepth 1 -type l ! -name lo | grep -q .; then
  echo "Run with docker --network none and no USB devices" >&2
  exit 1
fi
source <(sed '/^# Entry point\./,$d' "$script")
XNG_CONFIG_DIR="$BUILD_DIR/station"
mkdir -p "$XNG_CONFIG_DIR"
WANT_XNG=true
STATION_IDENT=TEST-ONLY
STATION_UUID=9362aec0-fad4-4b3e-b14d-f8d56f93c45f
STATION_SUFFIX=false
XNG_HTTP_PORT=8080
XNG_METRICS_PORT=9090
DATALINK_DEST=acars-router
XNG_SDRS=('rtlsdr|RX_TEST|0|RTL-SDR Blog V4')
"$binary" --version
for row in 'acars@131.55+131.725 auto' 'hfdl quic' 'ais:vdes ports' 'adsb auto'; do
  (
    read -r assignment FEED_TRANSPORT <<< "$row"
    XNG_MODES_ARG="RX_TEST=$assignment"
    if [ "$assignment" = hfdl ]; then SELECTED_APPS=(hfdl-observer); fi
    default_jobs
    apply_modes_arg
    plan_channels
    render_station_toml > "$XNG_CONFIG_DIR/station.toml"
    log="$BUILD_DIR/station.log"
    timeout 12 "$binary" -v station "$XNG_CONFIG_DIR/station.toml" > "$log" 2>&1 || true
    cat "$log"
    grep -Fq 'rtlsdr_get_index_by_serial(RX_TEST)' "$log"
    echo "ok real xng read $assignment with $FEED_TRANSPORT"
  )
done

# xng's shared-capture replay hook substitutes a raw u16r input for the
# hardware without changing the installer's TOML or the radio grouping.
# Keep the input open while checking the dashboard, then require clean EOF.
for assignment in 'ais:vdes' 'acars@135.55+135.725:vdl2@136.975' 'hfdl@8.924+8.955:dsc@8.4145'; do
  (
    FEED_TRANSPORT=ports
    XNG_MODES_ARG="RX_TEST=$assignment"
    if [[ "$assignment" == hfdl@* ]]; then SELECTED_APPS=(hfdl-observer); fi
    default_jobs
    apply_modes_arg
    plan_channels
    config="$XNG_CONFIG_DIR/station.toml"
    render_station_toml > "$config"
    log="$BUILD_DIR/replay.log"
    timeout -k 2 15 python3 -I - "$binary" "$config" "$assignment" "$log" <<'PY'
import http.client, json, os, subprocess, sys, time

binary, config, assignment, log = sys.argv[1:]
expected = {}
for part in assignment.split(":"):
    mode, _, channels = part.partition("@")
    expected[mode] = [float(n) for n in channels.split("+")] if channels else None

def dashboard(endpoint):
    conn = http.client.HTTPConnection("127.0.0.1", 8080, timeout=1)
    try:
        conn.request("GET", "/api/" + endpoint)
        res = conn.getresponse()
        assert res.status == 200, (endpoint, res.status)
        return json.load(res)
    finally:
        conn.close()

samples = 262144
with open(log, "w") as output:
    station = subprocess.Popen([binary, "-v", "station", config],
        env={**os.environ, "XNG_SHARED_REPLAY": "/dev/stdin"},
        stdin=subprocess.PIPE, stdout=output, stderr=subprocess.STDOUT)
    try:
        # Midscale 12-bit real samples. Two input words per complex IQ pair.
        station.stdin.write(b"\x00\x08" * (2 * samples))
        station.stdin.flush()
        deadline = time.monotonic() + 7
        radios = []
        while station.poll() is None and time.monotonic() < deadline:
            try:
                radios = dashboard("radios")["radios"]
            except (ConnectionError, TimeoutError):
                time.sleep(0.05)
                continue
            if len(radios) == 1 and {m["mode"]: m["samples"] for m in radios[0]["modes"]} == dict.fromkeys(expected, samples):
                break
            time.sleep(0.05)
        else:
            raise AssertionError(("shared input did not reach both decoders", radios))
        radio, = radios
        assert radio["driver"] == "file" and radio["serial"] == "RX_TEST", radio
        assert radio["samples"] == samples and not radio["dropped_samples"] and not radio["errors"], radio
        state = dashboard("state")
        assert state["station"] == "TEST-ONLY" and not any(state["totals"].values()), state["totals"]
        sessions = state["sessions"]
        assert len(sessions) == 2 and {s["mode"] for s in sessions} == expected.keys(), sessions
        for session in sessions:
            assert session["sdr"] == radio["sdr"] and session["sample_rate"] == radio["sample_rate"], session
            assert round(session["center_mhz"] * 1e6) == radio["center_hz"], session
            channels = expected[session["mode"]]
            assert session["channels"] and (channels is None or session["channels"] == channels), session
        station.stdin.close()
        assert station.wait(timeout=4) == 0, station.returncode
    except BaseException:
        if station.poll() is None:
            station.kill()
            station.wait()
        with open(log) as f:
            print(f.read(), file=sys.stderr)
        raise
print(f"ok real xng {assignment} shared one input, {samples} IQ pairs per decoder, no received messages")
PY
    if [[ "$assignment" == hfdl@* ]]; then
      grep -Fq 'hfdl output (dumphfdl JSON) to udp://127.0.0.1:5542' "$log"
    fi
  )
done
