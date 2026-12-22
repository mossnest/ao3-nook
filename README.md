# ao3-nook

A tiny, personal, local-first shelf and reader for AO3 works you have downloaded as HTML or EPUB.

![The shelf: a list of works with their tags](docs/images/shelf.png)

![Reading a work](docs/images/work.png)

## Features

- A single small program (about a 3 MB download) with the web interface built in.
- Runs locally. Nothing is uploaded, and no account is needed.
- Your downloads stay where they are. The index can be rebuilt any time.
- Read one chapter per page, with keyboard shortcuts to turn pages.
- Browse and search by author, fandom, relationship, character, and tag.
- Themes you can make your own: colors, and the font, size, width, and spacing of the text.

## Download and run

Download the archive for your system from [Releases](https://github.com/mossnest/ao3-nook/releases/latest), unpack it, and run `ao3-nook`. Keep it running while you read.

### Windows (x86_64)

1. Unzip `ao3-nook-<version>-x86_64-pc-windows-msvc.zip`.
2. Double-click `ao3-nook.exe`.
3. If SmartScreen stops it, choose **More info**, then **Run anyway**.

### macOS (Apple Silicon)

```bash
tar -xzf ao3-nook-*-aarch64-apple-darwin.tar.gz
cd ao3-nook-*-aarch64-apple-darwin
xattr -d com.apple.quarantine ao3-nook    # allow an unsigned binary
./ao3-nook
```

### Linux (x86_64)

```bash
tar -xzf ao3-nook-*-x86_64-unknown-linux-gnu.tar.gz
cd ao3-nook-*-x86_64-unknown-linux-gnu
./ao3-nook
```

### Other platforms

Build from source with Rust and a C compiler:

```bash
cargo install --git https://github.com/mossnest/ao3-nook
```

## Use

1. Open http://127.0.0.1:7600.
2. In **Manage**, add the full path of your downloads folder, then click **Index**. Index again after downloading more. To try it first, add the `demo` folder from the archive.
3. (Optional) Run `ao3-nook --help` for the command-line options.

## Files

`ao3-nook stat` shows where the config and the database are. Details are in [docs/storage.md](docs/storage.md).

## Alternatives

ao3-nook is aimed at AO3 fanfiction. These tools may fit other needs better.

| User scenario | Recommended solution |
|---|---|
| Fanfiction downloading and EPUB management | [FanFicFare + Calibre](https://github.com/JimmXinu/FanFicFare) |
| Dedicated AO3 reader app | [CO3](https://github.com/tbvns/CO3), [Fanficly](https://github.com/yennster/fanficly) |
| Local-first library for multiple web-fiction sources | [BookStash](https://github.com/eirthae/bookstash) |

## Design

See [docs/design.md](docs/design.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Versions up to 0.7.0 were released under MIT.

The stories in `demo/` are in the public domain. Their tags and AO3 links are made up.

Not affiliated with the Organization for Transformative Works or Archive of Our Own. The symbols in the work list follow AO3's convention, drawn by ao3-nook.
