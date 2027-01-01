# 040 — A site of the docs, in English and Chinese

**Status** Accepted, and built as decided here.

The docs are Markdown files that are read on GitHub. They are long, hold text for users beside text for contributors, and have no search of their own. Many users of the agents that Buddy knows read Chinese.

## Who decided

**The owner, on 2027-01-01:** a site made with [Zensical](https://zensical.org), in English by default and translated into Chinese.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

1. **The English pages are made from the files that are there,** and none is written twice. `PAGES` in [`docs/site/make.py`](../site/make.py) says which sections of which files make a page. Links between the files become links between the pages, and what is on no page is linked on GitHub. So the files stay where GitHub, the code and the tests look for them, and a change to one changes the site.
2. **The site is for users.** It holds the README, in four pages, and what a user needs of the guides. Contributors read on GitHub, where the code is. So these are left out: the architecture, the domain model, the integration reference, the roadmap, the decisions, what was tried live, and the parts of the other pages about the code, measurements and plans.
3. **A Chinese page is a file of its own,** `docs/zh/PAGE.md`. All pages of the site are translated, and nothing else is. [A glossary](../site/glossary.md) holds the rules and the words.
4. **A translation that has fallen behind says so, and stops nobody.** `docs/zh/translated.json` holds a hash of each English section as it was when it was translated. If one differs, the Chinese page names these sections at its top with links to the English ones, and CI warns. So it does if a section is new in English, or no longer there. The pull request does not fail, because whoever changes the English text may not know Chinese.
5. **What can be compared is compared.** Headings, blocks of code, code in the text, targets of links and the rows of tables of a Chinese section have to be those of the English one. If they are not, CI fails, unless the section is marked as behind. The anchors of a Chinese page are the English ones, so a link works in both languages.
6. **It is published from `main`,** by [a workflow of its own](../../.github/workflows/docs.yml) with GitHub's action for Pages. So the site says what the README on GitHub says, also about what is in no release yet. The job that publishes may write to Pages and to nothing else. A pull request only builds.
7. **A release needs nothing for it.** The version in the commands for an install by hand comes from `.release-please-manifest.json` in both languages, and is no change that a translation has to follow.

## What was not chosen

- **A folder of pages for the site,** as most sites have. It would be a second copy of the README and the guides.
- **A branch `gh-pages`.** The workflow would need the right to write to the repository, and each build would stay in its history.
- **Publishing with a release.** The site would then only tell of what everybody can install. But a mistake in a page would stay until the next release, and the workflow of the releases would have one more part that can fail.
- **Failing when a translation is behind.** See 4.

## What this leaves open

- The theme asks GitHub for the version, the stars and the forks that it shows at the top. That is the only request of a visit to another server.
- `docs/site/` turns the Markdown of GitHub into that of Zensical for what the pages use now. A list inside a list is not known to it, and it says so.
