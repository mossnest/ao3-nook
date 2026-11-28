# ao3-nook — Design

> A tiny, personal nook for your downloaded AO3 works.
>
> Your files stay where they are. ao3-nook just keeps an index.

## What it is

A local shelf for AO3 HTML files you already downloaded. ao3-nook reads the details inside those files (title, author, tags, and so on), stores them in a SQLite database, and serves a small web page on your own computer where you can search, browse, pick a random work, and read.

Linux first. Other platforms are not a goal yet.

## What it is not

Not a downloader, AO3 API client, mirror, online service, ebook manager, knowledge base, media server, recommender, or sync service. The reader shows your own files. It is not a copy of the AO3 site.

The test for any new feature:

> Does this make it easier to find, browse, or comfortably read works I already have?

If not, skip it.

## Principles

- **Works offline.** No AO3, cloud, or network is needed to run.
- **Your HTML files are the truth.** The app never copies them. The reader opens the original file every time.
- **The database is a cache.** Run `reset`, then `index`, and everything is back.
- **Reading and finding are separate.** The work page is for reading. The shelf pages are for finding.
- **Small first.** Build indexing, search, browse, random, and the reader. Do not build for formats or services we do not have.

## User jobs

- Find a work by character, relationship, or fandom.
- Pick something at random.
- Browse by fandom, relationship, character, AO3 tag, or author (including Anonymous).
- Read a work in the app.

## Overview

```text
Downloaded HTML  →  index (parse)  →  SQLite  →  local web UI
                         ↑
              original files stay in your folders
```

Rust, edition 2024.

| Need | Crate |
| --- | --- |
| CLI | `clap` |
| Config | `serde` + `toml` |
| Paths | `directories` |
| Hashing | `sha2` |
| SQLite | `rusqlite` (`bundled`) |
| HTML parsing | `scraper` |
| HTML pages | `maud` |
| HTTP | `axum` + `tokio` |
| Errors | `anyhow` |
| Logging | `tracing` + `tracing-subscriber` |

Building needs a C compiler, because SQLite is compiled in.

Keep the modules flat: CLI, paths, config, parser, indexer, database, reader, server. No plugins, no "any media type" layer, no repository layer.

The web UI is plain server-rendered HTML, CSS, and JS. No frontend framework, and no JSON API to build first. `static/style.css` and `static/settings.js` are compiled into the binary (`include_str!`), so there is nothing to install next to it.

## CLI

```text
ao3-nook [-v|--verbose] <command>

add <DIR>...      add folders to config.toml (skips ones already listed)
remove <DIR>...   remove folders from config.toml; their works leave at the next index
index             read the listed folders and update the database
serve [--port PORT]    start the web UI on 127.0.0.1 (default port 7600)
info              show the config, the paths, the listed folders, and what is stored (creates nothing)
reset             delete the database
```

- `-v` / `--verbose` turns on `debug` logging. The default is `info`. Each web request is logged only at `debug`.
- `add` and `remove` only edit the config. `index` takes no paths.
- `info` marks a missing config or database as "not created yet" and a listed folder that is gone as "(missing)". A database it cannot use is "unusable" rather than a failure. It creates nothing.
- `reset` is for when the database is unusable or you want a fresh start. It deletes `nook.sqlite` and the WAL files beside it, and never touches the config or your HTML files, so `reset` then `index` rebuilds everything. Stop `serve` first. Works get new ids.
- Log level and paths are not flags. Tests point the data and config folders elsewhere with `XDG_DATA_HOME` and `XDG_CONFIG_HOME`.

```bash
ao3-nook add ~/Downloads/AO3
ao3-nook index
ao3-nook serve
```

## Files and paths

```text
Data    ~/.local/share/ao3-nook/nook.sqlite
Config  ~/.config/ao3-nook/config.toml
```

One database covers every listed folder. It lives in the data folder, not next to the HTML.

`config.toml` has `dirs` (the folder list) and `port`. Nothing else. An old `host` setting is ignored.

Folders are stored as absolute paths. `add` requires the folder to exist. `remove` does not, so you can drop a folder you have already deleted.

Nothing in the data folder needs a backup. The database can always be rebuilt from the HTML files.

## Parsing

Read `.html` and `.htm` files in each folder and its subfolders. Symlinks are not followed. There is no file watcher.

From each AO3 download, take:

- title, authors, summary, source URL, published, updated
- rating, warnings, categories, fandoms, relationships, characters, additional tags
- language, words, chapters, series, collections, author notes

AO3 writes some labels in singular or plural (`Fandom` / `Fandoms`). Treat both the same.

Authors come from `a[rel=author]` links when there are any. Otherwise use the plain "by ..." text, which covers Anonymous. Each author is also stored as a tag of type `author`, so authors can be browsed. The UI, URLs, code, and schema all say "author".

`source_url` is the first link to an AO3 work page in the download, ignoring comment links and query strings. `ao3_id` is the number in it (`/works/<id>`). It tells us which work a file is, even if the file moves. A file without one is logged and skipped.

Parser tests use made-up AO3-style HTML under `tests/fixtures/html/` (placeholder names only).

## Database

```text
works      id, ao3_id (unique), path (unique), content_hash,
           title, author, summary, source_url, published, updated, rating,
           language, words, chapters, series, collections, author_notes,
           added_at
tags       id, type, name           (type + name unique)
work_tags  work_id, tag_id          (primary key; also indexed by tag_id)
```

- `works.id` is our own number, and `/works/<id>` uses it. It is `AUTOINCREMENT`, so a number is never reused. An old bookmark gets a 404, never a different work.
- `ao3_id` is only used by `index`, to recognize a work.
- `added_at` is set once, when the work is first added.
- `author` is the text as shown, including pseuds such as `PseudName (AccountName)`. Series, collections, chapters (such as `3/?`), and dates are plain text. `words` is a number.
- Both `index` and `serve` create the database if it is missing.
- The schema version is kept in `PRAGMA user_version`. There are no migrations. If the version does not match, the program stops and tells the user to run `reset` and then `index`.

Settings on every connection:

- **WAL mode**, so `serve` keeps working while `index` writes. `serve` sees the new data when the run finishes.
- **Foreign keys on** (SQLite has them off by default), so deleting a work also deletes its `work_tags` rows.

`index` does all its writes in one transaction, so a run that fails changes nothing.

`serve` shares one connection between requests, behind a mutex. Hold the lock only while running a query, never while waiting on something else.

## Indexing

`index` reads the folder list. If a listed folder does not exist, it stops with an error before changing anything.

It collects the HTML files from all folders, sorts them by path, and removes duplicates (so overlapping folders are fine). Then for each file:

1. Hash the file (SHA-256). If the work stored for this path has the same hash, the file has not changed. Remember that work's `ao3_id` as used, and go to the next file.
2. Otherwise parse the file. If parsing fails, log it and skip. The run continues.
3. If an earlier file in this run already used this `ao3_id`, log the conflict and skip. The earlier path wins, so the result is the same on every run.
4. If a different work is stored at this path, delete it (the file now holds another work). Then insert the work, or update the existing row with the same `ao3_id` (path, hash, details, tags).

After all files:

1. Delete works whose stored path was not found on disk, and log each one. A file that exists but failed to parse is not deleted.
2. Delete every tag that no work uses. Authors, fandoms, relationships, and the rest share the `tags` table, so this is one statement.

A removed file means a removed work. A bookmark to it returns 404. Rebuilding the database gives works new ids.

## Web UI

`/` is the full shelf: search, filters, and a paginated list of works. Sorting and filtering use query parameters:

- Tag lists: `sort=name|count`, `dir=asc|desc` (default: count, desc)
- Work lists: `sort=title|recent|updated|words`, `dir=asc|desc` (default: updated, desc)
- Work lists can also be filtered by rating: `rating=all|general|teen|mature|explicit|notrated` (default: all).
- Search is `/?q=…` on the same page, in one form with rating, sort, and direction. An empty `q` shows the whole shelf.

`recent` means most recently added to the shelf. `updated` means last updated on AO3: the `Updated` date, else the `Completed` date, else `Published`. The parser keeps `Completed` in `updated`, because a finished multi-chapter work shows it where it showed `Updated`.

Search is a simple text match on title, author, summary, and tags. It is case-insensitive for ASCII letters only. `%` and `_` in the query match themselves. `/` focuses the search box. ← and → follow the pager when a list has more than one page.

**60 works per page** on the shelf and on tag pages. **100 names per page** on author, fandom, relationship, character, and tag lists. Each list shows the total count. The pager links the first and last pages and the ones around the current page, with a "go to page" box that keeps the filters. `page=1` is omitted from URLs.

```text
GET  /  /random
GET  /works/<id>  /raw/<id>
GET  /authors  /author/<id>
GET  /fandoms  /fandom/<id>  /relationships  /relationship/<id>
GET  /characters  /character/<id>  /tags  /tag/<id>
GET  /manage                                          this computer only
POST /manage/add  /manage/remove  /manage/index       this computer only
```

`/manage` lists the library folders, adds and removes them, and runs `index`. It also shows the paths and counts from `info`. The forms post and then redirect back. A path has to be absolute, and the folder has to exist. Removing a folder leaves its works on the shelf until the next index, and leaves the files where they are. With no folders, Index clears the shelf. While an index is running, the button says Indexing…. If it fails, such as for a listed folder that is gone, the reason is shown and nothing changes. An empty shelf links here. Clearing the database stays `ao3-nook reset`, after stopping the server.

### Reader

`/works/<id>` is the reader. Search, tags, random, and the shelf all link here. `/raw/<id>` is the original file.

On each request, open the file and take the `#chapters` element, or `body` if there is none. Insert it into the page unchanged. Do not store a copy. If the file is gone, return 404.

The work's Notes (when there are any) go before the text, and its End Notes after it. They are also taken from the file on each request. For a work with two or more chapters, `settings.js` adds a "Chapters" list above the text, linking to each chapter heading, and a "Back to top" link below it.

The page shows title, author, short stats, then summary and tags, with links to the original file and to AO3. Authors, fandoms, relationships, and characters link to their tag pages.

Appearance is one setting for the whole site, opened from the header (`Aa`):

- Theme: Paper (default), White, Sepia, AO3, Night
- Text size, width, and spacing: three steps each

It is stored in the browser (`localStorage`). The saved theme is applied by `settings.js` in `<head>`, before the page is drawn.

### Safety

The files are your own, but treat their contents as untrusted.

- Pages are built with `maud`, which escapes text automatically. Titles, tags, and other text from the files are always passed through it, never glued into HTML by hand.
- Every page is sent with a Content-Security-Policy that stops inline scripts, embeds, `<base>`, frames, and forms that post elsewhere: `script-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-src 'none'`. So the app's own JS must be in separate files, never inline. (`form-action 'self'` and not `'none'`, because the app's own search and sort forms need it.)
- `/raw/<id>` sends the file unchanged with `Content-Security-Policy: sandbox`, so scripts in it cannot run as part of the app.
- **This computer only.** Manage answers only a client on this computer. A form posted from another site is refused: the `Origin` must match the `Host`, and `Sec-Fetch-Site` must say same origin.
- **Host names.** A page on another site can make its own name point to `127.0.0.1` (DNS rebinding) and then read the shelf as if it were that site. Its requests still carry its own name in `Host`. A request whose `Host` is not `localhost`, `127.0.0.1`, or `[::1]` is refused. A request with no `Host` comes from a program, not a browser, and is let through.
- `serve` listens on `127.0.0.1` only. Forward the port with SSH to open the shelf from another computer.

## Out of scope

Downloader, AO3 API, images as first-class objects, EPUB/TXT input, tag aliases, file watching, AI search, cloud sync, accounts, workskin CSS, per-work reading settings, reading progress, a font library, a separate `/read/<id>` page, several databases, full-text search, and database migrations.

## Later, if needed

- Personal tags and notes. This data cannot be rebuilt from the HTML, so it needs its own tables and a rule for keeping it when a file disappears.
- Static export of the index
- Workskin CSS
- Reader settings stored in config
- Tag aliases
- More input formats

## Tests

Unit tests for the parser, indexer, database, and reader, using made-up AO3-style HTML. A small HTTP check covers the main routes, the security header, escaping, and 404s.

Also try the parser by hand on a few real downloads. Do not commit them.

## Build order

1. CLI, paths, config, schema
2. `index` and parser, with test fixtures
3. Shelf UI: search, browse, random, `/raw/<id>`
4. Reader on `/works/<id>` and appearance settings
5. Release packaging
