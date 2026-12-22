# ao3-nook

A small, fast, local-first reader and library for the AO3 works you have downloaded as HTML or EPUB.

## Features

- **small and simple**: one file of about 3 MB with the web interface built in. Nothing to install, no account, and no internet connection needed.
- **made for AO3 downloads**: reads AO3's HTML and EPUB files with their tags, summaries, notes, and chapters.
- **fast**: indexes 10,000 works in about 3 seconds. Indexing again reads only the files that changed.
- **AO3-style browsing**: search, filter by rating, and browse by author, fandom, relationship, character, and tag. Each work shows AO3's rating, warning, category, and complete symbols.
- **comfortable reading**: one chapter per page, with keyboard shortcuts to turn pages and a chapter list.
- **customizable themes**: seven built-in themes, AO3's among them, and an editor with a live preview for colors, font, text size, width, and spacing. Themes can be copied and shared as text.
- **private and local-first**: runs on your computer, and nothing is uploaded. Your downloads stay where they are, and the index can be rebuilt at any time.

## Screenshots

<p>
  <img src="docs/images/library.png" width="32%" alt="The library: a list of works with their symbols and tags">
  <img src="docs/images/work.png" width="32%" alt="Reading a work">
  <img src="docs/images/themes.png" width="32%" alt="The theme editor with a live preview">
</p>

<sub>Library · Reader · Theme editor</sub>

## Download and run

Download the archive for your system from [Releases](https://github.com/mossnest/ao3-nook/releases/latest). Keep it running while you read.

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

## Compared with other tools

ao3-nook is for reading works you already downloaded from AO3, on a computer. Other tools may fit you better.

| Tool | Platform | Good for |
|---|---|---|
| **ao3-nook** | Windows, macOS, Linux | A reader and library, in your browser, for AO3 works you already downloaded |
| [KOReader](https://koreader.rocks) + [AO3Downloader](https://github.com/IntrovertedMage/AO3Downloader.koplugin) | Kindle, Kobo, other e-readers, Android | Browsing, downloading, and reading AO3 on an e-reader |
| [FanFicFare](https://github.com/JimmXinu/FanFicFare) + [Calibre](https://calibre-ebook.com) | Windows, macOS, Linux | Downloading from many fanfiction sites and managing the EPUBs |
| [CO3](https://github.com/tbvns/CO3) | Android | An AO3 reader app |
| [Fanficly](https://github.com/yennster/fanficly) | iPhone, iPad, Mac, Windows | An AO3 reader app |
| [BookStash](https://github.com/eirthae/bookstash) | Android | An offline library for AO3 and other web fiction |

## Design

See [docs/design.md](docs/design.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Versions up to 0.7.0 were released under MIT.

The stories in `demo/` are in the public domain. Their tags and AO3 links are made up.

Not affiliated with the Organization for Transformative Works or Archive of Our Own. The symbols in the work list follow AO3's convention, drawn by ao3-nook.
