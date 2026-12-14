#!/usr/bin/env bash
# Disposable Linux runner only. No image push, SDR access or Airframes feed.
set -euo pipefail
cd "$(dirname "$0")/../.."
app="${1:?Specify a satellite app ID}"
image=$(jq -er --arg id "$app" '.[] | select(.id == $id and (.image | startswith("airframes-local/"))) | .image' tui/src/catalog.json)
if [[ -e "/opt/airframes/config/apps/$app" ]] || docker image inspect "$image" >/dev/null 2>&1; then
  echo "Use a fresh runner without a pre-existing $app installation." >&2
  exit 1
fi
export AIRFRAMES_NO_TTY=1
bash installer -y --no-report --app-method docker "$app"
test "$(cat "/opt/airframes/config/apps/$app/image")" = "$image"
test "$(docker image inspect -f '{{index .Config.Labels "airframes-app-id"}}' "$image")" = "$app"
run() {
  timeout 60 docker run --network none --rm -e QT_QPA_PLATFORM=offscreen "$image" "$@"
}
case "$app" in
  sdrreceiver) run sdrreceiver --version ;;
  aero-cli) run aero-publish --help; run aero-decode --help ;;
  iridium-toolkit) run iridium-parser --help; run iridium-toolkit -m acars; run iridium-acars-to-airframes --help ;;
  inmarsat-sniffer) run inmarsat-sniffer --list-satellites ;;
  *) run "$app" --help ;;
esac
bash installer -y --no-report uninstall "$app"
test ! -e "/opt/airframes/config/apps/$app"
if docker image inspect "$image" >/dev/null 2>&1; then
  echo "Installer left $image behind" >&2
  exit 1
fi
