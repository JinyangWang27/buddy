"""Tests of make.py, with made-up pages. Run: python3 docs/site/test_make.py"""

import tempfile
import unittest
from collections.abc import Iterator
from contextlib import contextmanager, redirect_stdout
from io import StringIO
from pathlib import Path
from unittest import mock

import make

GUIDE = """# Guide

Read [how to start](#start), [the code](src/a.rs) and [`other`](other.md#part).

## Start

1. Run this:

   ```sh
   # [no link](#start)
   buddy watch
   ```
2. Look.

## For contributors

### Inner

Text.
"""
ANLEITUNG = """# 指南

请看[如何开始](#start)、[代码](https://github.com/JinyangWang27/buddy/blob/main/src/a.rs)和 [`other`](other.md)。

## 开始

1. 运行：

   ```sh
   # [no link](#start)
   buddy watch
   ```
2. 看一看。
"""


@contextmanager
def repository(guide: str = GUIDE, chinese: str = ANLEITUNG) -> Iterator[Path]:
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for name, text in {
            "guide.md": guide,
            "other.md": "# Other\n\n## Part\n\nText.\n",
            "src/a.rs": "",
            "zh/guide.md": chinese,
            ".release-please-manifest.json": '{".": "1.2.3"}',
        }.items():
            (root / name).parent.mkdir(exist_ok=True)
            (root / name).write_text(text, encoding="utf-8")
        pages = {"guide": ["guide.md", "-for-contributors"], "other": ["other.md#part"]}
        with mock.patch.multiple(
            make, ROOT=root, CHINESE=root / "zh", RECORD=root / "zh/translated.json", PAGES=pages
        ):
            yield root


class Pages(unittest.TestCase):
    def test_anchors_are_those_of_github(self) -> None:
        self.assertEqual(make.slug("First skill — `test-failures`"), "first-skill--test-failures")
        self.assertEqual(make.slug("With [files.md](x.md), in `buddy open`"), "with-filesmd-in-buddy-open")
        twice = make.split("# A\n## B\n```\n## no heading\n```\n## B\n")
        self.assertEqual([s.anchor for s in twice], ["a", "b", "b-1"])

    def test_links_lead_to_the_page_that_has_the_section_or_to_github(self) -> None:
        with repository():
            text = make.write(make.Site().page("guide"))
        self.assertIn("[how to start](#start)", text)
        self.assertIn(f"[the code]({make.GITHUB}src/a.rs)", text)
        self.assertIn("[`other`](other.md)", text)
        self.assertIn("# [no link](#start)", text)
        self.assertNotIn("Inner", text)

    def test_a_link_to_nothing_is_a_fault(self) -> None:
        for link in ("gone.md", "other.md#gone", "#gone"):
            with self.subTest(link), repository(f"# Guide\n\n[x]({link})\n\n## For contributors\n"):
                with self.assertRaises(make.Fault):
                    make.Site().page("guide")

    def test_what_belongs_to_an_item_is_indented_by_four(self) -> None:
        with repository():
            site = make.Site()
            text = make.render("guide", site.page("guide"), "en", ["guide.md"], "")
        self.assertIn("1. Run this:\n\n    ```sh\n    # [no link](#start)\n    buddy watch\n    ```\n\n2. Look.", text)
        self.assertIn("## Start { #start }", text)


class Translation(unittest.TestCase):
    def test_a_page_that_says_the_same_is_taken(self) -> None:
        with repository():
            site = make.Site()
            make.translated(site, ["guide"])
            sections, behind = make.chinese_page(site, "guide", make.read_record())
        self.assertEqual([s.anchor for s in sections], ["guide", "start"])
        self.assertEqual(behind, make.Behind(changed=[], gone=[]))

    def test_other_code_or_another_link_is_a_fault(self) -> None:
        for before, after in (("buddy watch", "buddy look"), ("other.md", "guide.md"), ("## 开始\n", "")):
            with self.subTest(after), repository(chinese=ANLEITUNG.replace(before, after)):
                with self.assertRaises(make.Fault):
                    make.compare(make.Site(), ["guide"])

    def test_a_change_in_english_is_told_and_stops_nothing(self) -> None:
        with repository() as root:
            make.translated(make.Site(), ["guide"])
            (root / "guide.md").write_text(GUIDE.replace("2. Look.", "2. Look twice.\n\n## New\n\nText."))
            sections, behind = make.chinese_page(make.Site(), "guide", make.read_record())
        self.assertEqual([s.anchor for s in sections], ["guide", "start"])
        self.assertEqual(behind, make.Behind(changed=["start", "new"], gone=[]))

    def test_a_section_that_is_gone_or_renamed_in_english_is_told(self) -> None:
        without = GUIDE.replace("[how to start](#start)", "how to start")
        start = without[without.index("## Start") : without.index("## For")]
        for now, changed in (("", ["guide"]), (start.replace("## Start", "## Begin"), ["guide", "begin"])):
            with self.subTest(changed), repository() as root:
                make.translated(make.Site(), ["guide"])
                (root / "guide.md").write_text(without.replace(start, now))
                site = make.Site()
                sections, behind = make.chinese_page(site, "guide", make.read_record())
                with redirect_stdout(StringIO()) as log:
                    notice = make.behind_notice("guide", site.page("guide"), sections, behind)
            self.assertEqual(behind, make.Behind(changed=changed, gone=["start"]))
            self.assertIn("no longer in English: #start", log.getvalue())
            self.assertIn("[开始](#start)", notice)
            self.assertNotIn("/buddy/guide/#start", notice)

    def test_a_chinese_page_that_the_site_has_no_more_is_a_fault(self) -> None:
        with repository():
            self.assertEqual(make.leftovers({"guide": {}}), [])
            with mock.patch.object(make, "PAGES", {"other": ["other.md#part"]}):
                self.assertEqual(len(make.leftovers({})), 1)
                self.assertEqual(len(make.leftovers({"gone": {}})), 2)

    def test_the_version_of_a_release_is_no_change(self) -> None:
        old, new = (make.Section(2, "Install", "install", ["```sh", f"version={v}", "```"]) for v in ("0.6.0", "0.7.0"))
        self.assertEqual(make.print_of(old), make.print_of(new))
        self.assertEqual(make.differences(old, new), [])


if __name__ == "__main__":
    unittest.main()
