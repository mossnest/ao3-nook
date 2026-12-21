//! Reads an AO3 EPUB back into one HTML document shaped like AO3's HTML download,
//! so `parser` reads both the same way.
//!
//! AO3 makes its EPUB with Calibre from that HTML. Calibre splits it into files and
//! renames most classes, but keeps `#preface`, `#chapters`, and `#afterword`.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use scraper::{ElementRef, Html, Selector};
use zip::ZipArchive;

static ROOTFILE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("rootfile").unwrap());
static ITEM: LazyLock<Selector> = LazyLock::new(|| Selector::parse("item").unwrap());
static ITEMREF: LazyLock<Selector> = LazyLock::new(|| Selector::parse("itemref").unwrap());
static BODY: LazyLock<Selector> = LazyLock::new(|| Selector::parse("body").unwrap());

pub fn is_epub(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
}

/// The files in the spine, in reading order. Each one's `#preface`, `#chapters`, and
/// `#afterword` are joined into one of each. A link to another file in the book,
/// such as `part_004.html#endnotes`, becomes `#endnotes`.
pub fn to_html(bytes: &[u8]) -> Result<String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).context("not a zip file")?;
    let container = Html::parse_document(&read(&mut zip, "META-INF/container.xml")?);
    let opf_path = container
        .select(&ROOTFILE)
        .find_map(|rootfile| rootfile.value().attr("full-path"))
        .context("no package file in META-INF/container.xml")?
        .to_string();
    let dir = opf_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let opf = Html::parse_document(&read(&mut zip, &opf_path)?);

    let hrefs: HashMap<&str, &str> = opf
        .select(&ITEM)
        .filter_map(|item| Some((item.value().id()?, item.value().attr("href")?)))
        .collect();
    let spine: Vec<&str> = opf
        .select(&ITEMREF)
        .filter_map(|itemref| hrefs.get(itemref.value().attr("idref")?).copied())
        .collect();
    anyhow::ensure!(!spine.is_empty(), "no files in the spine");

    let (mut preface, mut chapters, mut afterword, mut rest) =
        (String::new(), String::new(), String::new(), String::new());
    for href in &spine {
        let path = if dir.is_empty() {
            href.to_string()
        } else {
            format!("{dir}/{href}")
        };
        let page = Html::parse_document(&read(&mut zip, &path)?);
        let Some(body) = page.select(&BODY).next() else {
            continue;
        };
        for part in body.children().filter_map(ElementRef::wrap) {
            match part.value().id() {
                Some("preface") => preface += &part.inner_html(),
                Some("chapters") => chapters += &part.inner_html(),
                Some("afterword") => afterword += &part.inner_html(),
                _ => rest += &part.html(),
            }
        }
    }

    let mut html = format!(
        "<html><body><div id=\"preface\">{preface}</div><div id=\"chapters\">{chapters}</div>\
         <div id=\"afterword\">{afterword}</div>{rest}</body></html>"
    );
    for href in &spine {
        html = html.replace(&format!("href=\"{href}#"), "href=\"#");
    }
    Ok(html)
}

fn read(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<String> {
    let mut file = zip
        .by_name(name)
        .with_context(|| format!("no {name} in the EPUB"))?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .with_context(|| format!("{name} is not UTF-8"))?;
    Ok(text)
}

/// The EPUB fixture under `tests/fixtures/epub/`, zipped.
#[cfg(test)]
pub fn fixture() -> Vec<u8> {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/epub");
    let mut files = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    for path in files {
        let name = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        zip.start_file(name, options).unwrap();
        zip.write_all(&std::fs::read(&path).unwrap()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_spine_into_one_download_shaped_document() {
        let html = to_html(&fixture()).unwrap();
        let doc = Html::parse_document(&html);
        for id in ["preface", "chapters", "afterword"] {
            let selector = Selector::parse(&format!("#{id}")).unwrap();
            assert_eq!(doc.select(&selector).count(), 1, "{id}");
        }
        let preface = html.find("Example EPUB").unwrap();
        let chapter = html.find("The first placeholder chapter").unwrap();
        let end_notes = html.find("Placeholder end notes").unwrap();
        assert!(preface < chapter && chapter < end_notes);
    }

    #[test]
    fn links_to_another_file_in_the_book_stay_in_the_document() {
        let html = to_html(&fixture()).unwrap();
        assert!(!html.contains("Example_split_005.html"), "{html}");
        assert!(html.contains(r##"href="#endnotes""##), "{html}");
        assert!(html.contains(r##"href="#endnotes1""##), "{html}");
    }

    #[test]
    fn a_file_that_is_not_an_epub_is_an_error() {
        assert!(to_html(b"<html></html>").is_err());
    }

    #[test]
    fn recognizes_epub_files_by_extension() {
        assert!(is_epub(Path::new("a/work.epub")));
        assert!(is_epub(Path::new("a/work.EPUB")));
        assert!(!is_epub(Path::new("a/work.html")));
    }
}
