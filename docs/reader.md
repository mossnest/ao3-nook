# Reader: the work page and the Appearance settings

The reader is server-rendered and works without JavaScript. `settings.js` switches themes in place and adds a few keys. It is checked by hand (see the end of this document).

## The work page

`/works/<id>` shows chapter 1. `/works/<id>/<n>` shows chapter `n`, counted from 1. A number that is out of range is a 404. The chapters come from the database, so the original file is not opened. A work whose file has gone stays readable until the next `index` removes it.

Top to bottom:

1. Title and author.
2. Short facts (Published, Updated, words, chapters, and language, joined by " · "), the tags, and links to the original file and to AO3. Authors, fandoms, relationships, and characters link to their pages. Every chapter shows them.
3. For a work with two or more chapters: the list of chapters (see below).
4. On the first chapter only: the work's Summary, then its Notes. They, and the End Notes, are a little narrower than the text, and centered.
5. The chapter: its title (only when the work has two or more chapters), then its text, unchanged.
6. The work's End Notes, on the last chapter only.
7. For a work with two or more chapters: Previous and Next.

The page is marked as English (`lang="en"`) only for a work in English. AO3 marks every download as English, so for any other work the page has no language, and the browser detects it from the text. Its translator then offers to translate the work.

Reading is one chapter per page, as on AO3. An "Entire work" option is planned and is not part of this version.

### Chapter links

A work with one chapter has none. Otherwise the top has a closed "Chapters (N)" list of every chapter title, to pick a chapter by name, and the bottom has Previous and Next, for when a chapter is finished. The list is a `<details>` element, so it needs no script, and the chapter on screen is in bold. The first chapter has no Previous, and the last has no Next. The links carry `rel="prev"` and `rel="next"`, so ← and → follow them the same way they follow the pager.

A chapter with no title is called "Chapter N", in the list and above its text.

## Appearance

A panel in the header, opened with `Aa`, lists the themes: Paper (the default), White, Sepia, AO3, and Night. The one in use is marked. Picking one saves its name as `theme` in `config.toml`, so it is the same in every browser and after a change of port. It covers every page.

A theme is a set of named values (see `src/theme.rs`): the page's colors (background, surface, text, muted text, border, and accent), the header's colors (background, text, links, and border), the width of the text, and the line height. Every built-in theme has a width of 52.5 rem (about 105 characters per line) and a line height of 1.5, as on AO3. Buttons and inputs keep their own line height.

Every page links `/theme.css`, which the server builds from the theme in use, as CSS variables. `style.css` does the rest. A stylesheet is loaded before the page is drawn, so the theme does not flash, even with the script off. Without the script, picking a theme posts the form and the page comes back. With it, the theme switches in place and the panel stays open.

There is no text size: text is 1rem, and the zoom of the browser changes it for the whole page.

## Other keys

- `/` focuses Search, unless a field has the focus.
- ← and → follow the previous and next link of the pager or of the chapter links.
- On Manage, the Index button says Indexing… while the request runs.

## Checking the script by hand

`cargo test` does not run the script. Before a release, open a work with several chapters and the shelf with more than one page.

1. Each theme changes the page, including the header and the shelf, and the panel marks it. Another page and a reload keep it. The theme does not flash on load. With the script off, picking a theme comes back to the same page in that theme.
2. `/` focuses Search on the shelf, tag lists, and tag pages. It does nothing while a field has the focus.
3. ← and → turn the pager on the shelf, and the chapters on a work.
4. The chapter list opens and closes with the script off, and each link goes to its chapter.
5. The first chapter has no Previous, the last has no Next, and a one-chapter work has no links.
6. The Index button on Manage is disabled and says Indexing… until the page comes back.
7. A work that is not in English: the browser's translator (Firefox and Chrome) offers to translate it from its language.
