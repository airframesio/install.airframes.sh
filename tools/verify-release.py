#!/usr/bin/env python3
"""Compare the public installer site and release with a checkout. Run at repo root."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from http.client import HTTPException
import json
from pathlib import Path
import re
import sys
import time
from urllib.request import build_opener, HTTPRedirectHandler, Request

REPO = "airframesio/install.airframes.sh"
SHARED = ("installer", "catalog.json", "schema.json")
TARGETS = ("linux-amd64", "linux-arm64", "linux-armv7", "linux-armv6", "macos-arm64", "macos-amd64")
BINARIES = tuple("airframes-installer-tui-" + t for t in TARGETS)


class HTTPSOnly(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith("https://"):
            raise ValueError("refusing insecure redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(url, limit):
    request = Request(url, headers={"User-Agent": "Airframes-Installer-Check/1.0"})
    try:
        with build_opener(HTTPSOnly()).open(request, timeout=30) as response:
            data = response.read(limit + 1)
            if response.status != 200 or not data or len(data) > limit:
                raise ValueError(f"unexpected HTTP {response.status} or size (limit {limit} bytes)")
            return data
    except (OSError, HTTPException, ValueError) as exc:
        raise ValueError(f"{url}: {exc}") from exc


def site_files():
    yield from ("index.html", "site.js", "style.css", "llms.txt", "robots.txt", "sitemap.xml", "og-image.png")
    yield from SHARED
    for pattern in ("media/*.mp4", "media/*.webp", "images/*.svg", "images/*.webp", "fonts/*.woff2"):
        yield from sorted(path.as_posix() for path in Path().glob(pattern))


def check_site(site, pool):
    def compare(name):
        local = Path(name).read_bytes()
        url = site.rstrip("/") + "/" + ("" if name == "index.html" else name)
        if name in ("style.css", "site.js"):
            url += "?v=" + sha256(local).hexdigest()[:12]
        if fetch(url, len(local)) != local:
            raise ValueError(f"{url} differs from {name}")

    names = list(site_files())
    list(pool.map(compare, names))
    print(f"OK {site} matches all {len(names)} site files", flush=True)


def check_release(tag, commit, pool):
    api = f"https://api.github.com/repos/{REPO}"
    info = json.loads(fetch(f"{api}/releases/tags/{tag}", 1_000_000))
    if info["tag_name"] != tag or info["draft"] or info["prerelease"]:
        raise ValueError(f"expected published stable release {tag}")
    if commit:
        ref = json.loads(fetch(f"{api}/git/ref/tags/{tag}", 64_000))["object"]
        if ref["type"] != "commit" or ref["sha"] != commit or info["target_commitish"] != commit:
            raise ValueError(f"{tag} points at {ref['sha']}, release targets {info['target_commitish']}, expected {commit}")
    expected = set(SHARED + BINARIES)
    assets = {a["name"]: a for a in info["assets"]}
    if len(assets) != len(info["assets"]) or set(assets) != expected | {"SHA256SUMS"}:
        raise ValueError(f"{tag} must include six binaries, installer, catalog, schema and SHA256SUMS")

    def download(name):
        data = fetch(f"https://github.com/{REPO}/releases/download/{tag}/{name}", 32 * 1024 * 1024)
        if len(data) != assets[name]["size"] or assets[name]["digest"] != "sha256:" + sha256(data).hexdigest():
            raise ValueError(f"{name} differs from the GitHub release metadata")
        return data

    sums = download("SHA256SUMS")
    checks = {}
    for line in sums.decode("ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([a-zA-Z0-9.-]+)", line)
        if not match or match[2] in checks:
            raise ValueError("invalid or duplicate entry in SHA256SUMS")
        checks[match[2]] = match[1]
    if set(checks) != expected:
        raise ValueError("SHA256SUMS does not cover exactly the nine release files")

    def verify(name):
        data = download(name)
        if sha256(data).hexdigest() != checks[name]:
            raise ValueError(f"SHA256SUMS mismatch for {name}")
        if name in SHARED and data != Path(name).read_bytes():
            raise ValueError(f"{name} in release {tag} differs from the checkout")
        return name, data

    files = dict(pool.map(verify, sorted(expected)))
    print(f"OK {tag} ({info['target_commitish']}), six binaries and three matching files verified")
    return {**files, "SHA256SUMS": sums}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--site", default="https://install.airframes.sh", help="HTTPS site or Pages preview")
    parser.add_argument("--site-only", action="store_true", help="skip GitHub release checks")
    parser.add_argument("--commit", help="require this full SHA as the release workflow's target")
    parser.add_argument("--attempts", type=int, default=1, help="tries 10 seconds apart while publishing")
    parser.add_argument("--output-dir", type=Path, help="new directory for the verified release files")
    args = parser.parse_args()
    if args.attempts < 1 or not args.site.startswith("https://"):
        parser.error("use at least one attempt and an https:// site")
    if args.site_only and (args.commit or args.output_dir):
        parser.error("--site-only cannot verify a commit or save release files")
    if args.commit and not re.fullmatch("[0-9a-f]{40}", args.commit):
        parser.error("--commit requires a full lowercase SHA")
    if args.output_dir and args.output_dir.exists():
        parser.error("output directory already exists")
    version = json.loads(Path("catalog.json").read_bytes())["installer"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        parser.error("invalid installer version")
    if (f'VERSION="{version}"' not in Path("installer").read_text().splitlines()
            or json.loads(Path("schema.json").read_bytes())["installer"] != version):
        parser.error("installer, catalog and schema versions must match")
    with ThreadPoolExecutor(max_workers=4) as pool:
        for attempt in range(1, args.attempts + 1):
            try:
                check_site(args.site, pool)
                if not args.site_only:
                    files = check_release("installer-v" + version, args.commit, pool)
                break
            except (KeyError, TypeError, ValueError) as exc:
                print(f"Attempt {attempt}/{args.attempts} failed: {exc}", file=sys.stderr)
                if attempt == args.attempts:
                    return 1
                time.sleep(10)
    if args.output_dir:
        args.output_dir.mkdir(mode=0o700)
        for name, data in files.items():
            with (args.output_dir / name).open("xb") as output:
                output.write(data)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(str(error))
