# Design

Each account is a line of a metro map, each mail a station on it. That sign is the
only decoration; everything else stays quiet so that a long list is sorted quickly.

- **Colour.** Only the tokens of `app/themes/*.css`. `bg` holds the list and the mail, `bg2` what surrounds them, `bg3` the line of the cursor. `accent` fills the main button and the selection. The six colours of `account::LINES` belong to the accounts and mean nothing else in the list.
- **Stations.** Filled: unread. Hollow: read. Wide: a conversation. Small: a mail inside one. An account is a ring of the same colour wherever it is named.
- **Type.** Overpass for the interface, JetBrains Mono for the text being written. Three weights: 400, 700, 800 (titles, unread mails). One size for titles of the list, one larger for the subject read.
- **Shape.** Fields and buttons 8px, cards 10–12px, filters as pills. No shadow but on what floats.
- **Icons.** Drawn in `ui/src/icons.rs`, one stroke of 1.9. Never a character nor an emoji. An icon alone has an `aria-label` and a title with its shortcut.
- **Motion.** 150 ms on hover; the ring of an account turns while it is synchronised. Nothing moves with `prefers-reduced-motion`.
- **Two columns.** The list takes the whole width, one line for each mail, and the mail takes its place.
- **Selected mails.** Their stations become ticked boxes in the colour of their line; a bar of actions takes the place of the account buttons.
- **Cursor.** Its line keeps a thin ring whatever has the keyboard, brighter when the list has it.
- **Failed account.** A red sign beside its name until it is synchronised again (`!` in the terminal).
- **Tags.** Neutral chips (`bg3`, `border`) until the user gives one a colour, which then surrounds its name everywhere, the folders included (`[name]` in the terminal). In the list asking where a new one goes, “On its own” is in `yellow`: it is not a tag. A line of the list names one of them (three over the whole width) then `+2`; a narrow list only says how many, then only that there are some. Over six accounts, whose colours come back, mixed lists name the account too.
- **Terminal.** The same map with characters: `●` `○` `✓` `│`, in the terminal's own colours.

The heights of the lines are in `ui/src/mails.rs`, in proportion to the size of the text; the looks in `ui/css/mails.css`.
