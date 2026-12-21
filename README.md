# ao3-nook

A tiny, personal, local-first shelf and reader for AO3 works you have downloaded as HTML.

![The shelf: a list of works with their tags](docs/images/shelf.png)

![Reading a work](docs/images/work.png)

## Features

- One small program, about 3 MB, with the web interface built in. Nothing else to install.
- Your downloads stay where they are. The index can be rebuilt any time.
- Read one chapter per page, with ← and → to turn pages.
- Browse and search by author, fandom, relationship, character, and tag.
- Themes, text width, and line spacing.
- Runs only on your computer.

## Install

Download the archive for your system from [Releases](https://github.com/mossnest/ao3-nook/releases/latest). The binaries are not signed.

### Linux (x86_64)

```bash
tar -xzf ao3-nook-*-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin
mv ao3-nook-*-x86_64-unknown-linux-gnu/ao3-nook ~/.local/bin/
```

Make sure `~/.local/bin` is on your `PATH`.

### macOS (Apple Silicon)

```bash
tar -xzf ao3-nook-*-aarch64-apple-darwin.tar.gz
cd ao3-nook-*-aarch64-apple-darwin
xattr -d com.apple.quarantine ao3-nook
sudo mkdir -p /usr/local/bin
sudo mv ao3-nook /usr/local/bin/
```

The `xattr` line lets macOS run a binary that is not signed.

### Windows (x86_64)

Unzip `ao3-nook-<version>-x86_64-pc-windows-msvc.zip` and run `ao3-nook.exe` from PowerShell in that folder. If SmartScreen stops it, choose **More info**, then **Run anyway**. Add the folder to your `PATH` to run it from anywhere.

### Other platforms

Intel Macs, Linux on ARM, and others can build from source with Rust and a C compiler:

```bash
cargo install --git https://github.com/mossnest/ao3-nook
```

## Use

```bash
ao3-nook add ~/Downloads/AO3    # list a folder of downloaded works
ao3-nook index                  # read the folders and update the database
ao3-nook serve                  # open http://127.0.0.1:7600
```

Run `index` again after downloading more. Manage in the header does the same from the browser. To try it first, add the `demo` folder: six public-domain stories in AO3's download format.

## Files

`ao3-nook stat` shows where the config and the database are. The database can be rebuilt with `reset` and `index`, so only `config.toml` is worth a backup. See [docs/storage.md](docs/storage.md) for details.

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

The stories in `demo/` are in the public domain. Their tags and AO3 links are made up.

Not affiliated with the Organization for Transformative Works or Archive of Our Own.
