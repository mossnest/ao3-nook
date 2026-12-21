# ao3-nook — Design

> A tiny, personal nook for your downloaded AO3 works.
>
> Your files stay where they are. ao3-nook keeps an index, and the text you read from it.

This is the entry point. The other documents go deeper:

| Document | Covers |
| --- | --- |
| [library.md](library.md) | Which files are read, what is taken from them, and how a work becomes chapters |
| [storage.md](storage.md) | Files and paths, the database, and indexing |
| [web.md](web.md) | Routes, the shelf, Manage, and safety |
| [reader.md](reader.md) | The reader, the Appearance settings, and the manual checks for the script |
| [decisions.md](decisions.md) | Why the main choices were made |

## What it is

A local shelf for the AO3 works you already downloaded. It reads the details and the text inside each file, stores them in SQLite, and serves a small web page on your own computer where you can search, browse, pick a random work, and read it chapter by chapter.

One program, one binary, for Linux, Windows, and macOS. You start it from a terminal and use it in your browser. It is made for AO3 and keeps its kinds of metadata apart (fandoms, relationships, characters, tags, categories, rating, warnings). Input is AO3's HTML download. EPUB comes in a later version.

Not a downloader, AO3 API client, mirror, online service, ebook manager, media server, recommender, or sync service. It never changes your files. The reader shows your own files, not a copy of the AO3 site. The test for any new feature:

> Does this make it easier to find, browse, or comfortably read works I already have?

If not, skip it.

## Principles

- **Your files are the truth.** They are only read, never changed.
- **The database is a cache.** It holds the index and the text of each chapter. Run `reset`, then `index`, and everything is back.
- **Works offline.** No AO3, cloud, or network.
- **Reading and finding are separate.** The work page is for reading. The shelf pages are for finding.
- **This computer only.** The server listens on `127.0.0.1`, with no login. To use it from another computer, forward the port with SSH.
- **Small first.** Do not build for formats or services we do not have.

## Words

- **Work**: one AO3 work, from one file.
- **Chapter**: one part of a work. A work with no chapters is one chapter.
- **Shelf**: the list of works on `/`.

## Overview

```text
HTML files  →  index (parse)  →  nook.sqlite (works, chapters, tags)  →  local web UI
     ↑
your folders, never changed
```

Rust, edition 2024. Building needs a C compiler, because SQLite is compiled in.

| Need | Crate |
| --- | --- |
| CLI | `clap` |
| Config | `serde` + `toml` |
| Paths | `directories` |
| SQLite | `rusqlite` (`bundled`) |
| HTML parsing | `scraper` |
| Query strings | `serde_urlencoded` |
| HTML pages | `maud` |
| HTTP | `axum` + `tokio` |
| Errors | `anyhow` |
| Logging | `tracing` + `tracing-subscriber` |

The modules are flat: CLI (`main`), `paths`, `config`, `parser`, `indexer`, `database`, `maintenance`, `server`. No plugins, no "any media type" layer, no repository layer.

The web UI is server-rendered HTML, CSS, and one small script. No frontend framework, no JSON API. `static/*` is compiled into the binary (`include_str!`), so there is nothing to install next to it.

## Commands

```text
ao3-nook [-v|--verbose] [command]

add <DIR>...      add folders to config.toml (skips ones already listed)
remove <DIR>...   remove folders from config.toml; their works leave at the next index
index             read the listed folders and update the database
serve [--port PORT]    start the web UI on 127.0.0.1 (default port 7600); also runs with no command
stat              show the config, the paths, the listed folders, and what is stored (creates nothing)
reset             delete the database
```

- `-v` turns on `debug` logging (default `info`). Each web request is logged at `debug` only.
- `add` and `remove` only edit the config. `index` takes no paths.
- `stat` shows a missing config or database as "not created yet", a listed folder that is gone as "(missing)", and a database it cannot use as "unusable". It creates nothing.
- `reset` never touches the config or your files. Stop `serve` first. It does not open the database, so it works when the schema version is wrong.

```bash
ao3-nook add ~/Downloads/AO3
ao3-nook index
ao3-nook serve
```

## What lives where

| Data | Where | Source of truth | `reset` | `index` |
| --- | --- | --- | --- | --- |
| Downloaded files | your folders | yes | untouched | read only |
| Works, chapters, tags | `nook.sqlite` | no | deleted | changed files only |
| Folder list, port | `config.toml` | yes | untouched | read |
| Appearance settings | the browser | the browser | untouched | untouched |

After `reset` and `index`, the shelf looks the same. Work ids start again, so a bookmark to `/works/<id>` may point elsewhere or give a 404. "Added" order starts again too.

## Tests

`cargo test` covers the parser (chapters included), indexer, database, and an HTTP check of the main routes, the security header, escaping, and 404s. It uses made-up AO3-style files under `tests/fixtures/` with placeholder names, and temporary folders for the config and data. The script is not run by `cargo test`. [reader.md](reader.md) lists what to check by hand.

Also try the parser by hand on a few real downloads. Do not commit them.

## Out of scope

Downloader, AO3 API, images as first-class objects, TXT input, OPDS and other server protocols, login or sharing on a network, tag aliases, file watching, AI search, cloud sync, workskin CSS, per-work reading settings, reading progress, a font library, several databases, full-text search, and database migrations.

## Later, if needed

- **EPUB input.** The plan is in [library.md](library.md#epub-later).
- **Entire work.** An option, like AO3's, to read every chapter on one page.
- EPUB export.
- Personal tags and notes. This data cannot be rebuilt from the files, so it needs its own file and a rule for keeping it when a file disappears.
- Static export of the index, workskin CSS, reader settings in the config, tag aliases.
- CI that also runs the tests on Windows and macOS (release builds already do).
