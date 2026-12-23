# Web: routes, the library, Manage, and safety

`serve` starts a small web server at `http://127.0.0.1:7600`. The reader and its script are in [reader.md](reader.md).

## Routes

```text
GET  /?q=&sort=&dir=&page=1
GET  /random
GET  /works/<id>  /works/<id>/<n>          chapter 1, or chapter n
GET  /raw/<id>                             the original file
GET  /authors  /author/<id>
GET  /fandoms  /fandom/<id>  /relationships  /relationship/<id>
GET  /characters  /character/<id>  /tags  /tag/<id>
GET  /manage                               this computer only
POST /manage/add  /manage/remove  /manage/index  /manage/port   this computer only
POST /theme                                save the theme in use, this computer only
GET  /theme.css                            the theme in use, as CSS variables
GET  /themes?edit=<name>                   the themes and the editor, this computer only
POST /themes/duplicate  /themes/save?original=<name>  /themes/delete  /themes/paste   this computer only
GET  /static/style.css  settings.js
```

## The library

`/` is the whole library: one form with search, sort, and direction, applied with a button, and a paginated list of works. An empty `q` shows everything.

- Work lists: `sort=title|recent|updated|words`, `dir=asc|desc`. Default: updated, descending. `recent` means most recently added to the library. `updated` means last updated on AO3.
- Tag lists (authors, fandoms, relationships, characters, tags): filter by name (`q`), `sort=name|count`, `dir=asc|desc`. Default: most works first.
- Tag pages (`/fandom/<id>` and the rest) are the same work list, limited to that tag, with the same search and sort controls.
- Search takes terms inspired by AO3's search tips, all of which must match. "Search tips" after the work count lists them with examples:
  - A word matches if it is in the title, author, summary, or any tag. `"slow build"` is a phrase. A `-` in front of any term leaves out what matches.
  - `title:`, `summary:`, and `author:` (or `creators:`) look in one place. `fandom:`, `relationship:`, `character:`, `warning:`, and `tag:` (additional tags) match tags of that kind that contain the text. Quote text with spaces: `tag:"hurt/comfort"`.
  - `warning:none` is "No Archive Warnings Apply". `category:ff|fm|mm|gen|multi|other`. `rating:g|t|m|e|notrated`, also spelled out. `complete:1|0`, also `yes|no` and `true|false`.
  - `words:` and `chapters:` take `>N`, `<N`, `N-M`, or `N`, and commas in numbers. `words>N` works without the colon, as on AO3.
  - A field that is not one of these, or a value that does not fit, is searched as plain text.
  - Text matches are partial and case-insensitive for ASCII only, with no fuzzy matching. `%` and `_` match themselves.
- Each work in a list is a small card, to help you remember it: the title and author, a little larger than the rest, with the last update (the publish date if it was never updated) at the top right; its fandoms on their own line; its relationships, characters, and additional tags; the summary, cut to two lines; and the words and chapters at the bottom right. The authors, fandoms, relationships, characters, and additional tags link to their pages. The language is on the work page.
- Each card has four symbols, in AO3's places and colors: the rating (G, T, M, E) and the warnings (! for warnings, ? when the author chose not to warn) on the left, the category (♀ for F/F, ♂ for M/M, ⚥ for F/M, ◯ for Gen, four colors for Multi, * for Other) and whether it is complete (✓, or … for a work in progress) on the right. A symbol with nothing to show is empty. Each says what it means on hover and to a screen reader. They are drawn with CSS, not AO3's images, and keep their colors in every theme. As on AO3, the title, author, and fandoms sit beside the symbols, and the tags, summary, words, and chapters run under both.
- A tag page is headed with its kind, such as `Author: name` or `Fandom: name`.
- **20 works per page** in the library and on tag pages. **100 names per page** on the tag lists. Each list shows its total. The pager links the first and last pages and the ones around the current page, with a "go to page" box that keeps the filters. `page=1` is left out of URLs.
- `/` focuses the search box. It is not focused when the page opens, so ← and → follow the pager right away.
- `/random` redirects to a random work.

## Manage

`/manage` lists the library folders, adds and removes them, and runs `index`. It also sets the port, shows the paths and counts from `stat`, and has an About section with the version, a link to the source, and the license.

- The forms post and then redirect back. A path has to be absolute, and the folder has to exist.
- Port saves to `config.toml`. It takes effect when the server restarts.
- Removing a folder leaves its works in the library until the next index, and leaves the files where they are. With no folders, Index clears the library.
- While an index runs, the button says Indexing…. If it fails, such as for a listed folder that is gone, the reason is shown and nothing changes. An empty library links here.
- Clearing the database stays `ao3-nook reset`, after stopping the server.

## `/raw/<id>`

The original file, unchanged. HTML is sent with `Content-Security-Policy: sandbox`, so scripts in it cannot run as part of the app. An EPUB is sent as a download (`application/epub+zip`, named `work-<id>.epub`), and the work page's link says "Original file (EPUB)". If the file is gone, the answer is 404. Reading a work does not need the file.

## Safety

The files are your own, but their contents are untrusted. The server also assumes that any web page open in your browser may try to talk to it.

- Pages are built with `maud`, which escapes text. Titles, tags, and other text from the files always go through it, never glued into HTML by hand.
- Chapter HTML is stored and shown unchanged. The policy below is what stops it from running anything.
- Every page is sent with `Content-Security-Policy: script-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-src 'none'`. So the app's own script is a separate file, never inline. (`form-action 'self'` and not `'none'`, because the app's own forms need it.)
- **This computer only.** Manage, the Themes page, and saving the theme answer only a client on this computer. A form posted from another site is refused: the `Origin` must match the `Host`, and `Sec-Fetch-Site` must say same origin.
- **Host names.** A page on another site can make its own name point to `127.0.0.1` (DNS rebinding) and then read the library as if it were that site. Its requests still carry its own name in `Host`. A request whose `Host` is not `localhost`, `127.0.0.1`, or `[::1]` is refused. A request with no `Host` comes from a program, not a browser, and is let through.
- `serve` listens on `127.0.0.1` only. There is no option to change it and no login. From another computer, forward the port: `ssh -L 7600:127.0.0.1:7600 user@this-computer`, then open `http://127.0.0.1:7600` there. The tunnel arrives as this computer, so it can also open Manage.
- A reverse proxy on this computer looks like this computer to the server. Do not put one in front of it unless Manage is meant to be reachable through it.
