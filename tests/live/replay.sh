#!/usr/bin/env bash
# Run on a Linux or macOS Docker host. Fetch the catalog release before
# isolating the runtime so no generated route can send a packet upstream.
set -euo pipefail
cd "$(dirname "$0")/../.."
case "$(uname -m)" in
  arm64|aarch64) arch=aarch64 ;;
  x86_64) arch=x86_64 ;;
  *) echo 'Replay requires an arm64 or x86_64 Docker host.' >&2; exit 2 ;;
esac
version=$(python3 -c 'import json; print(next(c["version"] for c in json.load(open("catalog.json"))["clients"] if c["id"] == "xng"))')
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
asset=xng-v$version-$arch-unknown-linux-gnu
release=https://github.com/airframesio/xng/releases/download/v$version
download() {
  curl --proto '=https' --proto-redir '=https' --retry 3 -fsSL --max-time 180 "$1" -o "$2"
}
download "https://api.github.com/repos/airframesio/xng/releases/tags/v$version" "$scratch/release.json"
download "$release/$asset.tar.gz" "$scratch/$asset.tar.gz"
python3 - "$scratch" "$asset.tar.gz" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
archive = root / sys.argv[2]
release = json.loads((root / "release.json").read_text())
digest = next(a["digest"] for a in release["assets"] if a["name"] == archive.name)
if "sha256:" + hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
    raise SystemExit("xng archive differs from the published release digest")
PY
tar -xzf "$scratch/$asset.tar.gz" -C "$scratch" --strip-components=1 "$asset/xng"
docker build --load -t airframes-installer-check:replay - < tests/live/Dockerfile.routes
docker run --rm --network none --cpus 2 -v "$PWD:/t:ro" -v "$scratch:/release:ro" \
  airframes-installer-check:replay bash /t/tests/live/routes.sh /t/installer /release/xng
