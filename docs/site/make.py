# /// script
# requires-python = ">=3.11"
# dependencies = ["zensical==0.1.8"]
# ///
"""Builds the documentation site, in English and Chinese, from the Markdown files of this repository.

    uv run docs/site/make.py build              # into target/site/html/
    uv run docs/site/make.py pages              # only the English pages, as they are to be translated
    uv run docs/site/make.py compare sync       # the code, links and tables of docs/zh/sync.md with the English ones
    uv run docs/site/make.py translated sync    # the same, and notes that docs/zh/sync.md is up to date

An English page has no file of its own: PAGES says which sections of which files it is made of. A Chinese page is
docs/zh/PAGE.md. translated.json holds what each of its sections was translated from, so the site can say what has
changed in English since. docs/decisions/040-a-site-of-the-docs.md gives the reasons.
"""

import argparse
import hashlib
import html.parser
import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path
from posixpath import dirname, join, normpath
from urllib.parse import unquote, urldefrag, urljoin

ROOT = Path(__file__).resolve().parents[2]
SITE = ROOT / "docs/site"
CHINESE = ROOT / "docs/zh"
RECORD = CHINESE / "translated.json"
OUT = ROOT / "target/site"
GITHUB = "https://github.com/JinyangWang27/buddy/blob/main/"
RAW = "https://raw.githubusercontent.com/JinyangWang27/buddy/main/"
BASE = "/buddy/"

# `FILE` is the whole file, and `FILE#SECTION` one section with all below it. For the title of a file, that is only
# the text up to the next heading. `-SECTION` leaves one out again. What is on no page is linked on GitHub.
PAGES: dict[str, list[str]] = {
    "index": ["README.md#buddy"],
    "install": ["README.md#install"],
    "where-it-works": ["README.md#where-it-works"],
    "features": ["README.md#what-else-it-does"],
    "desktop": [
        "desktop/README.md",
        "-build-and-run",
        "-build-it-or-try-the-build-of-the-workflow",
        "-to-try-on-windows",
        "-to-try-on-a-mac",
        "-to-try-on-linux",
        "-checks",
    ],
    # By what it leaves out, so that the section of a new agent comes onto it by itself.
    "agents": [
        "docs/agent-integration.md",
        "-jump-to-the-pane",
        "-the-strip",
        "-one-line-for-a-status-line",
        "-only-the-tests-that-failed",
        "-a-command-for-your-agent",
        "-inside-claude-code",
    ],
    "claude-code": ["docs/agent-integration.md#inside-claude-code"],
    "jump": ["docs/agent-integration.md#jump-to-the-pane"],
    "status-line": ["docs/agent-integration.md#one-line-for-a-status-line"],
    "make-a-pet": ["docs/make-a-pet.md"],
    "evolution": [
        "docs/evolution.md",
        "-once-for-each-buddy",
        "-how-a-user-learns-of-it",
        "-on-the-desktop",
        "-the-size-of-the-pictures",
        "-how-they-are-checked",
        "-sheets-of-higher-resolution",
        "-in-each-view",
        "-in-the-stream",
        "-what-they-cost",
        "-the-breakthrough",
        "-where-forms-show-in-commands",
        "-to-be-tried",
    ],
    "progression": [
        "docs/progression.md",
        "-the-earlier-rule-set",
        "-examples-for-tests",
        "-what-follows-from-this",
        "-honest-xp",
        "-planned--mastery",
    ],
    "notes": [
        "docs/notes.md",
        "-cases",
        "-in-the-stream",
        "-in-the-mod",
        "-files",
        "-where-the-code-goes",
        "-slices",
        "-not-in-scope",
        "-to-be-tried",
    ],
    "tokens": ["docs/tokens.md", "-how-ccusage-is-found-and-run"],
    "sync": [
        "docs/sync.md",
        "-the-contract-of-a-transport",
        "-the-git-transport",
        "-planned-transports",
        "-open-questions",
    ],
    "test-results": [
        "docs/agent-integration.md#only-the-tests-that-failed",
        "docs/agent-integration.md#a-command-for-your-agent",
        "docs/skills.md#recipes-in-the-terminal",
    ],
    "npm": ["npm/README.md", "-for-contributors"],
    "recovery": ["docs/recovery.md"],
}

# Only for a page of several sections that does not begin with the title of a file.
TITLES = {"test-results": "Short test results for your agent"}

LINK = re.compile(r"(?<!\\)(!?)\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\(([^()\s]+)\)")
CODE = re.compile(r"(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)")
HEADING = re.compile(r"(#{1,6}) +(.+?)\s*$")
FENCE = re.compile(r"( *)(```+)(.*)$")
VERSION = re.compile(r"(version ?= ?'?)\d+\.\d+\.\d+")


class Fault(Exception):
    """What the person who runs this has to mend."""


@dataclass
class Section:
    level: int
    title: str
    anchor: str
    lines: list[str]  # Without the heading.
    source: str = ""


def split(text: str, source: str = "") -> list[Section]:
    """The sections of a file, each up to the next heading of any level."""
    sections: list[Section] = []
    seen: Counter[str] = Counter()
    fence = ""
    for line in text.splitlines():
        if mark := FENCE.match(line):
            if not fence:
                fence = mark[2]
            elif mark[2].startswith(fence) and not mark[3].strip():
                fence = ""
        elif not fence and (heading := HEADING.match(line)):
            anchor = slug(heading[2])
            count = seen[anchor]
            seen[anchor] += 1
            sections.append(
                Section(len(heading[1]), heading[2], f"{anchor}-{count}" if count else anchor, [], source)
            )
            continue
        if sections:
            sections[-1].lines.append(line)
        elif line.strip():
            raise Fault(f"{source}: there is text before the first heading")
    return sections


def slug(title: str) -> str:
    """The anchor that GitHub gives a heading, which the links in the files use."""
    plain = LINK.sub(r"\2", title).lower()
    return re.sub(r"[^\w\- ]", "", plain).replace(" ", "-")


def pick(sections: list[Section], parts: list[str], source: str) -> list[Section]:
    """The sections of one file that `parts` name, without those that it leaves out."""

    def below(anchor: str) -> range:
        start = next((i for i, s in enumerate(sections) if s.anchor == anchor), None)
        if start is None:
            raise Fault(f"{source} has no section #{anchor}, which PAGES in docs/site/make.py names")
        end = start + 1
        while end < len(sections) and sections[end].level > sections[start].level:
            end += 1
        return range(start, end)

    chosen: set[int] = set()
    for part in parts:
        if part == "":
            chosen.update(range(len(sections)))
        elif part.startswith("-"):
            chosen.difference_update(below(part[1:]))
        else:
            found = below(part)
            chosen.update(found[:1] if sections[found[0]].level == 1 else found)
    return [section for i, section in enumerate(sections) if i in chosen]


class Site:
    """The English pages, made from the files."""

    def __init__(self) -> None:
        self.files: dict[str, list[Section]] = {}
        self.pages: dict[str, list[Section]] = {}
        self.images: set[str] = set()
        for page, parts in PAGES.items():
            wanted: dict[str, list[str]] = {}
            for part in parts:
                if part.startswith("-"):
                    wanted[next(reversed(wanted))].append(part)
                else:
                    source, _, anchor = part.partition("#")
                    wanted.setdefault(source, []).append(anchor)
            self.pages[page] = [
                section for source, names in wanted.items() for section in pick(self.file(source), names, source)
            ]
        # Where a link to a section of a file leads.
        self.places: dict[tuple[str, str], str] = {}
        for page, sections in self.pages.items():
            anchors = Counter(section.anchor for section in sections)
            if twice := [anchor for anchor, count in anchors.items() if count > 1]:
                raise Fault(f"the page {page} has two sections #{twice[0]}")
            for section in sections:
                if (section.source, section.anchor) in self.places:
                    raise Fault(f"{section.source}#{section.anchor} is on two pages")
                self.places[section.source, section.anchor] = page
                self.places.setdefault((section.source, ""), page)

    def file(self, source: str) -> list[Section]:
        if source not in self.files:
            self.files[source] = split((ROOT / source).read_text(encoding="utf-8"), source)
        return self.files[source]

    def page(self, page: str) -> list[Section]:
        """The page as it is to be translated: with links to other pages, or to GitHub."""
        sections = self.pages[page]
        top = min(section.level for section in sections)
        alone = sum(section.level == top for section in sections) == 1
        shift = top - 1 if alone else top - 2
        made = [
            Section(
                section.level - shift,
                self.links(section.title, section, page),
                section.anchor,
                tidy([self.links(line, section, page) for line in outside(section.lines)]),
                section.source,
            )
            for section in sections
        ]
        if not alone:
            made.insert(0, Section(1, TITLES[page], slug(TITLES[page]), [""]))
        return made

    def links(self, line: str, section: Section, page: str) -> str:
        if line.startswith("\0"):  # Inside a block of code, see `outside`.
            return line[1:]

        def change(link: re.Match[str]) -> str:
            return f"{link[1]}[{link[2]}]({self.target(link[3], section.source, page, bool(link[1]))})"

        return keeping_code(line, lambda text: LINK.sub(change, text))

    def target(self, address: str, source: str, page: str, is_image: bool) -> str:
        for own in (GITHUB, RAW):
            if address.startswith(own):
                address = os.path.relpath(address.removeprefix(own), dirname(source) or ".")
        if re.match(r"[a-z]+:", address):
            return address
        path, _, anchor = address.partition("#")
        file = normpath(join(dirname(source), path)) if path else source
        if not (ROOT / file).exists():
            raise Fault(f"{source} links to {address}, which does not exist")
        if is_image:
            self.images.add(file)
            return "../images/" + file.removeprefix("docs/images/")
        if file.endswith(".md") and anchor and anchor not in {s.anchor for s in self.file(file)}:
            raise Fault(f"{source} links to {address}, and {file} has no such section")
        found = self.places.get((file, anchor))
        if not found:
            return GITHUB + file + (f"#{anchor}" if anchor else "")
        title = self.pages[found][0]
        if (title.source, title.anchor) == (file, anchor):
            anchor = ""  # The top of the page.
        if found == page:
            return f"#{anchor or title.anchor}"
        return f"{found}.md" + (f"#{anchor}" if anchor else "")


def outside(lines: list[str]) -> list[str]:
    """Marks the lines of blocks of code with a NUL, so that nothing in them is taken for Markdown."""
    marked = []
    fence = ""
    for line in lines:
        mark = FENCE.match(line)
        inside = bool(fence) or bool(mark)
        if mark and not fence:
            fence = mark[2]
        elif mark and mark[2].startswith(fence) and not mark[3].strip():
            fence = ""
        marked.append("\0" + line if inside else line)
    return marked


def keeping_code(line: str, change) -> str:
    """Changes a line, but not the code in it. A link may have code in its text."""
    kept: list[str] = []

    def put(code: re.Match[str]) -> str:
        kept.append(code[0])
        return f"\1{len(kept) - 1}\1"

    return re.sub("\1(\\d+)\1", lambda m: kept[int(m[1])], change(CODE.sub(put, line)))


def tidy(lines: list[str]) -> list[str]:
    """Without what only GitHub, crates.io or release-please needs."""
    lines = [line for line in lines if not line.startswith(("<!-- x-release-please", "[!["))]
    text = re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n")
    return ["", *text.split("\n"), ""] if text else [""]


def write(sections: list[Section]) -> str:
    return "\n".join(f"{'#' * s.level} {s.title}\n" + "\n".join(s.lines) for s in sections)


# What a translation keeps


def print_of(section: Section) -> str:
    """Changes when the English text does, but not with the version of a release."""
    text = f"{section.level} {section.title}\n" + "\n".join(section.lines).strip()
    return hashlib.sha256(VERSION.sub(r"\1", text).encode()).hexdigest()[:12]


def parts_of(section: Section) -> dict[str, Counter[str]]:
    """What is the same in every language: blocks of code, code in the text, the targets of links and the tables."""
    lines = outside([section.title, *section.lines])
    text = "\n".join(line for line in lines if not line.startswith("\0"))
    blocks = "\n".join(line[1:] if line.startswith("\0") else "\0" for line in lines)
    prose = CODE.sub("code", text)
    return {
        "block of code": Counter(b.strip("\n") for b in VERSION.sub(r"\1", blocks).split("\0") if b.strip("\n")),
        "code": Counter(dict.fromkeys((code[2].strip() for code in CODE.finditer(text)), 1)),
        "link": Counter(link[3] for link in LINK.finditer(prose)),
        "row of a table": Counter({"rows": sum(line.lstrip().startswith("|") for line in text.splitlines())}),
        "tag": Counter(re.findall(r"</?[a-z]+>", prose)),
    }


def differences(english: Section, chinese: Section) -> list[str]:
    found = []
    if english.level != chinese.level:
        found.append(f"the heading has level {chinese.level} in place of {english.level}")
    theirs = parts_of(chinese)
    for kind, ours in parts_of(english).items():
        found += [f"{kind} missing: {part}" for part in (ours - theirs[kind])]
        found += [f"{kind} not in English: {part}" for part in (theirs[kind] - ours)]
    return found


def read_chinese(page: str) -> list[Section]:
    file = CHINESE / f"{page}.md"
    if not file.exists():
        raise Fault(f"docs/zh/{page}.md is missing. Translate target/site/pages/en/{page}.md into it.")
    return split(file.read_text(encoding="utf-8"), f"docs/zh/{page}.md")


def read_record() -> dict[str, dict[str, str]]:
    return json.loads(RECORD.read_text(encoding="utf-8")) if RECORD.exists() else {}


def compare(site: Site, pages: list[str]) -> None:
    """Looks at all of a translation that can be compared: headings, code, links and tables."""
    faults = []
    for page in pages:
        english, chinese = site.page(page), read_chinese(page)
        if len(english) != len(chinese):
            faults.append(f"docs/zh/{page}.md has {len(chinese)} headings in place of {len(english)}")
            continue
        for ours, theirs in zip(english, chinese):
            faults += [f"docs/zh/{page}.md, {theirs.title}: {what}" for what in differences(ours, theirs)]
    if faults:
        raise Fault("\n".join(faults))


def translated(site: Site, pages: list[str]) -> None:
    """Notes that these Chinese pages say what the English ones say now."""
    compare(site, pages)
    record = read_record()
    for page in pages:
        record[page] = {section.anchor: print_of(section) for section in site.page(page)}
    ordered = {page: record[page] for page in PAGES if page in record}
    RECORD.write_text(json.dumps(ordered, indent=2) + "\n", encoding="utf-8")


@dataclass
class Behind:
    """In what a Chinese page is older than the English one, by anchors."""

    changed: list[str]  # English sections that are new or say something else.
    gone: list[str]  # Chinese sections that English has no more. A heading with another text is one of each.


def chinese_page(site: Site, page: str, record: dict[str, dict[str, str]]) -> tuple[list[Section], Behind]:
    """The Chinese page with the anchors of the English one, and in what it is older."""
    chinese = read_chinese(page)
    known = record.get(page, {})
    if len(known) != len(chinese):
        raise Fault(f"run `uv run docs/site/make.py translated {page}`, because docs/zh/{page}.md has other headings")
    english = {section.anchor: section for section in site.page(page)}
    faults = []
    for anchor, section in zip(known, chinese):
        section.anchor = anchor
        if anchor in english and print_of(english[anchor]) == known[anchor]:
            faults += [f"docs/zh/{page}.md, {section.title}: {w}" for w in differences(english[anchor], section)]
    if faults:
        raise Fault("\n".join(faults))
    return chinese, Behind(
        changed=[anchor for anchor, section in english.items() if known.get(anchor) != print_of(section)],
        gone=[anchor for anchor in known if anchor not in english],
    )


# The site

TEXT = {
    "en": {
        "start": "[Install Buddy](install.md){ .md-button .md-button--primary } "
        "[Have an agent draw your pet](make-a-pet.md){ .md-button }",
        "source": "From {} on GitHub.",
        "and": " and ",
    },
    "zh": {
        "start": "[安装 Buddy](install.md){ .md-button .md-button--primary } "
        "[让智能体画一只宠物](make-a-pet.md){ .md-button }",
        "source": "英文原文来自 GitHub 上的 {}，译文在 {}。",
        "and": "、",
    },
}


def render(page: str, sections: list[Section], language: str, sources: list[str], notice: str) -> str:
    """Markdown for Zensical, which reads it a little differently from GitHub."""
    version = json.loads((ROOT / ".release-please-manifest.json").read_text())["."]
    out = []
    for number, section in enumerate(sections):
        lines = deepen(outside(section.lines))
        text = "\n".join(line.replace("\0", "", 1) for line in lines)
        text = VERSION.sub(rf"\g<1>{version}", text).replace("<details>", '<details markdown="1">')
        text = text.replace("](../images/", "](images/")
        if number == 0:
            text = f"\n{notice}{text}"
            if page == "index":
                first, _, rest = text.strip().partition("\n\n")
                text = f"\n{first}\n\n{TEXT[language]['start']}\n\n{rest}\n"
        out.append(f"{'#' * section.level} {section.title} {{ #{section.anchor} }}\n{text}")
    named = TEXT[language]["and"].join(f"[{source}]({GITHUB}{source})" for source in sources)
    own = f"[docs/zh/{page}.md]({GITHUB}docs/zh/{page}.md)"
    out.append(f"\n{TEXT[language]['source'].format(named, own)}\n{{ .source }}\n")
    return "\n".join(out)


def deepen(lines: list[str]) -> list[str]:
    """Indents what belongs to an item of a list by four, as Python-Markdown wants it, in place of two or three."""
    out = []
    more = 0
    for line in lines:
        mark, text = ("\0", line[1:]) if line.startswith("\0") else ("", line)
        if text.startswith("|"):
            # Here, a pipe in code does not end the cell.
            text = CODE.sub(lambda code: code[0].replace("\\|", "|"), text)
        if text[:1] not in ("", " ") and not mark:
            item = re.match(r"(-|\d+\.) +", text)
            if item and out and out[-1].removeprefix("\0").startswith(" "):
                out.append("")
            more = 4 - len(item[0]) if item else 0
        elif text.startswith(" ") and not mark and re.match(r" +(-|\d+\.) ", text):
            raise Fault(f"a list inside a list, which docs/site/make.py does not know yet: {text.strip()}")
        elif text[:1] not in ("", " ") and mark:
            more = 0
        out.append(mark + (" " * more + text if text.startswith(" ") else text))
    return out


def leftovers(record: dict[str, dict[str, str]]) -> list[str]:
    """Chinese pages that the site has no more, which nothing else would notice."""
    there = {*record, *(file.stem for file in CHINESE.glob("*.md"))}
    return [
        f"{page} is no page of the site. Take out docs/zh/{page}.md, and {page} in docs/zh/translated.json."
        for page in sorted(there - set(PAGES))
    ]


def stage(site: Site) -> None:
    """Writes the pages of both languages for Zensical."""
    for made in ("en", "zh", "html"):
        shutil.rmtree(OUT / made, ignore_errors=True)
    record = read_record()
    faults = leftovers(record)
    for language in ("en", "zh"):
        pages = OUT / language
        pages.mkdir(parents=True)
        for page in PAGES:
            english = site.page(page)
            sources = list(dict.fromkeys(section.source for section in english if section.source))
            sections, notice = english, ""
            if language == "zh":
                try:
                    sections, behind = chinese_page(site, page, record)
                except Fault as fault:
                    faults.append(str(fault))
                    continue
                if behind.changed or behind.gone:
                    notice = behind_notice(page, english, sections, behind)
            (pages / f"{page}.md").write_text(render(page, sections, language, sources, notice), encoding="utf-8")
        (pages / "images").mkdir()
        for image in site.images:
            shutil.copy(ROOT / image, pages / "images")
        shutil.copy(ROOT / "desktop/src-tauri/icons/128x128.png", pages / "images/logo.png")
        shutil.copy(SITE / "buddy.css", pages)
        shutil.copy(SITE / f"{language}.toml", OUT)
    if faults:
        raise Fault("\n".join(faults))


def behind_notice(page: str, english: list[Section], chinese: list[Section], behind: Behind) -> str:
    """Says on the page, and in the log of CI, which sections are older than the English ones."""
    address = BASE if page == "index" else f"{BASE}{page}/"
    told, lines = [], []
    for anchors, sections, place, in_ci, on_page in (
        (behind.changed, english, address, "changed or new", "以下部分的英文版有改动或新增，请以英文版为准"),
        (behind.gone, chinese, "", "no longer in English", "以下部分在英文版里已经删除或改名，可能不再适用"),
    ):
        if anchors:
            titles = {section.anchor: LINK.sub(r"\2", section.title) for section in sections}
            links = "、".join(f"[{titles[anchor]}]({place}#{anchor})" for anchor in anchors)
            told.append(f"{in_ci}: {', '.join('#' + anchor for anchor in anchors)}")
            lines.append(f"    {on_page}：{links}。\n\n")
    print(f"::warning file=docs/zh/{page}.md::older than the English page, {'; '.join(told)}")
    return '!!! warning "本页有译文尚未更新"\n\n' + "".join(lines)


def build(site: Site) -> None:
    stage(site)
    # Chinese comes second, because each build replaces its folder, and its own is inside the English one.
    for language in ("en", "zh"):
        subprocess.run(
            [sys.executable, "-m", "zensical", "build", "--strict", "-f", f"{language}.toml"], cwd=OUT, check=True
        )
    for file in (OUT / "html").rglob("*/index.html"):
        link_languages(file)
    check_links(OUT / "html")
    print("The site is in target/site/html/. `python3 -m http.server -d target/site/html` shows it at "
          f"http://localhost:8000{BASE}")


def link_languages(file: Path) -> None:
    """Lets the choice of the language lead to the same page, and not to the front page.

    The links in the head stay: the script of the theme takes them for the front pages.
    """
    page = file.parent.relative_to(OUT / "html" / BASE.strip("/")).as_posix().removeprefix("zh")
    page = page.strip("./") and page.strip("./") + "/"
    text, count = re.subn(
        rf'(<a href="{BASE}(?:zh/)?)(" hreflang=)', rf"\g<1>{page}\2", file.read_text(encoding="utf-8")
    )
    if count != 2:
        raise Fault(f"{file} has {count} links to the languages in place of 2, so Zensical writes them differently")
    file.write_text(text, encoding="utf-8")


class Page(html.parser.HTMLParser):
    def __init__(self, text: str) -> None:
        super().__init__()
        self.ids: set[str] = set()
        self.links: set[str] = set()
        self.feed(text)

    def handle_starttag(self, tag: str, attributes: list[tuple[str, str | None]]) -> None:
        for name, value in attributes:
            if name == "id" and value:
                self.ids.add(value)
            elif name in ("href", "src") and value and tag != "link":
                self.links.add(value)


def check_links(root: Path) -> None:
    """Every link from one page of the site to another has to arrive, also at its section."""
    pages = {
        "/" + file.relative_to(root).as_posix().removesuffix("index.html"): Page(file.read_text(encoding="utf-8"))
        for file in root.rglob("*.html")
    }
    faults = []
    for address, page in pages.items():
        if address.endswith("404.html"):
            continue
        for link in sorted(page.links):
            if re.match(r"[a-z]+:", link):
                continue
            target, anchor = urldefrag(urljoin(address, link))
            found = pages.get(target)
            if found is None and not (root / unquote(target).lstrip("/")).is_file():
                faults.append(f"{address} links to {link}, which is not there")
            elif found and anchor and unquote(anchor) not in found.ids:
                faults.append(f"{address} links to {link}, and there is no such section")
    if faults:
        raise Fault("\n".join(faults))
    print(f"{len(pages)} pages, and every link between them arrives")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["build", "pages", "compare", "translated"])
    parser.add_argument("page", nargs="*", help="for the last two: which pages, such as sync, else all")
    given = parser.parse_args()
    if unknown := set(given.page) - set(PAGES):
        parser.error(f"there is no page {', '.join(sorted(unknown))}")
    try:
        site = Site()
        if given.command == "build":
            build(site)
        elif given.command == "compare":
            compare(site, given.page or list(PAGES))
        elif given.command == "translated":
            translated(site, given.page or list(PAGES))
        else:
            folder = OUT / "pages/en"
            folder.mkdir(parents=True, exist_ok=True)
            for page in PAGES:
                (folder / f"{page}.md").write_text(write(site.page(page)), encoding="utf-8")
            print("The English pages are in target/site/pages/en/")
    except Fault as fault:
        sys.exit(str(fault))


if __name__ == "__main__":
    main()
