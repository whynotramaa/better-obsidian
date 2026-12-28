# Mike design system

Read this before any screen work. Pictures are in `design/system/`. The values below match `design/system/source/ds.py`.

## Rules

- A grey frame holds one rounded panel. The note goes in the panel.
- A status pill is as wide as its text, 28 high, corner 9, with 600 weight text. Each kind of status has its own solid icon (`pill-*`) and colour. The icon is vivid and the text is a deeper shade of it. In a column, pills line up on the left.
- Tool icons on boards and drawings (`tool-*`) are 20 px outlines in the text colour, line weight 1.9, no second tone.
- Color marks what the user picked, a status, progress, or a page icon. Nothing else gets color.
- No shadows anywhere. Borders are 1 px.
- Menus and messages have a thin `strong` border. Dialogs and the find box also sit in a 5 px `frame` band with a dotted `icon` edge.
- Three row states: open is a raised row with a border, hover is a grey row, and the selected row in a menu or list is a `sel` fill with a thin `strong` border. Text and icons keep their own colors. Never fill a selected row with the accent.
- Backlinks sit at the end of the note. The outline is a set of small lines at the right edge that opens on hover.
- Tabs show only when more than one note is open.

## Sidebar

- No logo or mark anywhere. The vault name stands alone at the top. The older pictures in `design/` still show one, so ignore it there.
- Dividers between rows use the line colour at 45% opacity, in the full sidebar and in the strip.

- Main places are 44 high with 15 px text and a 20 px icon. A thin line sits between them and runs to the panel edge.
- Counts say what they count, such as "5 due". Only new items are orange.
- The open folder is a raised pill, corner 12, with a chevron on the left and a round add button on the right.
- Notes in a folder are 36 high, secondary text, with a 20 px color icon that lines up with the folder names above.
- The open note is bold and shows a drag handle. It has no fill of its own.
- Collapsed, the sidebar is a 56 px strip of icons with no text. Buttons are 40 px, corner 12. Names show on hover. A folder opens a menu of its contents beside the strip. The strip hides only in focus mode and in windows under 720 px.

## Code and diagrams

- A code block is a `sunk` box, corner 14, with a 46 px header. The header holds the icon, the language, and a **Copy** button at the right.
- **Copy** is a small `raise` button with a thin border. After a press it shows a green check and "Copied".
- A diagram sits on the panel with a thin border instead of a fill. Its header adds the **Diagram** and **Code** switch and a full size button.
- Diagram boxes use `float` with a `strong` border. Decisions use the violet label colors.

## Color

Light looks like off-white paper with only a trace of warmth, never yellow. Dark is a soft grey, never black.

| Token | Light | Dark | Use |
|---|---|---|---|
| frame | #eeedeb | #222326 | Window and sidebar |
| panel | #fbfaf9 | #2b2c30 | Note, cards |
| sunk | #f4f3f1 | #36383d | Fields, code, property groups |
| hover | #e4e2df | #3a3c42 | Row under the pointer |
| sel | #f1f0ed | #3d3f46 | Selected row in a menu or list |
| raise | #ffffff | #43454c | Open row, selected segment |
| float | #ffffff | #323338 | Menus and dialogs |
| line | #e5e4e1 | #45474e | Borders |
| strong | #cccac6 | #5b5d63 | Switch off, quote bar |
| glyph | #45433f | #d3d4da | Icons without a color |
| text | #232221 | #ececef | Text |
| mut | #5a5956 | #b7b9bf | Secondary text |
| faint | #666460 | #afb1b8 | Hints and counts |
| icon | #7a7874 | #b0b2b9 | Checkbox borders, dotted edges, link underlines |
| accent | #232221 | #ececef | Links, main button, focus |
| on accent | #ffffff | #1b1c1f | Text on accent |
| tick | #e0601c | #ff9460 | Progress, green when complete |
| dot | #e0246f | #ff6fac | Current point on a timeline |
| mark | #f7e6ae | #66581f | Search match |

Accent choices: ink (default), violet, pink, orange, green, blue. Links are underlined in every accent. Label colors: grey, amber, orange, red, pink, violet, blue, green. Their values are in `LAB` in the source file.

## Type

Defaults: Matter for interface, headings and notes, Geist Mono for code. Matter is a paid font, so the app reads it from the computer and does not include it. Where Matter is missing, the app uses Schibsted Grotesk.

The font menu lists fonts from the computer first. These serifs were picked from the owner's collection:

- For whole notes: Season Mix (halfway between serif and sans, no real italic), Apple Garamond, P052, Berylium, C059.
- For titles only, because each has one style: Behind The Nineties, Editorial Today, Goudy Bookletter 1911, Libertinage.

The app reads them from the computer. Do not add their files to the app without checking each license.

Users can change all four separately. Built-in fonts are in `assets/fonts` under the Open Font License.

| Style | Size / line | Weight | Tracking |
|---|---|---|---|
| Note title | 36 / 42 | 600 | -0.025em |
| Heading 1 | 26 / 34 | 600 | -0.018em |
| Heading 2 | 22 / 30 | 600 | -0.012em |
| Heading 3 | 18 / 26 | 600 | 0 |
| Note text | 17 / 28 | 400 | 0 |
| Interface | 14 / 20 | 500 | 0 |
| Small | 13 / 18 | 400 | 0 |

## Shape and size

- Corners: check 6, row and button 10, card and menu 14, panel 16.
- An inner corner equals the outer corner minus the padding between them.
- Heights: row 34, button 36, field 38, top bar 52.
- A menu is as wide as its longest label, from 120 to 300 px. Never a fixed width.
- Sidebar is 272 wide. Note text is 700 wide by default.

## Icons

Drawn for Mike, in `assets/icons`. The shapes and colors come from `design/system/source/icons.py`.

- Each icon is a pale rounded shape with a strong shape on top. Corners and line ends are always round.
- The two tones must be easy to tell apart. The pale tone is 32% of the color over the panel in light mode, and 40% in dark mode.
- Places, folders, files, blocks and notes have a color. Actions and controls are near-black, with a pale grey second tone.
- One icon has one meaning. Never use it for a second one. A new action needs a new drawing.
- Folders use the `f-` icons. Each folder gets its own emblem and color, picked from its name, and the user can change it.
- A note without an icon gets one of the `p-` icons, never the same as another note in its folder.
- Lists of plain values, such as languages, have no icon.
- Never use a sparkles icon.
- The user can change the icon and color of any note. Icons whose name starts with `p-` are for notes and folders.
- Sizes: 20 in the sidebar, 18 in menus, 16 in small labels.

| Color | Light | Dark |
|---|---|---|
| blue | #3a7bdb | #7ab0ff |
| violet | #7a59e0 | #ad97ff |
| pink | #d9478d | #ff8ac0 |
| red | #dc4a4a | #ff8c8c |
| orange | #e06a2c | #ffa273 |
| amber | #c4830c | #f3c05a |
| green | #2a9a61 | #6ad39c |
| teal | #148f93 | #58d0cc |
| grey | #6f6d68 | #b9bbc2 |

| Icon | Color |
|---|---|
| inbox | blue |
| today | orange |
| tasks | green |
| graph | violet |
| find | none |
| star | amber |
| star-off | none |
| trash | none |
| settings | none |
| note | blue |
| folder | blue |
| folder-open | blue |
| moveto | none |
| newnote | blue |
| fontfile | violet |
| file | red |
| import | none |
| export | none |
| rename | none |
| duplicate | none |
| copy | none |
| diagram | violet |
| ascii | grey |
| expand | none |
| link | blue |
| globe | teal |
| attach | none |
| canvas | teal |
| drawing | orange |
| pointer | none |
| shape-rect | none |
| shape-oval | none |
| shape-diamond | none |
| shape-arrow | none |
| shape-line | none |
| pen | orange |
| text-tool | none |
| card-add | blue |
| note-add | green |
| web-add | teal |
| group | violet |
| palette | pink |
| bin | red |
| zoom-out | none |
| zoom-in | none |
| fit | none |
| calendar | red |
| weekly | orange |
| cards | pink |
| slides | amber |
| export-html | teal |
| date | red |
| status | violet |
| tags | green |
| people | blue |
| person | none |
| shelf | none |
| heading | violet |
| toggle | orange |
| database | violet |
| table | green |
| board | blue |
| gallery | violet |
| columns | pink |
| image | teal |
| audio | orange |
| video | pink |
| code | teal |
| callout | blue |
| warning | amber |
| deadline | red |
| history | none |
| reminder | orange |
| sync | none |
| lock | none |
| comment | none |
| preview | none |
| plugin | none |
| template | violet |
| chart | violet |
| todo | grey |
| doing | amber |
| done | green |
| blocked | red |
| sidebar | none |
| back | none |
| forward | none |
| down | none |
| right | none |
| close | none |
| add | none |
| check | none |
| more | none |
| drag | none |
| filter | none |
| sort | none |
| p-house | green |
| p-budget | amber |
| p-van | blue |
| p-call | teal |
| p-quotes | orange |
| p-library | violet |
| p-shelves | violet |
| p-dal | pink |
| p-daily | teal |
| p-recipes | red |
| p-mountain | violet |
| p-systems | blue |
| p-design | orange |
| p-piranesi | pink |
| p-pattern | red |
| p-flag | red |
| p-desk | pink |
| p-quotebook | orange |
| p-film | teal |
| f-attach | teal |
| f-daily | orange |
| f-people | violet |
| f-projects | blue |
| f-reading | pink |
| f-recipes | red |
| f-templates | amber |
| f-archive | grey |
| f-work | blue |
| f-ideas | amber |
| f-money | green |
| f-travel | teal |
| f-health | red |
| f-home | green |
| f-music | pink |
| f-code | violet |
| f-school | orange |
| f-paper | grey |
| f-journal | orange |
| f-photos | teal |
| f-one | violet |
| f-two | teal |
| f-three | pink |
| f-four | amber |
| f-five | green |
| f-six | red |
| f-seven | blue |
| f-eight | orange |
| bold | none |
| italic | none |
| strike | none |
| highlight | amber |
| inline-code | teal |
| source | none |
| h1 | violet |
| h2 | violet |
| h3 | violet |
| bullets | orange |
| numbers | blue |
| quote | teal |
| divider | grey |
| math | pink |
| search | blue |
| find-in | none |
| next-match | none |
| results | blue |
| copy-md | none |
| copy-rich | none |
| copy-plain | none |
| copy-link | none |
| reopen | none |
| undo | none |
| close-others | none |
| remove | none |
| pin | none |
| save | none |
| merge | none |
| split-note | none |
| open-tab | none |
| window | none |
| beside | none |
| random | pink |
| typewriter | none |
| focus | none |
| theme | none |
| reveal | none |
| line-up | none |
| line-down | none |
| commands | none |
| newfolder | none |
| next-tab | none |
| prev-tab | none |
| tick | green |
| unlock | none |
| webcard | teal |
| toc | amber |
| fold | none |
| props | none |
| other | none |
| sort-name | none |
| sort-edited | none |
| sort-created | none |
| sort-hand | none |
| vault | violet |
| text | none |
| minus | none |
| swap-icon | none |
| to-trash | none |
| web-link | none |
| edit-value | none |
| p-leaf | green |
| p-music | pink |
| p-cart | orange |
| p-key | amber |
| p-gift | red |
| p-plane | blue |
| p-heart | pink |
| p-bulb | amber |
| p-briefcase | teal |
| p-paw | orange |
| p-umbrella | violet |
| p-anchor | blue |
| p-camera | violet |
| p-ticket | pink |
| p-clock | teal |
| p-wave | blue |
