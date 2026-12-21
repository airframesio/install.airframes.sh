"""Offline checks for the HTML and files consumed by search and share bots."""

import hashlib
import json
import re
import struct
import unittest
from html.parser import HTMLParser
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
URL = "https://install.airframes.sh/"


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tags = []
        self.text = []
        self.feed((ROOT / "index.html").read_text())
        self.close()

    def handle_starttag(self, tag, attrs):
        self.tags.append(dict(attrs))

    def handle_data(self, data):
        if self.lasttag == "script" and data.strip().startswith("{"):
            self.graph = json.loads(data)["@graph"]
        else:
            self.text.append(data)

    def meta(self, name):
        tag, = [t for t in self.tags if t.get("property", t.get("name")) == name]
        return tag["content"]


class DiscoveryTest(unittest.TestCase):
    def setUp(self):
        self.page = Page()

    def test_canonical(self):
        canonical, = [t["href"] for t in self.page.tags if t.get("rel") == "canonical"]
        self.assertEqual(canonical, URL)
        self.assertEqual(self.page.meta("og:url"), URL)
        sitemap = ElementTree.parse(ROOT / "sitemap.xml")
        self.assertEqual([e.text for e in sitemap.findall(".//{*}loc")], [URL])
        self.assertIn("Sitemap: " + URL + "sitemap.xml", (ROOT / "robots.txt").read_text())

    def test_page_assets_match_their_cache_keys(self):
        for name, attr in (("style.css", "href"), ("site.js", "src")):
            url, = [t[attr] for t in self.page.tags if t.get(attr, "").split("?")[0] == name]
            digest = hashlib.sha256((ROOT / name).read_bytes()).hexdigest()
            self.assertEqual(url, f"{name}?v={digest[:12]}")

    def test_share_card(self):
        meta = self.page.meta
        self.assertEqual(meta("twitter:card"), "summary_large_image")
        for field in ("title", "description", "image", "image:alt"):
            self.assertEqual(meta("twitter:" + field), meta("og:" + field))
        image = (ROOT / "og-image.png").read_bytes()
        version = hashlib.sha256(image).hexdigest()[:12]
        self.assertEqual(meta("og:image"), URL + "og-image.png?v=" + version)
        self.assertEqual(meta("og:image:secure_url"), meta("og:image"))
        self.assertEqual(meta("og:image:type"), "image/png")
        page = next(node for node in self.page.graph if node["@type"] == "WebPage")
        self.assertEqual(page["primaryImageOfPage"]["url"], meta("og:image"))
        self.assertTrue(image.startswith(b"\x89PNG\r\n\x1a\n"))
        self.assertEqual(struct.unpack(">II", image[16:24]), (1200, 630))
        self.assertEqual((meta("og:image:width"), meta("og:image:height")), ("1200", "630"))

    def test_mode_catalog_matches_installer(self):
        installer = (ROOT / "installer").read_text()
        modes = re.search(r'^XNG_MODES_ALL="([^"]+)"', installer, re.M)[1].split()
        html = (ROOT / "index.html").read_text()
        sections = re.findall(r"<dt>In the installer</dt><dd>(.*?)</dd>", html, re.S)
        listed = re.findall(r"<code>(.*?)</code>", "".join(sections))
        self.assertCountEqual(listed, modes)
        self.assertEqual(len(set(modes)), len(modes))
        self.assertIn(f"{len(modes)} xng modes", self.page.meta("og:description"))
        self.assertIn(f"all {len(modes)} xng", (ROOT / "llms.txt").read_text())

    def test_station_catalog_and_presets(self):
        catalog = json.loads((ROOT / "catalog.json").read_text())
        html = (ROOT / "index.html").read_text()
        presets = re.search(r'<select class="profile">(.*?)</select>', html, re.S)[1]
        modes = set(catalog["modes"]) | {"off"}
        for spec in re.findall(r'<option value="([^"]+)">', presets):
            for part in spec.split(":"):
                self.assertIn(part.split("@")[0], modes)
        self.assertEqual(catalog["schema"], 1)
        self.assertTrue(any(t.get("href") == "catalog.json" for t in self.page.tags))
        self.assertTrue(all(c["methods"] for c in catalog["clients"]))

    def test_recordings_are_local_and_load_on_demand(self):
        tags = self.page.tags
        videos = [t for t in tags if "data-poster" in t]
        self.assertEqual(len(videos), 2)
        downloads = {t["href"] for t in tags if "download" in t and "href" in t}
        for video in videos:
            self.assertNotIn("src", video)
            self.assertNotIn("poster", video)
            self.assertNotIn("autoplay", video)
            self.assertEqual(video["preload"], "none")
            self.assertIn("controls", video)
            poster = Path(video["data-poster"])
            self.assertEqual(poster.parent, Path("media"))
            movie = poster.with_suffix(".mp4")
            self.assertIn(movie.as_posix(), downloads)
            with (ROOT / poster).open("rb") as image:
                self.assertEqual(image.read(12)[8:], b"WEBP")
            with (ROOT / movie).open("rb") as stream:
                self.assertEqual(stream.read(8)[4:], b"ftyp")

    def test_feeds_match_cli(self):
        installer = (ROOT / "installer").read_text()
        block = re.search(r"cmd_feeds\(\) \{(.*?)\nEOF", installer, re.S)[1]
        cli_ids = re.findall(r"^  ([a-z0-9-]+)  +", block, re.M)
        html = (ROOT / "index.html").read_text()
        rows = re.findall(r'data-role="feed">.*?<code>([^<]+)</code>', html, re.S)
        shown = [item.strip() for row in rows for item in row.split(",")]
        self.assertEqual(shown[0], "airframes")
        self.assertCountEqual(shown, [item for item in cli_ids if item != "none"])

    def test_copyable_workflows(self):
        apps = json.loads((ROOT / "tui/src/catalog.json").read_text())
        settings = {app["id"]: app["env"] for app in apps}
        html = (ROOT / "index.html").read_text()
        commands = re.findall(r'<div class="command recipe"><code>(.*?)</code>', html)
        seen = set()
        for command in commands:
            self.assertTrue(command.startswith("curl -fsSL " + URL + "installer | bash -s -- plan "))
            args = command.split(" -- plan ", 1)[1].split()
            for i, arg in enumerate(args):
                if arg == "--set":
                    app, option = args[i + 1].split("=", 1)[0].split(".", 1)
                    self.assertIn(app, args)
                    self.assertIn(option, settings[app])
                elif arg in settings:
                    seen.add(arg)
        self.assertTrue({"acarshub", "acars-router", "acars-bridge", "hfdl-observer"} <= seen)
        schema = json.loads((ROOT / "schema.json").read_text())
        exported = json.loads(re.search(r'<div class="command json"><code>(.*?)</code>', html)[1])
        self.assertIn(exported[0], schema["clients"])
        for arg in exported:
            if arg.startswith("--"):
                self.assertIn(arg, schema["options"])
        for cmd in ("schema", "plan", "detect", "status", "setup"):
            self.assertTrue(schema["commands"][cmd]["json"])

    def test_answers_and_links(self):
        graph = {node["@type"]: node for node in self.page.graph}
        self.assertEqual(graph["SoftwareApplication"]["downloadUrl"], URL + "installer")
        ids = {tag["id"] for tag in self.page.tags if "id" in tag}
        guide = graph["WebPage"]["hasPart"]["@id"]
        self.assertTrue(any(t.get("itemid") == guide for t in self.page.tags))
        questions = [t for t in self.page.tags if t.get("itemprop") == "mainEntity"]
        answers = [t for t in self.page.tags if t.get("itemprop") == "acceptedAnswer"]
        self.assertTrue(questions)
        self.assertEqual(len(questions), len(answers))
        reference = (ROOT / "llms.txt").read_text()
        steps = graph["HowTo"]["step"]
        urls = [step["url"] for step in steps] + re.findall(r"\((https://install\.airframes\.sh/#[^)]+)\)", reference)
        for url in urls:
            self.assertTrue(url.startswith(URL + "#"))
            self.assertIn(url.split("#")[1], ids)
        command = "curl -sSL https://install.airframes.sh/installer | bash"
        self.assertIn(command, "".join(self.page.text))
        self.assertIn(command, reference)
        self.assertTrue(any(command in step["text"] for step in steps))


if __name__ == "__main__":
    unittest.main()
