# Changelog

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
