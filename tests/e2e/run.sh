#!/bin/bash
# End-to-end installer tests: each scenario runs the installer, piped like the
# one-liner, in a fresh container with a stubbed Airframes API and stubbed
# system tools (nothing reaches the network or real hardware).
# Usage: tests/e2e/run.sh [scenario ...]
set -u
cd "$(dirname "$0")/../.."
IMAGE="${E2E_IMAGE:-python:3.11-slim-bookworm}"
ALL="unattended signin qr sign-in-later port-taken failed status update reconfigure update-fails auto-update uninstall checksum checksum-bad feed-check preflight fix-healthy fix-service fix-ask fix-drivers fix-serial fix-clock fix-auto-update fix-none migration-failure migrate-systemd migrate-docker migrate-compose keep-old report report-off report-failed report-not-running report-ask apps app-upgrade classic-upgrade legacy-profile policy-preview binary-cli automation web-export apps-sdr apps-xng apps-errors apps-clash apps-sonde apps-airplanes apps-native apps-satellite apps-ask modes plain tui-fallback tui-export tui-walkthrough tui"
# On ARM hosts, supply a matching Linux build outside the default CI path.
mount=()
if [ -n "${E2E_TUI_BIN:-}" ]; then
  [ -x "$E2E_TUI_BIN" ] || { echo "E2E_TUI_BIN must be executable" >&2; exit 1; }
  mount=(-v "$E2E_TUI_BIN:/test-ui:ro" -e TUI_TEST_BIN=/test-ui)
fi
fail=0
for s in ${*:-$ALL}; do
  out=$(timeout 300 docker run --rm --network none -v "$PWD:/t:ro" ${mount[@]+"${mount[@]}"} "$IMAGE" bash /t/tests/e2e/scenario.sh "$s" 2>&1)
  rc=$?
  if [ "$rc" -ne 0 ] || echo "$out" | grep -q '^ASSERT FAIL' || ! echo "$out" | grep -q '^ASSERT ok'; then
    echo "FAIL $s (exit $rc)"; echo "$out" | sed 's/^/    /'; fail=1
  else
    echo "ok   $s ($(echo "$out" | grep -c '^ASSERT ok') checks)"
  fi
done
exit $fail
