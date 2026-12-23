# Changelog

## Unreleased

### Added

- Each work remembers, in your browser, where you stopped reading: the same chapter opens at the same place, and its first chapter links to "Continue from" there.
- Search terms inspired by AO3's: `"a phrase"`, `-` to leave out, and fields such as `fandom:`, `tag:`, `warning:none`, `category:ff`, `rating:t`, `complete:1`, and `words:>10000`. "Search tips" after the work count lists them.

### Changed

- Search with several words finds works with every word somewhere, not only the words side by side.
- The rating menu is gone. Use `rating:` in search, such as `rating:t`.

## [0.8.0] - 2026-12-23

### Added

- A theme editor, from "Edit themes" in the Appearance panel: duplicate a theme, then change its colors and the text of a work (size, font, width, line height, paragraph spacing, indent, and justify), with a live preview. Themes can be copied and pasted as TOML.
- Three built-in themes: Snow, the new default, Moss, and Nest. Snow replaces White.
- Work lists show AO3's rating, warning, category, and complete symbols, laid out as on AO3.

### Changed

- The theme, with the text size, width, and spacing, is saved in `config.toml`, so it is the same in every browser and after a change of port.
- The license is now GPL-3.0-or-later, from MIT.

### Fixed

- A work that is not in English is no longer marked as English, so the browser offers to translate it.

## [0.7.0] - 2026-12-22

### Added

- Reads AO3's EPUB downloads like the HTML. A work in both formats is read from its HTML.
- A `demo` folder of public-domain stories to try the app with, also in the release archives.
- Screenshots in the README, which now installs from Releases.
- Manage sets the port, and its About section shows the version, the source, and the license.

### Changed

- `info` is now `stat`, and Manage's Info section is Stat.
- `ao3-nook` with no command runs `serve`, so a double-click starts it.

## [0.6.0] - 2026-12-10

### Added

- Search on tag lists and on tag pages. `/` focuses it.

### Changed

- Works in a list show every fandom, then every relationship, character, and additional tag. The facts line includes categories. Lists show 20 works per page.
- A tag page is headed with its kind, such as `Author: name`.
- `index` is faster, and reports how long it took.
- Works missing a word count or date sort last.

## [0.5.0] - 2026-12-04

### Added

- One chapter per page, as on AO3, with a list of chapters above the text and Previous and Next below it. ← and → turn chapters.
- Works in a list show their fandoms, relationships, summary, rating, words, chapters, and last update. Authors, fandoms, and relationships link to their pages.
- Manage shows the version.

### Changed

- The text of each work is stored in the database, so the reader no longer opens the original file. The database is about as large as the text of your library.
- `index` skips files whose modification time and size are unchanged, so running it again is quick.
- The Aa settings (theme, width, and spacing) apply to every page. Text size is gone: use the zoom of the browser. The default width is narrower.
- The work's Summary is shown on the first chapter only, above the Notes.
- Lists show 30 works per page, not 60. The search box is not focused when the shelf opens, so ← and → can turn pages. Press `/` to search.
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
