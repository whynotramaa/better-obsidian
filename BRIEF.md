# Mike brief

Mike is a desktop notes app that opens an Obsidian vault and keeps every note as a plain Markdown file. It covers almost everything Obsidian and Notion do, in one executable file.

- `FEATURES.md` lists every feature. The numbers below point to it.
- `DESIGN.md` sets the look. The pictures are in `design/system/`.

The app is in `src/`. This file describes what it should do; the ticks in `FEATURES.md` show what has been seen working.

## The basics must work without setup

Copying code, drawing a diagram, and opening a note where you left it are basics. Each one works on first launch, with no plugin and no setting to turn on.

## Code, ASCII drawings and Mermaid

See `design/system/14-code-and-diagrams.png`.

### Copy button

- Every code block, ASCII drawing, and Mermaid diagram has a **Copy** button at the top right (52).
- The button copies the exact source text, without the ``` lines.
- The button says **Copied** for two seconds after you press it.
- The button is always visible in writing view and reading view, and the keyboard can reach it.

### ASCII drawings

- An ASCII drawing uses the code font and never wraps (53). A wide drawing scrolls sideways.
- Mike does not change spaces, tabs, or line breaks when you paste.
- When pasted text looks like a drawing, Mike puts it in a block marked `ascii`. One undo turns it back into plain text.

### Mermaid

- When you paste Mermaid code, the diagram appears in its place (59). The code can come with or without the ``` lines.
- The file keeps the code in a `mermaid` block, so the note still works in Obsidian.
- The **Diagram** and **Code** switch shows one or the other. While you edit the code, the diagram updates (58).
- When the code has a mistake, Mike shows the code and a short message (60). It never shows an empty space or removes your text.
- You can open the diagram full size, copy it as a picture, or save it as SVG (61).
- Diagrams use the app's font and colors, in light and dark mode.
- Diagrams draw on your computer and work offline.

Rune includes a Mermaid engine, `rune-mermaid`, that draws 17 diagram types. To use it, add `"mermaid"` to the `rune-kit` features in `Cargo.toml`. The engine does not draw every Mermaid type. For example, it rejects `kanban`. For those types, Mike shows the code and says the type is not supported yet.

## Basics people keep asking for

These six are popular requests on the Obsidian forum that `FEATURES.md` did not cover before. The votes are the likes on the first post, read on 28 December 2026.

| Feature | What Mike does | Obsidian forum |
|---|---|---|
| Titles instead of file names (8) | Show the `title` property, or the first heading, instead of the file name. The file keeps its name. | [390 votes](https://forum.obsidian.md/t/687) |
| Same tab or new tab (86) | Add one setting for the default. Ctrl+click always does the other one. | [291 votes](https://forum.obsidian.md/t/7347) |
| Default template (135) | Pick one template for every new note. A folder can have its own. | [204 votes](https://forum.obsidian.md/t/10332) |
| Checkboxes in tables (56) | A `[ ]` in a table cell is a checkbox you can click. | [180 votes](https://forum.obsidian.md/t/554) |
| Heading links stay correct (7) | When you rename a heading, Mike updates every link to it. | [136 votes](https://forum.obsidian.md/t/25412) |
| Notes reopen where you left off (114) | Each note opens at the scroll and cursor position you left. | [95 votes](https://forum.obsidian.md/t/962) |

## Hover cards and link previews

- When you rest the pointer on a note link for 0.3 seconds, a card shows that note (92). The card scrolls, and a click opens the note.
- A web link shows a card with the page title, a short text, and a picture (93).
- A footnote shows its text, and a tag shows the notes that use it (94).
- The keyboard can open the same card with Ctrl+K on a link.
- Mike asks the website for a preview only when you rest on the link or make a card. A setting turns off all web previews.
