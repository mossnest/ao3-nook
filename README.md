# ao3-nook

A tiny, personal nook for AO3 works you have downloaded as HTML.

Your files stay where they are. ao3-nook reads the details and the text inside each file, keeps them in SQLite, and serves a small shelf and chapter-by-chapter reader on your own computer. EPUB support is planned.

## Install

You need Rust and a C compiler (SQLite is built in).

```bash
cargo install --path .
```

## Use

```bash
ao3-nook add ~/Downloads/AO3    # list a folder of downloaded works
ao3-nook index                  # read the folders and update the database
ao3-nook serve                  # open http://127.0.0.1:7600
```

Run `index` again after downloading more. See `ao3-nook --help` for more commands.

With `serve` running, Manage in the header lists folders, indexes them, and shows the same paths and counts as `info`. The server listens on this computer only. Forward the port with SSH to open it from another computer.

## Files

`config.toml` holds `dirs` and `port`. On Linux, `XDG_CONFIG_HOME` and `XDG_DATA_HOME` move these folders.

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Config | `~/.config/ao3-nook/config.toml` | `~/Library/Application Support/ao3-nook/config.toml` | `%APPDATA%\ao3-nook\config\config.toml` |
| Database | `~/.local/share/ao3-nook/nook.sqlite` | `~/Library/Application Support/ao3-nook/nook.sqlite` | `%APPDATA%\ao3-nook\data\nook.sqlite` |

The database can be rebuilt with `reset` and `index`. Only `config.toml` is worth a backup.

## Alternatives

ao3-nook is aimed at AO3 fanfiction. These tools may fit better for other needs or workflows.

| User scenario | Recommended solution |
|---|---|
| Fanfiction downloading and EPUB management | [FanFicFare + Calibre](https://github.com/JimmXinu/FanFicFare) |
| Dedicated AO3 reader app | [CO3](https://github.com/tbvns/CO3), [Fanficly](https://github.com/yennster/fanficly) |
| Local-first library for multiple web-fiction sources | [BookStash](https://github.com/eirthae/bookstash) |

## Design

See [docs/design.md](docs/design.md).

## License

MIT. See [LICENSE](LICENSE).

Not affiliated with the Organization for Transformative Works or Archive of Our Own.
