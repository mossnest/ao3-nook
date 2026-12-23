# Reader: the work page and the Appearance settings

The reader is server-rendered and works without JavaScript. `settings.js` switches themes in place, previews the theme being edited, and adds a few keys. It is checked by hand (see the end of this document).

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

### Where you stopped

The script remembers, for each work, the chapter you were reading and how far into its text, in the browser's `localStorage`. The key is the AO3 work ID, so `reset` and a moved file do not lose it. Nothing is sent to the server, so another browser has its own places.

- Opening that chapter again scrolls back to the same place. A reload, Back, or a link to an anchor keeps the browser's own scroll.
- Opening the first chapter of a work you left further on adds a "Continue from …" link at the top, to that chapter.
- The place is saved only once you scroll into the text, so a look at the first chapter's header and summary keeps the place further on.

## Appearance

A panel in the header, opened with `Aa`, lists the themes: the built-in ones, Snow (the default), AO3, Moss, Paper, Sepia, Night, and Nest, then your own. The one in use is marked. Picking one saves its name as `theme` in `config.toml`, so it is the same in every browser and after a change of port. "Edit themes" opens the Themes page.

A theme is a set of named values (see `src/theme.rs`):

- Colors, for every page: the page's background, surface, text, muted text, border, and accent, and the header's background, text, links, and border.
- The text of a work (the chapter, the Summary, and the Notes): its size (a percent of the page's text), its font, its width, its line height, the space between paragraphs, the indent of a paragraph's first line, and whether it is justified. The rest of the page keeps the app's own text.

Every built-in theme reads like AO3: text at 100%, the sans font, a width of 52.5 rem (about 105 characters per line), a line height of 1.5, a line of space between paragraphs, no indent, and no justifying. The font is sans, serif, mono, or the name of a font on this computer. The zoom of the browser still changes the whole page.

Every page links `/theme.css`, which the server builds from the theme in use, as CSS variables. `style.css` does the rest. A stylesheet is loaded before the page is drawn, so the theme does not flash, even with the script off. Without the script, picking a theme posts the form and the page comes back. With it, the theme switches in place and the panel stays open.

### The Themes page

`/themes`, on this computer only, lists every theme. Each can be used or duplicated. The built-in ones cannot be changed: duplicate one to start your own. Your own themes can also be edited and deleted. Deleting the theme in use goes back to Snow.

The editor has a field for each value, and a preview of a page header and a chapter beside it. With the script, the preview follows the fields as you type. Without it, the preview shows the saved theme. Renaming is the name field. A name is unique, ignoring case, and at most 40 characters. A value that is out of range comes back with the problem, as typed.

Your themes are saved as `[[themes]]` in `config.toml`. A theme edited there by hand that has a mistake, or a name already in use, is left out, and the Themes page says why.

### Copy and paste

To share a theme or keep it, "Copy as TOML" in the editor shows the saved theme as a `[[themes]]` table, the same as in `config.toml`. The script selects it all when it gets the focus.

"Paste a theme" on the Themes page adds the themes in pasted TOML, one `[[themes]]` table each. A missing value is Snow's, and a name that is taken gets " copy". If anything in the text is wrong, nothing is added: the text comes back with the problem. The first theme added opens in the editor.

## Other keys

- `/` focuses Search, unless a field has the focus.
- ← and → follow the previous and next link of the pager or of the chapter links.
- On Manage, the Index button says Indexing… while the request runs.

## Checking the script by hand

`cargo test` does not run the script. Before a release, open a work with several chapters and the library with more than one page.

1. Each theme changes the page, including the header and the library, and the panel marks it. Another page and a reload keep it. The theme does not flash on load. With the script off, picking a theme comes back to the same page in that theme.
2. In the theme editor, each field changes the preview as you type, and a saved theme looks the same on a work. Clicking in "Copy as TOML" selects it all.
3. `/` focuses Search in the library, tag lists, and tag pages. It does nothing while a field has the focus.
4. ← and → turn the pager in the library, and the chapters on a work.
5. The chapter list opens and closes with the script off, and each link goes to its chapter.
6. The first chapter has no Previous, the last has no Next, and a one-chapter work has no links.
7. The Index button on Manage is disabled and says Indexing… until the page comes back.
8. A work that is not in English: the browser's translator (Firefox and Chrome) offers to translate it from its language.
9. Scroll partway into a chapter, open the library, then the same chapter again: it comes back to the same place. Open the work from the library: its first chapter links to "Continue from" that chapter. A reload keeps the browser's own scroll.
