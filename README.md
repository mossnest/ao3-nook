# ao3-nook

A small, fast, offline reader for the AO3 works you have downloaded as HTML or EPUB.

## Features

- **small and simple**: one file of about 3 MB with the web interface built in. Nothing to install, no account, and no internet connection needed.
- **made for AO3 downloads**: reads AO3's HTML and EPUB files with their tags, summaries, notes, and chapters.
- **fast**: indexes 10,000 works in about 3 seconds. Indexing again reads only the files that changed.
- **AO3-style browsing**: search, filter by rating, and browse by author, fandom, relationship, character, and tag. Each work shows AO3's rating, warning, category, and complete symbols.
- **comfortable reading**: one chapter per page, with keyboard shortcuts to turn pages and a chapter list.
- **customizable themes**: seven built-in themes, AO3's among them, and an editor with a live preview for colors, font, text size, width, and spacing. Themes can be copied and shared as text.
- **private and offline**: runs on your computer, and nothing is uploaded. Your downloads stay where they are, and the index can be rebuilt at any time.

## Screenshots

<p>
  <img src="docs/images/library.png" width="32%" alt="The library: a list of works with their symbols and tags">
  <img src="docs/images/work.png" width="32%" alt="Reading a work">
  <img src="docs/images/themes.png" width="32%" alt="The theme editor with a live preview">
</p>

<sub>Library · Reader · Theme editor</sub>

## Download and run

Download the archive for your system from [Releases](https://github.com/mossnest/ao3-nook/releases/latest).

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

### First run

Open http://127.0.0.1:7600/manage, add your downloads folder, and click **Index**. To try it first, add the `demo` folder from the archive. Keep ao3-nook running while you read.

(Optional) Run `ao3-nook --help` for the command-line options.

## Compared with other tools

ao3-nook reads works you have already downloaded from AO3. It does not connect to AO3.

| Tool | Platform | Kind | Gets works from |
|---|---|---|---|
| **ao3-nook** | Windows, macOS, Linux | Offline reader | Files you downloaded from AO3 |
| [KOReader](https://koreader.rocks) + [AO3Downloader](https://github.com/IntrovertedMage/AO3Downloader.koplugin) | Kindle, Kobo, other e-readers, Android | Offline reader, with an AO3 client plugin | AO3 |
| [FanFicFare](https://github.com/JimmXinu/FanFicFare) + [Calibre](https://calibre-ebook.com) | Windows, macOS, Linux | Downloader and e-book manager | AO3 and many other fanfiction sites |
| [CO3](https://github.com/tbvns/CO3) | Android | AO3 client | AO3 |
| [Fanficly](https://github.com/yennster/fanficly) | iPhone, iPad, Mac, Windows | AO3 client | AO3 |
| [BookStash](https://github.com/eirthae/bookstash) | Android | Offline reader, with a downloader | AO3 and other web fiction sites |

## Design

See [docs/design.md](docs/design.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

The stories in `demo/` are in the public domain. Their tags and AO3 links are made up.

Not affiliated with the Organization for Transformative Works or Archive of Our Own. The symbols in the work list follow AO3's convention, drawn by ao3-nook.
