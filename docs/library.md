# Library: what is read

How a downloaded file becomes a work and its chapters. See [storage.md](storage.md) for how `index` stores them.

## Which files count

`index` walks each listed folder and its subfolders for `.html` and `.htm` files. Symlinks are not followed. There is no file watcher. The files are only read.

A file with no AO3 work link is logged and skipped. So is a file that fails to parse. A skipped file does not remove a work that was stored from it before.

## What is read

From each AO3 download:

- title, authors, summary, source URL, published, updated
- rating, warnings, categories, fandoms, relationships, characters, additional tags
- language, words, chapters (the stats text, such as `3/?`), series, collections
- notes and end notes
- the chapters themselves (see below)

AO3 writes some labels in singular or plural (`Fandom` / `Fandoms`). Both are the same.

The kinds of tags stay apart. Each is stored with its own type, and the rating is its own field. Nothing is merged into one list of keywords.

**Authors** come from `a[rel=author]` links when there are any. Otherwise the plain "by ..." text is used, which covers Anonymous. Each author is also stored as a tag of type `author`, so authors can be browsed.

**Source.** `source_url` is the first link to an AO3 work page, ignoring comment links and query strings. `ao3_id` is the number in it (`/works/<id>`). It says which work a file is, even if the file moves.

**Dates.** `updated` is the `Updated` date, else the `Completed` date, else `Published`. A finished multi-chapter work shows `Completed` where it showed `Updated`.

## Chapters

A chapter is stored as its own row: a title and the chapter's HTML, unchanged. The reader inserts it as it is, under the page's Content-Security-Policy (see [web.md](web.md#safety)).

| In the file | Chapters |
| --- | --- |
| Several chapters | Inside `#chapters`, a chapter starts at each `div.meta.group` and runs to the next one. The group's `h2` is the title, and is left out of the text. The chapter's own summary and notes come first, then its text and its end notes. |
| One chapter | `#chapters` has an `h2.toc-heading` that repeats the work's title, and a `div.userstuff`. The heading is left out, and the chapter has no title. |
| No `#chapters` | The whole `body` is one chapter. |

The work's Notes (in `#preface`) and End Notes (`#endnotes`) are stored on the work, as HTML, not on a chapter. A top note that only says "see the end of the work" is dropped.

## Tests

Parser tests use made-up AO3-style HTML under `tests/fixtures/html/`, with placeholder names. They cover plural labels, anonymous works, and pseuds with series, and each chapter layout above.

`demo/` holds six public-domain stories in the same format, with made-up tags and work IDs past AO3's range. It is for trying the app and for the screenshots in `docs/images/`. The release archives include it.

## EPUB (later)

Not built. This is what a sample from AO3 shows, so the plan has something to stand on.

- AO3 makes its EPUB with Calibre from the same HTML. It has a preface file with the same `dl.tags` block and the same work link, one file per chapter, and an end-notes file.
- **Metadata comes from that preface, not from the OPF.** The OPF has a flat `dc:subject` list with no types, and its identifier is a UUID.
- Chapters come from the spine, into the same `chapters` rows as HTML. Calibre splits large files, so one chapter may take several. Check with a long work before building.
- Reading a work does not open the EPUB: its text is already in the database.
- `/raw/<id>` sends an EPUB as a download. There are no images to serve.
- If the same work is in both formats, the earlier path wins, as it does for two HTML copies.
