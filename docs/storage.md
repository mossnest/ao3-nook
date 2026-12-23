# Storage: files, the database, and indexing

One SQLite file and one config file. See the [table in design.md](design.md#what-lives-where) for what each command does to them.

## Files and paths

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Config | `~/.config/ao3-nook/config.toml` | `~/Library/Application Support/ao3-nook/config.toml` | `%APPDATA%\ao3-nook\config\config.toml` |
| Database | `~/.local/share/ao3-nook/nook.sqlite` | `~/Library/Application Support/ao3-nook/nook.sqlite` | `%APPDATA%\ao3-nook\data\nook.sqlite` |

`directories` picks the folders. On Linux, `XDG_CONFIG_HOME` and `XDG_DATA_HOME` move them. On Windows and macOS they do not, so a test or a trial run there needs another way to point at other folders.

`config.toml` has `dirs` (the folder list), `port`, `theme` (the name of the theme in use; an unknown name is Snow), and `themes` (your own themes, as `[[themes]]` tables; a missing value is Snow's). Nothing else. An old `host` setting is ignored. Folders are stored as absolute paths. `add` requires the folder to exist. `remove` does not, so you can drop a folder you already deleted.

Nothing here needs a backup. The database can always be rebuilt from your files.

## The database

```text
works      id, ao3_id (unique), path (unique), mtime, size, parser_version,
           title, author, summary, source_url, published, updated, rating,
           language, words, chapters, series, collections, author_notes, end_notes,
           added_at
chapters   work_id, position, title, html        (primary key: work_id + position)
tags       id, type, name                        (type + name unique)
work_tags  work_id, tag_id                       (primary key; also indexed by tag_id)
```

- `works.id` is our own `AUTOINCREMENT` number, used in `/works/<id>`. It is not reused while the database lives, so an old bookmark gets a 404, never another work. After `reset` the numbers start again.
- `ao3_id` is only used by `index`, to recognize a work.
- `path`, `mtime`, `size`, and `parser_version` describe the file the work was read from. See Indexing.
- `chapters` holds the text. `position` counts from 1. `title` may be empty. `html` is the chapter as it was in the file. A work's notes and end notes are on its row, as HTML. `works.chapters` is only the stats text (`3/?`), not a count of rows.
- `type` in `tags` is `author`, `rating`, `warning`, `category`, `fandom`, `relationship`, `character`, or `additional`. The rating is also a column on `works`, for `rating:` in search.
- `author` is the text as shown, including pseuds such as `PseudName (AccountName)`. Series, collections, and dates are plain text. `words` is a number. `mtime` is the file's time in nanoseconds.
- `added_at` is set once, when the work is first added.
- The schema version is in `PRAGMA user_version`. There are no migrations. On a mismatch the program stops and tells the user to run `reset` and then `index`.
- Both `index` and `serve` create the database if it is missing.

On every connection: **WAL mode**, so `serve` keeps working while `index` writes, a short busy timeout so brief write overlap waits instead of failing immediately, and **foreign keys on**, so deleting a work deletes its `chapters` and `work_tags` rows. `index` does all its writes in one transaction. `serve` shares one connection behind a mutex. Hold the lock only while running a query.

The chapters make the file as big as the text of your library. That is fine for a cache you can delete.

## Indexing

`index` reads the folder list. If a listed folder does not exist, it stops with an error before changing anything.

It collects the `.html`, `.htm`, and `.epub` files from all folders, sorts them by path with HTML files before EPUB files, and drops duplicates, so overlapping folders are fine. It loads the stored file stamps once; if nothing changed and nothing was removed, it finishes without opening a write transaction. Otherwise, for each file (reading and parsing changed files in parallel batches, then applying them in path order):

1. If the work stored for this path has the same `mtime`, `size`, and `parser_version`, nothing changed. Remember its `ao3_id` as used and move on. The file is not read.
2. Otherwise read and parse the file. On failure, log it and skip. The file time and size were taken before the read, so a file that changes meanwhile is read again by the next run.
3. If an earlier file in this run already used this `ao3_id`, log the conflict and skip. The earlier file wins, so the result is the same on every run, and a work in both formats is read from its HTML.
4. If a different work is stored at this path, delete it. Then insert the work, or update the row with the same `ao3_id`: path, file time, details, tags, and all its chapters.

After all files:

1. Delete works whose stored path was not found on disk, and log each one. A file that exists but failed to parse is kept.
2. Delete every tag that no work uses.

A removed file means a removed work, with its chapters, and its URL returns 404.

**`parser_version`** is a number in the code. It goes up when a change to the parser or to how chapters are cut would give a different result for the same file. The next `index` reads those works again. The schema version is separate: it goes up when the tables change, and needs a `reset`.

File time and size are enough, since downloads are not edited in place, and not reading every file makes `index` fast. A file replaced by one with the same time and size is missed. `reset` and `index` fix it. There is no hash.

## `reset`

`reset` deletes `nook.sqlite` with its `-wal` and `-shm` files. It never opens the database. It does not touch the config or your files. Stop `serve` first: a server that keeps running holds the deleted file open and shows the old data until it restarts.

## Running together

`index` and `serve` can run at once. `index` writes in one transaction, and `serve` sees the new data when it commits. A second `index` started while one runs may stop with "database is locked" and change nothing. Run it again.
