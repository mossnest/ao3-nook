# Changelog

## [Unreleased]

### Added

- One chapter per page, as on AO3: `/works/<id>/<n>`. A work with several chapters has a list of its chapters above the text, and Previous and Next below it. ← and → turn chapters.
- Manage shows the version.

### Changed

- The text of each work is stored in the database, one row per chapter, so the reader no longer opens the original file. A work whose file was deleted can be read until the next `index`.
- `index` compares each file's modification time and size, and skips unchanged files without reading them. A new parser version makes `index` read the files again.
- Notes and End Notes are stored as HTML. The chapter list no longer needs a script, and the "Back to top" link is gone.
- The Aa settings now apply to every page. The Text size setting is gone: text is 1rem (it was 1.1875rem in the reader), and the zoom of the browser changes it. Spacing sets the line height of the whole site: 1.25, 1.5 (default), and 2. The Width steps are 42, 52.5 (default), and 65.625 rem (they were 42, 60, and 76).
- The work's Summary is shown on the first chapter only, above the Notes. The Summary, Notes, and End Notes are a little narrower than the text, and centered.
- The shelf's search box and filters, and the links in the top bar, use a smaller font, so the filters fit on one line at the narrow width.
- Each work in a list shows its fandoms, relationships, summary, rating, words, chapters, and last update, to help you remember it. The title and author are larger, and the authors, fandoms, and relationships are links. The shelf and tag pages show 30 works per page, not 60.
- The search box is no longer focused when the shelf opens, because ← and → did not turn pages while it was. Press `/` to search.
- The database now holds the text of your library, so it is about as large as the library's text.
- The database schema changed. Run `ao3-nook reset`, then `ao3-nook index`.

## [0.4.0] - 2026-12-03

### Added

- Pagination on the shelf and on every list page. Works use 60 per page; authors, fandoms, relationships, characters, and tags use 100. Each list shows the total count. ← and → follow the pager.

### Changed

- The default port is 7600.
- The server listens on 127.0.0.1 only. `serve --host` is gone. Forward the port with SSH to open it from another computer.
- `/` is the full shelf: search (`/?q=…`), filters, and the work list. The separate `/works` list and `/search` pages are gone.
- Search, rating, sort, and direction sit in one Apply form. The finished / in-progress status filter is gone.
- Author, fandom, relationship, character, and tag lists default to most works first.
- The shelf defaults to Updated, descending.
- The reader shows Published and Updated dates when the download has them.

## [0.3.0] - 2026-11-09

### Added

- Notes and End Notes in the reader.
- Chapter list and "Back to top" link for works with several chapters.
- Filter work lists, search results, and tag pages by rating and by status (finished or in progress).
- Sort by word count or by the last update on AO3.
- Manage page: lists the library folders, adds and removes them, runs index, and shows the paths and counts from `info`. An empty shelf links to it.
- `/` focuses Search.
- `info` and Manage count the works in the database. A database they cannot use is shown as unusable, rather than a failure.

### Security

- Manage answers only this computer, even when `serve` listens on a wider address. A form posted from another site is refused.
- When listening on this computer only, `serve` refuses a request whose `Host` is not `localhost`, `127.0.0.1`, or `[::1]`, so a web page cannot reach the shelf by pointing its own name at this computer.

### Changed

- The `Completed` date of a finished multi-chapter work is now used as its updated date.
- The database schema changed. Run `ao3-nook reset`, then `ao3-nook index`.

## [0.2.0] - 2026-10-09

### Added

- `info` command: shows the config, the paths, and the listed folders.
- `reset` command: deletes the database so `index` can rebuild it.
- Additional Tags on the work page, each linking to its tag page.

### Changed

- A database with the wrong schema version now says to run `reset` and then `index`.

## [0.1.0] - 2026-09-30

### Added

- `add`, `remove`, `index`, and `serve` commands.
- Reads downloaded AO3 HTML files into SQLite: title, author, summary, tags, and stats.
- Shelf with search, sorting, and browsing by author, fandom, relationship, character, and tag, plus a random work.
- Reader on each work page, with the original file one click away.
- Appearance panel: theme (Paper, White, Sepia, AO3, Night), text size, width, and spacing.
