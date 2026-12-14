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
