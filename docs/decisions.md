# Decisions

Why the main choices were made. Each one is short on purpose. The rest of the design follows from them.

## The files are never changed

The files are the truth. The index only reads them, so there is nothing to repair or back up, and a bug cannot damage a library.

## The index is a cache

`nook.sqlite` can be deleted at any time. That removes a whole class of work: no migrations, no repair, no backup. The cost is that `reset` renumbers works and starts "added" order again. Nothing the user chose is stored there.

## Chapters are stored in the database

The reader used to open the original file on each request and parse all of it. Now `index` cuts each work into chapters and stores their HTML.

- **Why.** One chapter per page needs the chapters apart. EPUB needs the same, and HTML and EPUB reach the reader in one shape. A work whose file is gone stays readable until the next `index`.
- **Not a file cache.** A second place to clean up, file names to make safe on Windows, and a way to drift from the database. A table is written in the same transaction as the work and deleted with it.
- **HTML, not a parsed tree.** A tree for formats we may never export is a guess. The HTML is what the page shows.
- **The cost.** The database grows to about the text of the library. It is a cache, so deleting it is still safe.

Reading speed was not the reason. Parsing one file per request is probably fast enough for one person. Measure before claiming it is.

## Changed files are found by time and size

`index` compares a file's modification time and size, and the parser version, with what is stored. Unchanged files are not read, so a run over a large library is quick. A hash would need every file read on every run.

The cost is a file replaced by another with the same time and size. That is rare, and `reset` then `index` fixes it. The parser version lets a change to the parser re-read old works without a `reset`.

## One chapter per page

AO3 does this by default, and a long work in one page is slow to open and hard to move around in. An "Entire work" option can come later without changing what is stored.

## AO3's kinds stay apart

Fandom, relationship, character, additional tag, warning, and category are separate tag types. The rating is its own column. That lets you browse by one kind without the others, such as a relationship page that is not mixed with a character's. Authors are tags of type `author`, so they can be browsed like the rest.

## Ids are ours, and never reused

`works.id` is an `AUTOINCREMENT` number for URLs. An old bookmark gets a 404, never another work. It starts again after `reset`.

## A work is recognized by its AO3 id

The file name and the folder change. The id in the work's link does not. When two files hold the same work, HTML wins over EPUB, then the earlier path, so a run gives the same result every time.

## This computer only

The server is for one person and listens on `127.0.0.1`, with no option for more. A login would bring sessions, passwords, and a way to be wrong. To read from another computer, forward the port with SSH.

Manage, which changes the folder list, is also limited to this computer, to the same origin, and to a name for this computer. See [web.md](web.md#safety).

## No server protocols

OPDS and other catalog protocols are left out. They are for apps that fetch files, and this is a place to read. It fits "not a media server".

## EPUB is put back into the download's shape

An AO3 EPUB is Calibre's cut of the same HTML. Its preface has typed tags, the same as the HTML, and its OPF a flat untyped list. So the spine's files are joined back into one document shaped like the download, and the one parser reads both. A second parser for EPUB would repeat every rule and drift. See [files.md](files.md#epub).

The cost is that it rests on Calibre keeping AO3's ids and a few classes. It was built on a single EPUB from AO3.

## Three systems, by `directories`

Folders come from `directories`, so Linux, Windows, and macOS each use their own. Code that touches paths stays free of Linux assumptions. CI runs on Linux. A release tag builds binaries for Linux, Windows, and macOS (Apple Silicon). Running the tests on Windows and macOS is still later.

## No migrations

A wrong index version means `reset` and `index`, which takes a minute. A migration would need a test for every old shape. If something that cannot be rebuilt is ever stored (personal tags, notes), it gets its own file and its own rules, as gallery-nook does.

## Server-rendered pages, one small script

The pages are HTML and CSS from `maud`. The script only adds comfort: switching themes in place, the theme editor's preview, and a few keys. Everything important works without it. It is plain JavaScript in one file, so there is no build step. The strict Content-Security-Policy follows from that: no inline script is ever needed.

## Themes are named values, kept in the config

A theme is a fixed set of named colors and sizes, not CSS, as in terminal emulators and e-book readers. The theme in use is in `config.toml`, not in the browser: a browser keeps saved settings per address, port included, so a change of port lost them, and each browser had its own. The server serves the theme as `/theme.css`, so it shows before the page is drawn, with no script. Being on this computer, as for Manage, is what lets a page change it.

The built-in themes cannot be changed, only duplicated, so an update can fix them without touching yours, and there is no "reset". A theme has no parent: a copy has every value, so it never changes under you. The reading values apply to the text of a work only, so the rest of the app keeps a size and font that fit its layout.

## One search box in the library

`/?q=…` is the same page as the library, with the same filters. A separate search page would repeat the list, the filters, and the pager.

The box takes terms inspired by AO3's search tips, such as `fandom:` and `words:>1000`, rather than a form with a field for each, so the page stays one row of controls and the terms are already familiar from AO3. They are not identical to AO3: there is no `OR`, and text matches are partial rather than whole words. Every value is a bound SQL parameter. A term that is not understood is searched as plain text, so a typo finds nothing rather than showing an error. There is no rating menu beside it: `rating:` does the same, and two filters for one thing could disagree and show nothing.
