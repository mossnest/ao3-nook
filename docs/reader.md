# Reader: the work page and the Appearance settings

The reader is server-rendered and works without JavaScript. `settings.js` adds the Appearance panel and a few keys. It is checked by hand (see the end of this document).

## The work page

`/works/<id>` shows chapter 1. `/works/<id>/<n>` shows chapter `n`, counted from 1. A number that is out of range is a 404. The chapters come from the database, so the original file is not opened. A work whose file has gone stays readable until the next `index` removes it.

Top to bottom:

1. Title, author, and short facts: Published, Updated, words, chapters, and language, joined by " · ".
2. The work's summary and tags. Authors, fandoms, relationships, and characters link to their pages. Links to the original file and to AO3 follow.
3. For a work with two or more chapters: the list of chapters (see below).
4. The work's Notes, on the first chapter only.
5. The chapter: its title (only when the work has two or more chapters), then its text, unchanged.
6. The work's End Notes, on the last chapter only.
7. For a work with two or more chapters: Previous and Next.
Reading is one chapter per page, as on AO3. An "Entire work" option is planned and is not part of this version.

### Chapter links

A work with one chapter has none. Otherwise the top has a closed "Chapters (N)" list of every chapter title, to pick a chapter by name, and the bottom has Previous and Next, for when a chapter is finished. The list is a `<details>` element, so it needs no script, and the chapter on screen is in bold. The first chapter has no Previous, and the last has no Next. The links carry `rel="prev"` and `rel="next"`, so ← and → follow them the same way they follow the pager.

A chapter with no title is called "Chapter N", in the list and above its text.

## Appearance

A panel in the header, opened with `Aa`. The choices are saved in the browser (`localStorage`) and set as `data-*` attributes on `<html>`. `settings.js` applies the saved ones in `<head>`, before the page is drawn, so the theme does not flash. `style.css` does the rest. One setting covers the whole site. An unknown saved value is the default.

| Setting | Choices |
| --- | --- |
| Theme | Paper (default), White, Sepia, AO3, Night |
| Text size | three steps |
| Width | 52, 65 (default), and 81 rem: about 88, 109, and 136 characters per line at the default text size |
| Spacing | three steps |

## Other keys

- `/` focuses Search, unless a field has the focus.
- ← and → follow the previous and next link of the pager or of the chapter links.
- On Manage, the Index button says Indexing… while the request runs.

## Checking the script by hand

`cargo test` does not run the script. Before a release, open a work with several chapters and the shelf with more than one page.

1. Each theme and each size, width, and spacing step changes the page. Reload keeps them. Reset returns the defaults. The theme does not flash on load.
2. `/` focuses Search on the shelf. It does nothing while a field has the focus.
3. ← and → turn the pager on the shelf, and the chapters on a work.
4. The chapter list opens and closes with the script off, and each link goes to its chapter.
5. The first chapter has no Previous, the last has no Next, and a one-chapter work has no links.
6. The Index button on Manage is disabled and says Indexing… until the page comes back.
