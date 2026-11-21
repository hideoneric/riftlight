# UI reference

This document describes the layout Riftlight's gpui UI follows. It matches the
structure of the Blitz League app (the blitz.gg League pages and the official
desktop and overlay images) in layout terms only: region sizes, element order,
density, states and interaction. Colors follow the blitz.gg default dark
theme by the project owner's choice (see
[Riftlight styling](#riftlight-styling)). It does not copy Blitz's logo,
wordmark, illustrations, icons or marketing copy.

The reference screenshots are not in the repo. They contain Blitz branding and
stay out of version control.

## How to read the measurements

- The website screenshots were taken at a 1600x1000 viewport, so their pixel
  values are real CSS pixels. Measurements from them are given as "web px".
- The official desktop images are 1344x756 marketing renders of the app inside
  a frame. Their absolute sizes are unknown, so this document gives them as
  proportions.
- Riftlight targets a 1600x1000 window. Where Riftlight's frame differs from the
  website (sidebar instead of three header bars, no ad rail), the section says
  so and gives the Riftlight value.
- Element sizes (icons, row heights, font sizes) carry over 1:1 from web px.
  Column widths are given as fixed or flex so they adapt to Riftlight's wider
  content area.
- "Flex" below means gpui `flex()` children. "Fixed" means a fixed `w()`.

## Global type scale

The font is Inter, falling back to the system UI font. Blitz uses one family
with weight and size doing all the hierarchy work. Riftlight uses these steps:

| Step | Size / weight | Used for |
| --- | --- | --- |
| `display` | 36px bold | Gauge scores (Combat 91) |
| `title` | 22px semibold | Page titles, stat strip values, player name in a profile header |
| `heading` | 17px semibold | Match result word, card titles in match detail |
| `section` | 16px semibold | Card titles ("Runes", "Champion Performance"), table titles |
| `tab` | 15px medium | Tabs and sub-nav links |
| `body` | 14px regular or semibold | Names, cell values, dropdown labels |
| `meta` | 13px regular | Queue, duration, time ago, CS totals, secondary lines |
| `caption` | 12px regular | Stat strip labels, small champion names |
| `micro` | 11px semibold, uppercase, +0.04em tracking | Table headers, "GAMES" counts, "LAST WEEK" |

Two text treatments recur everywhere:

- A bright primary part next to a dimmer secondary part in one line. The page
  title shows the champion name in primary text and the rest ("Mid Build, Runes,
  Items...") in secondary text. A Riot ID shows the name in primary and `#tag`
  in secondary.
- Numbers use tabular figures so columns of percentages line up.

## Global spacing and shape

- Spacing steps: 4, 8, 12, 16, 24px. Cards sit 16 to 17px apart. Inner card
  padding is 16px (12px in dense tables, 20px in prose cards).
- Card radius is 10px. Chips, pills, inputs and segmented buttons use 6px.
  Champion portraits in lists use 6px; portraits in profile headers and team
  tables are circles.
- Borders are 1px in the border token. Cards have a surface fill and a 1px
  border, no shadow.
- Table rows are separated by a 1px divider, not zebra striping.
- Density is high: a 1000px tall window shows 8 to 10 table rows or 5 to 6
  match cards at once.

## Shared states

These apply on every screen unless a section overrides them.

- **Hover.** Rows, cells and list items lighten one step to the hover token.
  Icon buttons get the hover fill. The cursor becomes a pointer on anything
  clickable. Item, rune and spell icons show a tooltip with name and
  description after about 300ms.
- **Selected tab.** Text switches from secondary to primary and a short accent
  bar (24px wide, 3px tall, rounded) appears centered under the label, sitting
  on the tab row's 1px bottom divider.
- **Selected list row.** A 3px accent bar on the left edge plus a horizontal
  gradient tint of the accent at low opacity across the row.
- **Selected segmented button.** A raised fill (one step lighter than the
  group) on the active segment. Role icon groups use this.
- **Disabled.** Text drops to the hint token and the element ignores input.
  Blitz shows this for a queue tab whose mode is out of rotation.
- **Loading.** no reference found. The screenshots were taken after data
  loaded. Riftlight shows skeleton blocks at the final element sizes (gray
  rounded rects in the raised token, slow opacity pulse) so the layout does not
  jump when data arrives.
- **Empty.** no reference found. Riftlight shows a centered `meta`-size line in
  secondary text inside the card that would hold the data (for example "No
  ranked games this split"), and keeps the card's header and size.
- **Error.** no reference found. Same as empty, with the text in the loss
  token and a "Retry" ghost button under it.

## App shell: sidebar and top bar

### What the references show

The website stacks three header bars (web px): a 35px game switcher, a 53px
search row (search input 936x36 with a "Ctrl K" hint, buttons to the right),
and a 40px League sub-nav with Home, Champions, Tier List, queue pages and
Overlays. Content then runs in a 1055px column at x 105 with a 308px ad rail to
its right (gap 17px). The desktop app's own sidebar: no reference found.

### Riftlight shell at 1600x1000

Riftlight drops the game switcher and the ad rail and moves the sub-nav into a
sidebar.

```
row (1600 x 1000)
  sidebar      fixed 64px, full height
  column       flex 1 (1536px)
    top bar    fixed 48px
    content    flex 1 (952px), scrolls vertically
      page     max width 1280px, centered, 24px side padding
```

**Sidebar (64px).** Top to bottom:

1. Riftlight app mark, 32px, 16px from the top.
2. Nav items, each a 48x48 hit target with a 22px icon, 4px apart: Home,
   Champion Select, Champions, Live Game, Search.
3. Flexible spacer.
4. Settings, then the League client connection dot (8px, win token when
   connected, hint token when not) with a tooltip naming the state.

Nav item states: inactive icons in the label token. Hover fills a 40x40 rounded
square in the hover token. Selected uses primary text color for the icon plus a
3px accent bar on the sidebar's left edge, 24px tall, centered on the item.
Champion Select and Live Game show a small accent dot at the icon's top right
while that phase is active in the client. Each item has a tooltip with its
label, since the rail has no text.

**Top bar (48px).** Left to right, 12px gaps, vertically centered:

1. Back and forward icon buttons (32x32).
2. Search input, flex up to 640px, 36px tall, 6px radius, placeholder "Search
   Riot ID or champion", a "Ctrl K" key hint at its right end. Typing opens a
   dropdown under it with two groups (Champions, Players) of 40px rows.
   Ctrl K focuses it from anywhere.
3. Flexible spacer.
4. Patch label in `meta` secondary text ("Patch 26.23").
5. Window controls if Riftlight draws its own title bar. The whole bar except
   the controls is a drag region.

### Page header (shared by champion, profile and tier list pages)

Web px, inside the content column:

- Breadcrumb line, `caption` secondary, 16px above the title.
- Portrait 64px (rounded square for champions, circle for players) on the left,
  12px gap to the text block.
- Title line (`title`, two-tone as above), then a one-line description in
  `body` secondary, then "Data updated N minutes ago" in `meta`.
- A 36px circular copy-link icon button pinned to the right edge.
- Header block height about 95px. Tabs row starts 35px under it.

Champion headers add a tier badge (20px shield, tier color) overlapping the
bottom center of the portrait. Player headers add a level number under the
avatar.

## Home / profile

References: website profile overview, desktop profile overview image.
Riftlight's Home is the signed-in player's profile; Summoner Search opens the
same view for another player.

### Layout (web px, column 1055px)

```
column
  page header (avatar, name#tag, copy link)
  tabs row: Overview | Champion Pool | LP History        40px
  row, gap 17
    left column   fixed 308px (Riftlight: fixed 320px)
    right column  flex 1 (web 731px; Riftlight ~920px)
```

### Left column, top to bottom

1. **Ranked Solo card.** Title (`section`). Then a row: rank emblem 56px, then
   a column with tier name (`body` semibold in the rank tier text color) and LP
   right-aligned (`meta`), a 4px progress bar of LP toward the next division
   (tier fill color on a raised track), and a line with "50.3% WR" left and
   "2394W - 2362L" right in `meta` secondary. A 1px divider, then an LP History
   sub-section: label, a sparkline of the last ~15 LP values (dots joined by
   lines, tier color), and a centered `micro` "View full history" link.
   Card height about 265px.
2. **Other queues list card.** Rows 49px tall, 1px dividers: queue icon 20px,
   queue name (`body` secondary), rank text right-aligned in its tier text
   color, or "6W - 5L" in secondary for unranked modes, or "Unranked" in hint.
3. **Champion Performance card.** Title, then rows 50px: portrait 40px with a
   small role glyph, name (`body` semibold) over "2.4 KDA" (`caption`
   secondary); right-aligned "52.0% WR" (win token if 50% or higher, loss token
   below) over "1736W - 1600L" (`caption` secondary). Footer row 34px "Show
   More" with a chevron, which expands the list in place.
4. **Recently Played With card.** Same row shape: avatar 40px, Riot ID over
   "N Games", WR% (colored) over W-L.

The web version places an ad between cards 1 and 2. Riftlight has none.

### Right column

A vertical list of match cards (next section), 9px apart. More cards load when
the list scrolls within 400px of its end (show a row of 3 skeleton cards while
loading).

### Other tabs

Champion Pool and LP History: no reference found beyond the tab labels.
Riftlight builds Champion Pool as a sortable table (columns: champion, games,
WR, KDA, CS/min) in the table style from the tier list and counters sections,
and LP History as a full-width line chart card.

## Match history row (match card)

References: website profile (several cards, including an Arena card), desktop
profile image.

### Size

Web: 731px wide, 155px tall (cards with no badge row are about 140px), 10px
radius, 9px gap between cards. The card background is the surface color with a
diagonal tint toward the result color at low opacity, and a 1px border in the
result color at low opacity.

### Structure

```
row, padding 16, gap 16
  portrait column    fixed 52px
  main column        flex 1
    line 1           result, meta
    line 2           stat pairs, spells+runes, items
    line 3           badge pills
  players column     fixed 160px, two sub-columns of 5
```

### Elements in order

1. **Champion portrait.** 52px rounded square, 2px border in the result color.
2. **Line 1.** Result word ("Victory", "Defeat", or a placement like "1st" in
   Arena) in `heading` in the result color. Then, separated by 4px dots, queue
   name, duration (m:ss) and relative time, all `meta` secondary.
3. **Line 2,** 12px below line 1, items laid out in a row with 16px gaps:
   - Three stat pairs, each a `body` semibold value over a `meta` secondary
     detail: "8.7 KDA" over "10 / 3 / 16", "8.7 CS/Min." over "339 CS", "489
     GPM" over the gold or CS total. Arena swaps CS/min for DPM. The KDA value
     takes a quality color: gold token at 5.0 or higher, accent-cool at 3.0 to
     4.9, primary text below.
   - Summoner spells (two 22px icons stacked) next to runes (keystone 22px over
     secondary tree 18px).
   - Items in two rows of 4 (24px icons, 2px gap); the trinket is the eighth
     slot. Empty slots are raised-token squares.
4. **Line 3,** 12px below. Badge pills, 26px tall, 6px radius, 1px border:
   a 20px round icon then a `meta` semibold label ("MVP!", "First Blood",
   "3-Piece"). Show at most 3, then a "+N More" pill that expands the rest
   inline on click. Highlight badges (MVP, First Blood) use gold text and
   border; others use secondary text.
5. **Players.** Two columns (your team left, enemies right), 5 rows of 22px:
   champion icon 16px and the name truncated with an ellipsis at about 9
   characters, `caption` secondary. The profile owner's name is primary text.
   Each name is a link to that player's profile.

The desktop image replaces the players block with a 2-column grid of badge
icons (40px). Riftlight uses the website layout above because it carries more
information.

### States

- **Win, loss, remake.** Tint and portrait border use win, loss, or the hint
  token for a remake.
- **MVP win.** The website tints an MVP win gold instead of the win color, and
  the result word turns gold. Riftlight keeps this: gold token tint when the
  player is MVP of a won game.
- **Hover.** The tint gets stronger by one step and the border becomes fully
  opaque.
- **Click.** Opens match detail (below). Clicking a player name or a badge
  "+N More" pill does not open the match.

## Match detail (post-match)

References: website match detail, desktop post-match coaching image. This is the
closest equivalent of the end-of-game screen.

### Layout (web px)

```
column, gap 16
  header row        portrait 68 circle-ish, result + meta, badge pills right, copy link
  compare row       centered: "vs" [Rank dropdown] <champion name>, 1px lines either side
  row, gap 17       three equal cards, 415px tall
    Combat gauge card
    Farming gauge card
    Rune and item effects card (scrolls inside)
  tabs card
    tabs: Overview | Stats | Timeline | Graphs | Win Probability, bans at the right
    blue team table
    red team table
```

### Gauge card

Top to bottom, centered: a `micro` archetype label ("BURST"), a 270-degree arc
gauge 130px across with a 10px stroke filled to the score, the score inside it
in `display`, the category name ("Combat") in `title`, a rating word
("Excellent", "Fair") in `body` secondary. Then three metric rows left-aligned:
label left, value right (`body`), and a 6px bar under them filled to the
percentile against the selected rank. Bar color goes from loss (low) to the
neutral token (middle) to win (high).

The desktop coaching image puts one gauge card on the left (about 30% of the
width) and on the right a headline insight sentence (`title`, numbers in the
gold token) above a CS-per-minute line chart: your line against the rank
average line, with the late-game gap filled with red diagonal hatching. Two
toggles under the gauge (Combat, Farming) switch the whole view. Riftlight's
post-match view uses this desktop layout when only one match is open, and the
three-card web layout in the match detail page.

### Effects card

A scrolling list of rune and item contributions: icon 28px and name in the rune
tree color, then a label left and value right ("Damage", "5.1% of total
2,886"). A `micro` "Scroll for more" hint pinned at the bottom fades the last
row.

### Team table

- Header row 34px: team name in the side color (blue or red token) `body`
  semibold, team K / D / A totals, objective counts with small icons (towers,
  inhibitors, barons, dragons, heralds), total gold, total damage.
- Player rows 47px, columns in order: champion 30px circle with a level badge
  at its bottom left; spells and runes as a 2x2 block of 16px icons; name
  (`body` semibold, gold token for the profile owner); placement pill 40x20
  ("MVP" gold, "SVP" blue, "3rd" to "10th" neutral raised fill); rank emblem
  16px over a short rank label ("G4", "E3"); eight item icons 22px; K / D / A
  (`body`) over the KDA ratio (`caption`, gold when 5 or higher); CS over KP%;
  damage number (`body` semibold) over a 70x4 bar scaled to the game's highest
  damage, in the side color.
- The owner's row has a faint gold tint.

## Champion select build panel

Reference: desktop in-game builds image (the website build card has the same
inner layout, so web px from it apply). Ban phase reference: desktop ban
suggestions image.

### Pick phase layout

```
column
  header row 48px
    left: segmented tabs [Suggestions | Builds]
    right: "Focus" toggle, dropdowns: queue, champion, role, "vs" matchup; patch label
  row, gap 24 (the build card, described below)
```

Header details: the segmented tabs are 36px tall with a 16px icon and a label.
Dropdowns are 36px tall, 6px radius, raised fill, label plus a caret; the
champion and matchup dropdowns show a 20px portrait. The "vs" text sits between
the role and matchup dropdowns. The patch label sits right-aligned above the
right column in `caption` hint.

### Build card (shared with the champion build page)

Web px: card 1055x630, padding 12px.

```
row
  build list      fixed 328px, own inner card
  runes           flex 1 (web ~430px), centered content
  spells + items  fixed 222px (Riftlight: 240px)
footer row under runes + items: Ability Max Order block and skill grid
```

**Build list (left).**

1. Segmented control, 32px tall, three options Best, Win Rate, Common, plus a
   32px square icon button for the high-elo filter at the right. Selected
   option uses a light fill with dark text.
2. Group label `body` semibold in the rank color with a rank icon ("Emerald+
   Builds"). Under it, build rows 50px: build name (`body` semibold) over
   "47,363 GAMES" (`micro` secondary), then keystone and two core item icons
   (26px) and a WR chip ("52%", raised fill, `caption`).
3. Group label for one-trick builds, then rows with avatar 36px (region tag
   overlaid at the bottom), Riot ID over rank text in the rank color.
4. Group label "Pro Builds", then rows 52px: avatar 36px with region tag, name
   (`body` semibold, gold token) over relative time (`micro` secondary), then
   keystone, two item icons, "vs", and the opponent's 22px portrait.
5. The list scrolls inside the card; the card does not grow.

**Runes (middle).**

1. "Runes" title centered, with an enable toggle next to it in the app.
2. Keystone variant chips in a row, each 108x60: keystone icon 28px, WR chip
   top right, "41,003 GAMES" `micro` under it. The selected chip has a raised
   fill; others are transparent until hover. Clicking a chip swaps the page.
3. Two tree columns side by side, 40px apart:
   - Primary tree: a row of five 16px tree icons (active one in its tree
     color), then the keystone row (3 icons, 48px, the chosen one lit and the
     others at 30% opacity), then three rows of 3 minor runes (44px circles,
     58px row pitch). Chosen runes have a 2px ring in the tree color.
   - Secondary tree: tree icon row, then three rows of 3 (44px), two chosen,
     then three rows of 3 stat shards (32px circles, 42px pitch), chosen ones
     with a gold ring.
   - In champion select, a 6px dot at the top right of each rune marks a rune
     that differs from the player's current client page.

**Spells and items (right).**

1. "Summoner Spells" (`section`) with an import toggle. Two rows 190x36, raised
   fill: two 26px spell icons, WR chip, "33,714 GAMES" `micro`.
2. "Items" (`section`) with an import toggle. Then four groups, each a `body`
   secondary label and a wrap of 32px icons with 3px gaps (6 per row):
   Starting Items, Build Order, Completed Items, Situational Items.

**Ability Max Order and skill grid (bottom).**

- Left block: "Ability Max Order" (`section`), a WR chip and "10,229 GAMES"
  `micro`, then three 36px ability icons with the key letter in the corner,
  joined by small chevrons. The icon border takes the letter's color.
- Right block: a grid with 19 columns. Column 0 is a 20px ability icon per
  row; header row shows levels 1 to 18 in `caption` secondary. Rows: Q, W, E,
  R. Cells 20x18 with a 2px gap (22px pitch), raised fill. The cell for the
  ability taken at that level shows the letter in `caption` bold in that
  ability's color (Q orange, W cyan, E blue, R yellow on Blitz; Riftlight
  colors in the styling section). Grid width is about 420px.

### Ban phase layout

```
column
  header row 75px: tabs [Ban Suggestions | Builds] with accent underline, "vs" and role dropdowns, two icon buttons
  row
    left   fixed ~33%: search input 48px, collapsible "Bans Tier List" list
    right  flex 1: "Your Favorite Bans" header with 4 portraits (64px) at the right, divider,
           "Meta ban suggestions" title + description, 3-column grid of suggestion cards
```

- Ban list rows 70px: portrait 52px, name `body` semibold over tier badge and
  "60,568 GAMES" `micro`, then "Game" label and WR in the win token at the
  right.
- Suggestion card: about 255x245, centered column: portrait 64px with a tier
  colored border and the tier number on a small badge at its bottom, name
  `title`, "#1 Suggestion" `body` (gold for #1, secondary otherwise), a
  full-width "Ban" button 36px tall in the raised fill.

### Interaction flow

1. Riftlight detects the champion select session and switches the sidebar
   selection to Champion Select (with the active dot).
2. During bans, the ban layout shows. Clicking "Ban" hovers that champion in
   the client.
3. After the player locks a champion, the panel switches to Builds, fills the
   champion and role dropdowns from the session, and selects the first build
   in the list.
4. With the import toggles on, Riftlight writes runes, spells and the item set
   to the client after each build change, and shows a toast "Runes imported".
5. Changing any dropdown or chip reloads the three columns; while loading,
   the columns show skeletons and the list keeps its scroll position.

## Champion build page

References: website Ahri mid and Thresh support build pages, both crops of the
build card.

### Vertical order (web px from the top of the content column)

| Block | y | Height | Notes |
| --- | --- | --- | --- |
| Page header | 145 | 95 | portrait with tier badge, title, description, updated line |
| Tabs | 260 | 38 | Build, ARAM, Arena, Pro Builds, One Tricks, Counters, Synergies, Abilities |
| Filter row | 318 | 36 | 20px under tabs |
| Stat strip | 375 | 82 | 21px under filters |
| Build card | 478 | 630 | as in champion select |
| Damage breakdown | 1130 | 88 | |
| Item tables tabs | 1240 | 40 | Item Performance, Item Builder, min pick rate toggle at right |
| Item performance table | 1295 | ~1080 | 18 rows |
| Build guide card | | ~220 | prose |
| Insights card | | ~470 | Key Insights, Strengths, Weaknesses |
| Similar champions card | | ~150 | 6 tiles |

### Header

As in the shared page header. Riftlight's title text is its own ("Ahri Mid
build, runes and items"); keep the two-tone treatment.

### Filter row

Left to right, 8px gaps, 36px tall:

1. Role segmented group: 5 buttons, 45x36 each, 18px role glyph. Selected
   segment raised.
2. Rank dropdown (rank icon, "Emerald+", caret), ~144px.
3. Region dropdown (globe icon, "World"), ~124px.
4. Matchup dropdown ("Select Matchup"), ~160px. The counters tab replaces this
   with a "Laning only" label and switch.
5. "Patch: 26.23" in `body` secondary.

### Stat strip

One card, 82px tall, split into 7 equal cells by 1px vertical dividers inset
16px top and bottom. Each cell centered: label in `caption` secondary, value in
`title` under it. Order: Tier (badge 28px instead of text), Win Rate, Win Rate
Change (signed, colored), Pick Rate, Ban Rate, Lane WR (colored win or loss),
Matches.

### Rune page, spells, items, skill order

Same as the build card in champion select. On the page, the import toggles are
replaced by nothing (the page has no client to import to unless one is
connected; Riftlight shows an "Import" button in the card's top right when the
client is in champion select).

### Damage breakdown

A card with a `body` secondary title and a 28px tall segmented bar across the
full width. Three segments sized by share: physical, magic, true. Each segment
has a tinted fill, a 1px border in its color and its label inside ("72% AP").
Segments below 8% show only the number.

### Item performance table

- Tab row above it (two tabs) with a "Min pick rate" label and switch at the
  right.
- Header row 34px, `micro` secondary. Columns: ITEM (flex, ~330px), WRI (with
  an info icon), PRE-BUY WR, WIN RATE, PICK RATE (sorted column, primary text
  plus a caret), PURCHASES. All numeric columns centered, ~150px each.
- Rows 59px. The ITEM cell is a 32px icon and name (`body` semibold) on top of
  a horizontal bar in the raised token whose width is the item's pick rate
  relative to the top item. WRI is signed and colored win or loss. Under the
  sorted column's value sits a 46x2 dashed micro bar (6 dashes) filled in
  proportion, in a lime accent for pick rate.
- Clicking a header sorts by it; clicking again flips the direction.

### Prose cards

Build guide: title in `title` regular, paragraphs in `body` secondary with
underlined links to other tabs. Insights card: three groups, each a colored
label (`section` regular: cool accent for insights, win for strengths, loss for
weaknesses) and a bulleted list in `body` primary with 20px ability icons
inline in the text. Riftlight generates its own text for these.

### Similar champions

A card with a `section` title and a row of six equal tiles: portrait, name,
WR. Clicking opens that champion's build in the same role.

### Interaction flow

- Changing role, rank, region or matchup reloads stat strip, build card and
  tables together, keeps the scroll position, and shows skeletons in each.
- Selecting a build in the left list swaps runes, spells, items and skill order
  only; the stat strip does not change.
- Tabs switch the content below the tab row and keep the filter row values.

## Matchups (counters tab)

Reference: website Ahri counters.

### Layout

```
column, gap 16
  page header, tabs, filter row (with "Laning only" switch)
  summary card, 62px: one sentence naming the 3 best and 3 worst matchups, each with a 20px portrait inline
  row, gap 16
    column flex 1: title "Strong against" (section) + table
    column flex 1: title "Weak against" (section) + table
```

### Table

- Header row 34px, `micro` secondary: CHAMPION (flex), TIER (60px), PP (90px,
  info icon and sort caret), WIN RATE (90px), GAMES (80px).
- Rows 59px: portrait 34px with a 1px border in green (strong table) or red
  (weak table), name `body` semibold; tier badge 20px; PP as "+4.5 pp" in the
  win token or "-4.6 pp" in the loss token; WR in the same color; games in
  primary text. Under PP and WR, the 6-dash micro bar in the row's color.
- Strong table sorts by PP descending, weak table ascending. Both scroll with
  the page (no inner scroll), and both have the same row count.
- Clicking a row opens the build page with that champion set as the matchup.

## Tier list

References: website tier list, desktop tier list image.

### Layout (web px)

```
column
  page header (tier list icon, title with "for Emerald+" in secondary, description, updated)
  queue tabs row: Ranked Solo Duo, ARAM Mayhem, Classic (with a "New" tag), ARAM, URF, Arena, Arena 3v3
  filter row 36px: search input 200px, role group (All + 5 roles, 45px each), rank, region, patch
  tier rows, 12px apart
  "How rankings work" prose card
```

### Tier row

```
row, gap 9
  badge column   fixed 127px, radius 10
  grid           flex 1, radius 10, padding 16
```

- Badge column: filled with the tier color at about 70% strength, fading toward
  the bottom. A 48px shield badge with the tier letter sits 32px from the top,
  centered. The column stretches to the grid's height.
- Grid: background is the surface token with a faint tint of the tier color
  and a 1px border in the tier color at low opacity. Cells laid out in columns
  of 151px pitch (6 per row at web width; Riftlight auto-fills, giving 7 at a
  1280px page), rows of 68px pitch.
- Cell: portrait 48px rounded square with a 2px border in the tier color and a
  14px role glyph on a dark square at its bottom right; 10px gap; name (`body`
  semibold, truncate with ellipsis at the cell edge) over WR (`caption`
  semibold). WR is win-colored at 50% or higher in high tiers; in the lowest
  tier rows it uses the loss token.
- Tier order: S, A, B, C, D. Empty tiers are hidden.

### States and interaction

- Role buttons filter the grid; "All" shows every role with the role glyph on
  each portrait. Search filters cells by name as you type and hides tiers that
  end up empty.
- Hover on a cell lightens it with a rounded hover fill behind portrait and
  text. Click opens that champion's build page in the cell's role.
- The home page on the website has a compact version: a 5-row table with
  champion, tier badge, WR and WR change between two patches, and a full-width
  "View all" button. Riftlight can reuse this as a Home widget.

## One tricks and pro builds

References: website One Tricks table, desktop pro builds images.

- **One tricks table.** Header row 34px, rows 59px. Columns: PLAYER (avatar
  40px with region tag, name over `#tag`), RANK (16px emblem and tier text in
  the rank color, then LP), FAVORITE KEYSTONE (24px icon, centered), OTP SCORE
  (sorted), GAMES, PICK RATE, WIN RATE. Every number has the 6-dash micro bar
  under it, each column in its own hue.
- **Pro builds.** A summary strip on top (role group, then Win Rate, KDA,
  Keystones, Starting Items, Common Items, Skill Order as label over value
  columns). Then rows 80px with a 4px tall-rounded edge bar on the left in win
  or loss color and a matching faint tint: relative time over duration, pro
  avatar 48px with region tag, name over team, role glyph, champion vs
  opponent portraits, K / D / A, keystone with secondary tree, two spells,
  six items.

## Live game / scoreboard

References: loading-screen overlay image and scoreboard item-difference
overlay image. A desktop live game screen: no reference found. Riftlight builds
it from those two plus the match detail team table.

### Loading phase (player cards)

```
row of 5 cards per team, gap 12, two rows (allies on top)
card: fixed width, ~280px at 1600x1000, ~400px tall
```

Card contents, centered, top to bottom: Riot ID (`heading`), champion name
(`micro` secondary); a row with two spell icons (32px circles), the champion
portrait (72px circle with a 3px ring, role glyph badge at its bottom) and two
rune icons; tag chips (raised fill, 6px radius, `body` secondary) such as "Ahri
Main", "High Team Damage", "Very Gankable", with "+N" when more than 3;
champion WR (colored) over "45 Played" next to KDA (gold when high) over the
K/D/A averages; a damage profile bar at the bottom split into AP, AD and true
with the largest share labeled. The card behind can show the champion splash
at low opacity; Riftlight uses a flat surface instead.

### In-game scoreboard

```
column
  team summary bar 64px: blue kills, sword icon, red kills centered; team gold totals either side
    with the gold lead under the center; tower, dragon and baron counts per team
  5 lane rows, 64px each
    left half: ally CS, K/D/A, six items (40px), level
    center: diamond marker with the item gold difference ("1383") and an arrow pointing to the leading side,
            blue when the ally leads, red when the enemy leads
    right half: mirrored for the enemy laner
```

Riftlight adds the objective timers strip (see overlays) above the scoreboard
when the live client API reports objective events.

### States

- Not in game: an empty state card "Waiting for a game" with the client status.
- Spectator or replay: same layout, read only.
- Data stale for more than 3 seconds: a `caption` hint line "Reconnecting to
  the game client" under the summary bar.

## Overlays and timers

References: jungle timers, jungle pathing, ultimate timers, benchmarking,
skill order, trinket reminder, ARAM relic, augment overlays.

All overlays share one panel style: a translucent dark card (overlay token at
about 75% opacity, 10px radius, 1px light border at 15% opacity), no shadow,
text with a subtle dark outline for legibility over the game. The header line
is a small uppercase label. Blitz puts its wordmark there; Riftlight shows a
plain "RIFTLIGHT" label or the panel's name ("CAMP TIMERS").

### Camp timer panel (Riftlight's always-on-top window)

Reference: the jungle pathing side panel.

```
column, padding 12, width ~300px
  header label
  summary row: "Clear 1"   3:14   up-arrow 15s     (heading size)
  divider
  6 camp rows, 40px: name | time | delta
```

- Columns: name (flex), time (fixed 64px, tabular), delta (fixed 64px).
- The current camp row is primary text; finished rows are secondary; camps not
  reached yet show "--" in hint.
- Delta is time ahead of the benchmark (arrow up and win token) or behind
  (arrow down and loss token).
- The minimap part of the reference (path nodes and respawn countdowns drawn
  on the map) needs drawing over the game; Riftlight does not do this.

### Objective timers

Reference: minimap respawn timers. Riftlight shows them in the overlay window
as rows instead of on the minimap: objective icon 24px, name, countdown in
`title` tabular. Under 30 seconds the countdown turns gold; at 0 the row shows
"Up" in the win token for 10 seconds and then resets.

### Benchmark panel

A card ~290x300: header label, then 5 rows (CSM, GPM, KP%, KDA, LVL), each:
label (`heading`), your value (win token when ahead of target, primary when
equal, loss when behind), a "/" and the target in secondary. The CSM row shows
a signed delta and a 90x24 sparkline with a dotted baseline.

### Ultimate timers, skill order, trinket reminder, augments

- Ultimate timers: on each ally portrait, a 28px orb at the top. Ready shows a
  solid filled circle in the win token; on cooldown it shows a radial sweep
  with the remaining seconds in `caption` bold.
- Skill order: a chevron and a frame on the next ability to level on the HUD.
- Trinket reminder: a frame and a counter on the inventory slot.
- Augment overlays: a blurred card on each augment choice with the champion or
  augment name and a tier badge or pick rate.

These four draw directly over the game HUD. Riftlight's overlay window cannot
place elements on the HUD, so they are out of scope; listed here so the scope
is explicit.

## Settings

no reference found. The official settings and overlay settings screens were
only on the support site, which blocked capture. Riftlight's settings follow
the app's own patterns from the sections above:

```
row
  section list  fixed 220px: General, Champion Select, Overlay, Riot API, Data, About (40px rows, selected = list row style)
  form          flex 1, max 720px: one card per group, rows 56px
```

Each row: label (`body`) over a description (`meta` secondary) on the left,
control on the right (switch, dropdown, text input, or button). Changes apply
immediately; the API key field is masked with a show toggle and a "Test" button
that reports success or the error inline under the row.

## Riftlight styling

Riftlight uses the blitz.gg default dark theme colors. The project owner chose
this on purpose: only the color values are matched, while the name, logo,
icons and artwork stay Riftlight's own. The binding values live in the "Color
palette" section of `docs/ARCHITECTURE.md`, and `crates/app/src/theme.rs` must
use them. This section only maps each visual role in this document to those
tokens, and adds the few extra tokens the layouts need.

### Surfaces and text

| Role | Token | Value |
| --- | --- | --- |
| Window background | `shade9` | `#0E1015` |
| Deepest well (overlay base, empty item slots) | `shade10` | `#07090E` |
| Sidebar | `shade8` | `#15181E` |
| Top bar | `nav_bar` | `#101318` |
| Cards, panels, table bodies | `shade7` | `#16181D` |
| Inputs, dropdowns, chips, table headers, skill grid cells | `shade6` | `#1D1F26` |
| Row hover, selected segment, card borders, row dividers | `shade5` | `#2E3138` |
| Scrollbars, strong outlines | `shade4` | `#53575F` |
| Primary text | `shade0` | `#F3F4F6` |
| Secondary text | `shade1` | `#AFB1B6` |
| Labels, inactive tabs and nav icons, table headers | `shade2` | `#94979E` |
| Hints, placeholders, disabled, "--" | `shade3` | `#787C87` |

### Accent and semantic colors

| Role | Token | Value |
| --- | --- | --- |
| Selected tab bar, selected nav bar, focus ring, primary buttons | `primary` | `#F5003D` |
| Primary button hover | `primary_hover` | `#DE4A5E` |
| Victory tint, positive deltas, high WR | `win` | `#30D9D3` |
| Defeat tint, negative deltas, low WR | `loss` | `#E44E4E` |
| MVP tint, gold values, KDA 5+, countdown warning | `yellow` | `#FCD600` |
| Key insights label, KDA 3 to 4.9 | `turq` | `#00F0E5` |
| Blue team name and damage bars | `blue` | `#00B0FF` |
| Red team name and damage bars | `red` | `#FF3900` |
| Magic damage segment | `ap` | `#7E88F7` |
| Physical damage segment | `ad` | `#FF5757` |
| True damage segment | `true_dmg` | `#F3F4F6` (same as `shade0`) |
| Dashed micro bars under pick rate | `bar` | `#30D9D3` (same as `win`) |
| Remake / neutral result | `shade3` | `#787C87` |

Result tints on match cards: mix the result color into `shade7` at 14% for the
card fill and 35% for the border; hover raises them to 20% and 60%.

### Tier list badges

| Tier | Token | Value |
| --- | --- | --- |
| S | `tier_1` | `#F4AF25` |
| A | `tier_2` | `#30D9D3` |
| B | `tier_3` | `#9DD5D7` |
| C | `tier_4` | `#C0D4D8` |
| D | `tier_5` | `#585C65` |
| None | `tier_none` | `#34363D` |

The badge column uses the tier color mixed into `shade7` at 70% at the top,
fading to 35% at the bottom. The grid tint uses 6%.

### Rank colors

Use the fill and text pairs from the "Color palette" section of
`docs/ARCHITECTURE.md`. Fill is for emblem backgrounds and progress bars, text
is for rank labels.

### Rune trees and ability keys

| Role | Token | Value |
| --- | --- | --- |
| Precision | `rune_precision` | `#D9B66F` |
| Domination | `rune_domination` | `#D94444` |
| Sorcery | `rune_sorcery` | `#7F89F7` |
| Resolve | `rune_resolve` | `#A1D486` |
| Inspiration | `rune_inspiration` | `#49ABBA` |
| Q | `key_q` | `#F4AF25` |
| W | `key_w` | `#00F0E5` |
| E | `key_e` | `#7E88F7` |
| R | `key_r` | `#FCD600` |

### Overlay panel

| Role | Token | Value |
| --- | --- | --- |
| Panel fill | `overlay_bg` | `shade10` at 75% opacity |
| Panel border | `overlay_border` | `#FFFFFF` at 15% opacity |
| Text outline | `overlay_text_shadow` | `#000000` at 60% opacity, 1px |

## Screens and their references

| Screen | Reference |
| --- | --- |
| App shell (sidebar, top bar) | Website header bars only. Desktop sidebar: no reference found |
| Home / profile | Website profile, desktop profile image |
| Match history row | Website profile, desktop profile image |
| Match detail / post-match | Website match detail, desktop coaching image |
| Champion select build panel | Desktop builds image, website build card |
| Champion select ban phase | Desktop ban suggestions image |
| Champion build page | Website Ahri and Thresh build pages |
| Matchups | Website counters page |
| Tier list | Website tier list, desktop tier list image |
| One tricks, pro builds | Website one tricks, desktop pro builds images |
| Live game / scoreboard | Loading-screen and scoreboard overlay images. Desktop live screen: no reference found |
| Overlays and timers | Desktop overlay images |
| Settings | no reference found |
| Loading, empty and error states | no reference found |
