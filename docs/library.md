# Library: what is read

How a downloaded file becomes a work and its chapters. See [storage.md](storage.md) for how `index` stores them.

## Which files count

`index` walks each listed folder and its subfolders for `.html`, `.htm`, and `.epub` files. Symlinks are not followed. There is no file watcher. The files are only read.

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
| Several chapters | Inside `#chapters`, a chapter starts at each `div.meta.group`, or any block with an `h2.heading`, and runs to the next one. The `h2` is the title, and is left out of the text. The chapter's own summary and notes come first, then its text and its end notes. Empty blocks are left out. |
| One chapter | `#chapters` has an `h2.toc-heading` that repeats the work's title, and a `div.userstuff`. The heading is left out, and the chapter has no title. |
| No `#chapters` | The whole `body` is one chapter. |

The work's Notes (in `#preface`) and End Notes (`#endnotes`) are stored on the work, as HTML, not on a chapter. A top note that only says "see the end of the work" is dropped.

## Tests

Parser tests use made-up AO3-style HTML under `tests/fixtures/html/`, with placeholder names. They cover plural labels, anonymous works, and pseuds with series, and each chapter layout above. `tests/fixtures/epub/` is a made-up EPUB, unzipped, laid out like AO3's: a preface split in two files, Calibre's class names, and a chapter that runs into the next file. The tests zip it.

`demo/` holds six public-domain stories in the same format, with made-up tags and work IDs past AO3's range. It is for trying the app and for the screenshots in `docs/images/`. The release archives include it.

## EPUB

AO3 makes its EPUB with Calibre from the same HTML. Calibre splits it into files, at page breaks and between chapters, and renames most classes (`.meta` becomes `calibre1`). It keeps the ids `#preface`, `#chapters`, `#afterword`, and `#endnotes`, and `dl.tags`, `.byline`, and `h2.heading`.

So `epub` puts the download back together, and `parser` reads it like HTML:

- `META-INF/container.xml` names the OPF. The OPF's spine gives the files in reading order.
- Each file's `#preface`, `#chapters`, and `#afterword` are joined into one of each, in that order.
- **Metadata comes from the preface, not from the OPF.** The OPF has a flat `dc:subject` list with no types, and its identifier is a UUID. Without `.meta`, the preface itself is the block the details are read from.
- A chapter heading in an EPUB is only the chapter's title. It gets `Chapter N: ` in front, as in the HTML. `Chapter 2` alone stays as it is.
- A link to another file in the book, such as `part_004.html#endnotes`, becomes `#endnotes`. This is the only change made to the stored HTML.
- If the same work is in both formats, the HTML wins: `index` reads HTML files first.
- Reading a work does not open the EPUB: its text is already in the database. `/raw/<id>` sends it as a download.

Only one EPUB from AO3 was there to build this on. One-shots, untitled chapters, and very long chapters follow the same rules as the HTML, but have not been seen in an EPUB yet.
