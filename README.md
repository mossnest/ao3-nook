# ao3-nook

A tiny, personal nook for AO3 works you have downloaded as HTML.

Your files stay where they are. ao3-nook reads the details inside each file, keeps an index in SQLite, and serves a small shelf and reader on your own computer.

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

| | Path |
| --- | --- |
| Config | `~/.config/ao3-nook/config.toml` (`dirs`, `port`) |
| Database | `~/.local/share/ao3-nook/nook.sqlite` |
