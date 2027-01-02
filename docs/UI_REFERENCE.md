# UI reference

This document describes the layout Riftlight's gpui UI follows: region
sizes, element order, density, states and interaction. Colors are listed in
[Riftlight styling](#riftlight-styling). Icons are Riftlight's own SVGs, and
Riot's position, rank, mode and objective art loads at runtime from
CommunityDragon. Riftlight does not use Blitz's logo, wordmark, illustrations
or marketing copy.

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
| `body` | 14px regular to semibold | Names, cell values, descriptions |
| `label` | 13px semibold or medium | Dropdown and button labels, settings descriptions, dense rows |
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
- Card radius is 16px. List panels inside a card and large portraits use
  8 to 14px. Chips, pills and buttons use 6px, filter controls (inputs,
  dropdowns, segmented groups) 8px.
  Champion portraits in lists use 6px; portraits in profile headers and team
  tables are circles.
- Borders are 1px in the border token. Cards have a `shade8` fill and a
  faint 1px `card_border` border, no shadow. Images and fills in a corner of
  a card follow its radius.
- Table rows are separated by a 1px divider and alternate two fills.
- Champion portraits lose the soft black edge of Riot's square images
  (`SizedImg::crop_edges`).
- Scroll areas have a 7px `shade4` scrollbar at the right edge that can be
  dragged (`components::scroll_container`).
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
- **Selected segmented button.** The group is filled `MENU_SURFACE` with a
  `MENU_HOVER` border and dividers; the active segment is filled `MENU_HOVER`.
  Role icon groups use this. Groups with text labels (the augment rarity
  filter) have `shade8` segments without dividers, and the active segment has a
  1px `shade4` border.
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

## App shell: title bar and nav row

References: every shot shows the bar; the menus are the `menu-*.png`
shots. Measured at 1:1 on the 2560x1392 shots.

```
window
  title bar   40px, shade8
    left      Halo mark 24px, 4px gap, RIFTLIGHT wordmark 93x12,
              version 12 semibold shade3 at window widths of 1080px or more, back,
              forward, reload and settings buttons (30px, 17px icons).
              Only when a newer release exists, a 28px enabled_fill
              "Update" button in 13 semibold online text with a 14px
              download icon follows the version (Riftlight's own). While
              the update downloads it says "Updating <n>%" and fills with
              toggle_on from the left. The version then needs 1400px. Under
              1300px the button takes the wordmark's place, without the icon
              and with only "<n>%" while it downloads
              On macOS the system's window buttons sit at the left end,
              12px from the left and top of the bar, and the mark starts at
              84px instead of 16px (Riftlight's own). The widths above are
              then 136px larger, and under 1140px the wordmark is left out
              without an update too. In full screen macOS hides the buttons
              and the bar is laid out as on Windows
    middle    search field 448x28, radius 8, title_field fill, 21px icon,
              placeholder 12 medium shade2, 19px "Ctrl" and "K" chips;
              centered in the window
    right     account (18px icon, 6px gap, name 12 semibold shade2; the
              last account seen while the League client is closed,
              "Offline" when there is none),
              language, feedback and changelog buttons, window controls when
              the app draws its own decorations (icons 13px from the top,
              36px apart). The changelog button is blue on a 28px blue tint
              with a dot until the notes of the running version were
              opened
  nav row     40px, shade8, 1px nav_border line under it, 1056px column
    game badge 20px accent square with the League icon, 6px online dot in
              a 2px shade9 ring
    overlay switch 24px, then the profile switcher (20px avatar, name 14
              medium, 20px up-down chevron), 8px gap
    entries   14px text, 12px side padding (about 24px between labels);
              the current page is semibold with a 24x3 accent bar on the
              nav row's bottom line and a soft glow above it, in every
              entry whose menu lists the page (the Arena tier list marks
              "Tier List" and "Arena"); "New Dawn" is semibold accent with a
              20px "NEW" badge (12 bold, radius 5)
  page        scrolls, 1056px column centered
```

Pages about a champion, a player, a game or an article show a blurred, dim
copy of their art behind the top 480px (`views/backdrop.rs`). Tables, tier
lists and the article list stay flat.

Menus open 36px below the entry: `menu_surface`, 1px `shade6` border,
radius 8, 4px padding, 33px rows of 13px semibold `shade2` text, 48px right
padding. The current page is `shade0` on `#353940`; the row under the pointer
is `accent` on a 15% accent tint. The profile switcher opens the same kind of
menu 31px below its top, with the accounts seen on this computer in 40px rows
(24px avatar cut off by the region tag); its name is `shade0` while the menu
is open. The game switcher (behind the
badge) is a `shade8` panel with 15px padding and one 128x166 League of
Legends tile with its name under it; Riftlight supports no other game.

### Live game banner

While a game runs (loading screen included) and another page is open, a
banner floats 16px above the bottom of the window, centered, up to 668px
wide and 64px tall: `shade6` fill, 1px `shade5` border, radius 10. From the
left: a 40px accent square with the League icon, "Live Game" (15 semibold)
over "You're currently in a game. Return to view teams and builds." (12
medium `shade1`), and a 35px "Return to game" button on the right (`blue`
fill, 14 medium `shade10` text) that opens the Live Game page. The page gets
extra bottom padding so its end scrolls above the banner, and the wheel
scrolls the page through it. Dialogs draw over it.

### Toasts

Riftlight's own. Toasts stack 12px under the nav row, 16px from the right
edge of the window: over the empty end of the page headers and clear of the
live game banner. New ones go below the older ones and slide in from the
right in 180 ms.

A toast is 348px wide: `shade6` fill, 1px `shade5` border, radius 10, 12px
padding and a soft shadow. From the left: a 32px tile (radius 8, the level's
color at 14%) with an 18px icon, the message (13 medium, wraps), and a 24px
dismiss button with a 14px cross that stays at the top right. Info is `blue`
with the info icon, warnings are `yellow` and errors `loss` with the alert
icon. A toast stays for 6 seconds.

### Page header (shared by champion, profile and tier list pages)

Web px, inside the content column:

- Breadcrumb line, `meta` (12px) secondary, 16px above the title.
- Portrait 68px (rounded square for champions, circle for players) on the left,
  its top level with the breadcrumb, 12px gap to the text block.
- Title line (22px bold on a 28px line, two-tone as above), then a one-line description in
  `body` secondary, then "Data updated N minutes ago" in `meta`.
- A 36px circular copy-link icon button pinned to the right edge. Riftlight
  leaves it out: it has no web pages to link to.
- Header block height about 95px. Tabs row starts 35px under it.

Champion headers add a tier badge (20px shield, tier color) overlapping the
bottom center of the portrait. Player headers add a level number under the
avatar.

## Home / profile

References: `profile-overview-1/2`, `profile-champion-pool`,
`profile-lp-history`. Home is the signed-in player's profile; a top bar
search for a Riot ID opens the same page for that player.

### Layout (px, column 1056)

```
column, gap 16
  header: portrait 68 with its ring (level badge), name 22px bold + "#TAG" hint, copy button
  tabs row: Overview | Champion Pool | LP History        40px
  row, gap 15
    left column   fixed 308px
    right column  flex 1, match sessions 20px apart
```

Every page state has a loading (skeletons at final sizes), empty and error
(message and Retry) form. A looked-up player with no ranked games shows
"Unranked" cards.

### Left column, top to bottom

1. **Ranked Solo card.** Title 16px, 123px down to the divider. The titles of
   the other cards are 14px. Rank emblem 52px, tier name in the tier text color,
   LP right-aligned, an 8px LP bar (its fill ends square) toward the next division, "50.3% WR" and
   "24W - 21L". Then "LP History": a dot sparkline (height 46) of the last
   15 solo snapshots, one line per tier run in that tier's color, and a
   "VIEW FULL HISTORY" link to the LP History tab. Fewer than two snapshots
   show "No LP recorded yet.".
2. **Queues card.** Rows 49px with 1px dividers: ARAM Mayhem, Ranked Flex,
   ARAM, Arena. Icons 22px, the player's rank emblem for Ranked Flex. The
   flex rank is semibold in the tier color; "6W - 5L" and "Unranked" are in
   hint.
3. **Champion Performance card.** Rows 50px without gaps: portrait 40 with a
   role glyph in its corner, name over "2.4 KDA" 17px below it; WR over W-L.
   "Show More" after four rows expands the list in place.
4. **Recently Played With card.** Teammates in two or more recent games,
   same row shape with square avatars and a WR without decimals; a row opens
   that player's profile. Hidden when there are none.
5. **ARAM Mayhem card.** The last ten ARAM Mayhem games: a 4px win rate bar
   (`RATE_BAR_FROM` to `RATE_BAR_TO` on `BAR_TRACK`) and the champions at
   23px, each with a green or red result dot. "Show More" lists the record
   per champion over all loaded games. Hidden without any.
6. **Arena God Challenge card.** "(6/60)", a blue bar (`CHALLENGE_BAR_FROM`
   to `CHALLENGE_BAR_TO`) and the champions that count, 30px with a green
   check. Only for the logged-in player, from the League client.

The web version places ads and premium banners between cards. Riftlight has
none.

### Right column

Match cards (next section) grouped into play sessions, a session header
above each group. A 1px bracket starts at the header, runs down the left
side and curves in under the last card. The header is indented 15px and
shows the session's champions at 29px, 7px apart, with a bold 10px record
over their bottom edge. Clicking a card opens Match Details.

### Champion Pool tab

A queue menu (130px: All Queues, Ranked Solo, Ranked Flex, Normal Draft,
ARAM, ARAM Mayhem, Arena), then one card per role, most games first; games
without a role form a "No Role" card at the end. Cards are 16px apart with
24px padding. The role block (266px) has a 52px bordered circle with the
white role icon, the role name at 24px, the LP change at 22px semibold and
"W - L" at 13px. Then a 6-column grid of tiles 117px wide: portrait 48, WR
(colored), W-L, KDA (KDA color) and the LP change.

### LP History tab

Title "{name} LP History", the subtitle "LP recorded by Riftlight over the
last N games", and a queue menu (138px: Ranked Solo, Ranked Flex). The chart
is 310px tall: division labels ("G1", "S3", "M 200") in a column on the
left, a dashed grid, one dot per snapshot in its tier's color joined by a
dotted line, an axis with ticks and white MM/DD labels under it. A dashed
line with "Season <year> Start" marks where the season's record starts
again. Riot's Summoner's Rift landscape lies dim behind the card.
Without snapshots the card explains how Riftlight records LP.

## Match history row (match card)

References: website profile (several cards, including an Arena card), desktop
profile image.

### Size

Web: 731px wide, 155px tall (cards with no badge row are about 140px), 10px
radius, 9px gap between cards. A diagonal tint of the result color starts at
the top left and is gone at the right. The 1px border in the result color is
barely visible.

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

1. **Champion portrait.** 52px rounded square, 2px border and a soft 10px
   glow in the result color.
2. **Line 1.** Result word ("Victory", "Defeat", or a placement like "1st" in
   Arena) in `heading` in the result color. Then, separated by 4px dots, queue
   name, duration (m:ss) and relative time, all `meta` secondary.
3. **Line 2,** 12px below line 1, items laid out in a row with 16px gaps:
   - Three stat pairs, each a `body` semibold value over a `meta` secondary
     detail: "8.7 KDA" over "10 / 3 / 16", "8.7 CS/Min." over "339 CS", "489
     GPM" over the gold or CS total. Arena swaps CS/min for DPM. The KDA value
     takes its color from `theme::kda_color`, as every KDA does.
   - Summoner spells (two 22px icons stacked) next to runes (keystone 22px over
     secondary tree 18px).
   - Items in two rows of 4 (24px icons, 2px gap); the trinket ends the
     first row and the item of the role quest the second. Empty slots are
     `EMPTY_SLOT` squares, a bit lighter than the card.
4. **Line 3,** 12px below. Badge pills, 26px tall, 6px radius, 1px border:
   a round medal (2px ring, dark gradient inside, filled glyph at 70% of
   its size) then a `meta` semibold label ("MVP!", "First Blood",
   "3-Piece"). Show at most 3, then a "+N More" pill that expands the rest
   inline on click. Each badge has a medal color used for the ring, glyph,
   label and a 35% border: `BADGE_GOLD` (MVP, 1st, Penta Kill, stat
   badges), `BADGE_SILVER` (2nd, Triple and Quadra Kill) or `BADGE_BRONZE`
   (3rd and lower, Double Kill). The pill starts behind the center of the
   medal, which overhangs it on the left. "+N More" takes the color of the
   first hidden badge. In the match details header the medal is 5px taller
   than the pill and glows, and the text is 13px.
5. **Players.** Two columns (your team left, enemies right), 5 rows of 22px:
   champion icon 16px and the name truncated with an ellipsis at about 9
   characters, `caption` secondary. The profile owner's name is primary text.
   Each name is a link to that player's profile.

The desktop image replaces the players block with a 2-column grid of badge
icons (40px). Riftlight uses the website layout above because it carries more
information.

### States

- **Win, loss, remake.** Tint, result word and portrait border use `turq`,
  `red`, or the hint token for a remake. Win rates and LP losses keep the
  softer `win` and `loss`; LP gains are `turq`.
- **MVP win.** The website tints an MVP win gold instead of the win color, and
  the result word turns gold. Riftlight keeps this: `MVP` tint when the
  player is MVP of a won game.
- **Hover.** The tint gets stronger by one step and the border becomes fully
  opaque.
- **Click.** Opens match detail (below). Clicking a player name or a badge
  "+N More" pill does not open the match.

## Match detail (post-match)

References: the `match-details-*` images. Clicking a match card opens it.

### Layout (px, column 1056)

```
column, gap 16
  header        portrait 68 with a 2px border in the result color, title 22px
                bold ("Victory", "5th Place"), meta line (LP, queue,
                "mm:ss mins", time ago), up to 3 badge pills 34px + "+N More",
                copy match id button
  analysis card Rank menu (110px) and "Your performance compared to other
                {tier} {champion} players" in the tier color, then the
                score card (302 x 410) and the farming or combat side
  "Hide analysis" link, right-aligned
  tabs card     tabs 56px, 31px apart, no divider: Overview | Stats |
                Timeline | Graphs | Win Probability, 24px bans at the
                right; then the panels with a 16px radius
```

The rank menu's closed button is `RAISED` with a border. Its list opens 4px
below, has a 16px radius, is at most 318px tall and scrolls.

Arena and ARAM Mayhem replace the analysis card with a 500px hero card
(queue, result, MVP, duration; a big number in bold italic with its label
right under it: Max Health in Arena, Damage in ARAM Mayhem; five stats with
24px values; 42px augments; 40px items) and have only Overview and Stats.
The hero card has a `shade9` fill, a 4px border and the champion's centered
splash art, faded on all sides. The analysis card shows the splash art dim
(19%) in its top right corner, fading out from 80px to 320px below the card's
top, so little of it is left behind the chart.
Arena has no bans. The augments tooltip has a 16px radius, 14px names and
12px descriptions.

A Share button at the bottom right of the hero card copies the card as an
image to the clipboard, without the button. It reads only Riftlight's own
window (`window_image.rs`) and is hidden on Linux, which has no such copy.
The reference also has a gear next to it; what it opens is not known, so it
is left out.

States: no match selected (a card with "Go to profile"), the player is not
in the game, remake, and load error with Retry. Timeline-based parts show
skeletons while the timeline loads.

### Score card

"ESTIMATED SCORE" with an INFO tooltip that says the numbers are estimates.
A 124x88 gauge with a 230-degree arc, a gap at 50 and the score inside
(36px), the rating word (Poor, Fair, Good, Excellent), then three bars:
label and value with a fill against the benchmark average. Scores from 50 are
`online` green, with a glow and a spark at the end of the arc; lower ones
are gray, with ticks between the score and 50. Farming
shows CS Gained Lane, Mid and Late. Combat shows Damage Dealt, Damage Dealt
/ Death and Ability Uses, or Kill Participation with an average marker when
ability uses are unknown. A Combat / Farming switch at the bottom; the
default is the lower score.

### Farming side

A headline ("Low late game farming. You missed 1,722 gold ... 6.3%") with
numbers in the yellow token, a legend, and a chart of your CS per minute
(white) against the benchmark (green line over a gradient area). The weakest
phase is a faintly hatched window without a fill. The grid is dashed, axis
labels are bold, and the legend uses 12 x 8px pills. The x axis ends on an
even minute. Caption "CS at every minute of the game".

### Combat side

A headline ("You died 7 times, 2 more than the average ... in a game this
long."), a 268px square map sketch (lanes, river, bases) with the killer's
portrait at the death spot, and an info box: "Most Impactful Death" or
"Death: Solo Killed @mm:ss", the gold swing (20px semibold `primary`) and the
win probability change (estimate). "Death Details Breakdown" expands to the
parts of the gold swing. "View Deaths This Game" with previous and next
buttons (34px wide) and one progress dash per death.

### Overview tab (team table)

- Team header 35px: team name in the side color, K / D / A, tower, dragon
  and baron counts with icons and tooltips, gold, damage. Arena lists teams
  by placement ("1st Place - Poro").
- Player rows 47px, all text 12px with 16px lines: champion with the level,
  spells and runes 16px, name (yellow for the page player; others open their
  profile), placement pill (`PLACE_MVP`, `PLACE_SECOND`, `PLACE_THIRD` or
  `PLACE_REST`), rank emblem and short rank ("G4"), eight 24px item slots 2px
  apart (six items, the trinket, the item of the role quest), K / D / A over
  KDA, CS over KP, damage over a 70 x 4 bar in the side color.
- Arena and ARAM Mayhem rows have no spells or runes (the name sits next to
  the portrait) and show plain 24px augments, four per line. Rows are 42px,
  or 59px with a second line of augments. Arena shows the rank instead of
  the placement pill, K / D / A of the team in the middle of its header, and
  the second place in `ARENA_SECOND`.

### Stats tab

One column per player (portraits 22px), label column 190px. Groups: Combat,
Damage Dealt, Damage Taken and Healed, Vision, Income, Objectives. Each group
is a bordered panel with a 16px radius and a 30px header band, 7px apart. A
row's highest value is bold white, even in the page player's column. The page
player's other values are yellow, the KDA too. Labels use `TEXT_LABEL`, other
values `SHADE4`.

### Timeline, Graphs, Win Probability tabs

- Timeline: the player's kills, deaths, assists, wards, buildings and
  monsters by time, in a bordered scroll area that fades out at the bottom.
  Under each dot runs a 2px line in the event's color. 24px faces, 14px
  text, verbs like "Killed" in hint gray, the ward's item icon after "Placed
  a trinket".
- Graphs: sub-tabs Damage Dealt, Damage Taken, CS, Gold, Level, Team Gold
  Lead. Every player's line, others strongly faded in blue or red, the page
  player in yellow 2px, a 352px plot with a 2px grid and 12px semibold labels
  ("25k"), legends with totals in filled 32px rows. A column of 22px portraits
  with a border in the team color (yellow for the page player) stands right
  of the plot; a short connector joins each to its line. Team Gold Lead is a
  bar chart around a zero line: 3px rounded caps over a fading fill, a grid
  line every 22px. LCU timelines have no per-frame damage; the damage graphs say so.
- Win Probability: one bar per minute above or below 50%, an "Estimate"
  note with a tooltip, and the highest and lowest values ("+98%", "34%").

## Champion select build panel

Reference: desktop in-game builds image (the website build card has the same
inner layout, so web px from it apply). Ban phase reference: desktop ban
suggestions image.

### Page layout

References: every `champ-select-*.png` (2560 px wide, 1:1, page column
1056 px). Riftlight leaves out the ad rail and premium banners, and names
the focus switch "Focus Riftlight". The Builds tab lists the reference's
premium rows too: builds against the matchup, one-trick and pro builds.

```
column, gap 12
  ARAM only: "Teammates (Click to trade)" | "Bench Champions (Click to swap)", 48px slots
  panel card: SHADE8 fill, card radius, 12px padding; behind it dim art: the
             map (Suggestions) or the picked champion's splash (Builds)
    header 36px
      left: [Suggestions | Builds] tabs, 16px icon + label, selected tab raised
      right: "Focus Riftlight" (12px, 20x12 green switch), champion chip
             (Builds tab, at least 124px, caret), role dropdown, "vs", matchup
             dropdown, all with an 8px radius, then "Lock in X" or "Ban X"
             (primary) while the turn runs and a champion is hovered
    body (Suggestions, Builds, ARAM "Pick a Champion", or Arena)
  team damage: "Your Team Damage" | "Enemy Team Damage", gap 24
  player cards: 5 per row (6 in Arena), gap 6, rows 16 apart
```

**Suggestions tab.** Left column 328 px: tier list card (`BUILD_LIST_BG`,
1px `STATS_BORDER`, 8px radius): 18px shield and "Bans Tier List" (red) or
"Picks Tier List"
(green), five 48px rows (40px portrait, name `body` semibold, tier shield and
"5,292 GAMES" `caption`, "WR 53.4%" right), a divider and "Show More". In the
pick turn, one "<Ally> Synergies (N)" card per ally follows with "Game WR"
rows. Right column, 24 px to the right:

- "Your Favorite Bans/Picks" (`heading`, 12px description) with six 40px
  portraits right (44px in the pick turn), 8px apart. Hover shows "[Left Click]
  to hover X as your ban" and
  "[Right Click] to remove X from favorites".
- "Ban Suggestions" or "Personalized Pick Suggestions" with the preset pill
  (28px, fully rounded, blue on a blue-tinted fill) and a 36px gear. The
  right column has 22px top and 24px right padding. The left column
  scrolls inside the panel, so the right column sets the panel height.
- A 3 x 2 grid of cards (202 px tall, gap 12, 16px radius) over a blurred
  tint of the champion's portrait: score and ring top right,
  56px portrait (10px radius, 1px border in the tier color) with an 18px
  outlined tier shield over its bottom edge, name `heading`,
  "#1 Suggestion" `meta`, "Click to Hover Ban" or "Click to Lock In" `tab`
  hint.
  The hovered card gets a 2px accent border; the others dim to 35%.
- "Patch X" `caption` hint at the bottom right.

Hovering a tier list row dims it and writes "Click to Hover Ban X" (red) or
"Click to Lock In X" (green) centered in bold over it, and opens a 270 px
popup beside the list (`SHADE10`, 12px radius, a dim glow in the champion's
colors at the top): tier shield, portrait, role, name, patch; Win Rate with
the place in the list, WR Change (white), Ban Rate, Pick Rate, each label
joined to its value by a dotted line; "STRONG AGAINST" and "WEAK AGAINST"
rows of up to five 42px portraits.

The gear opens the 302 px weights popover: "Suggestion Weights" and Reset,
"Categories always total 100%.", seven fully rounded preset chips, Meta /
Counter / Team fit / Comfort sliders (`SHADE4` track, white knob in a blue
ring) with a lock and the percent, a "COUNTER BALANCE" box
with Game and Lane win rate sliders, "Apply weights to sidebar lists",
"1-Click Champion Picks", and "Mastery vs. your top champion" (0% to 90%+).
Sliders move in steps of 5 on click.

**Builds tab.** The build card below, with the variant list on the left: the
Best / Win Rate / Common switch, "Emerald+ Builds" ("Playstyle Builds" in
ARAM), one row per variant, and the last import with "Import now" at the
bottom. Clicking a variant shows and imports it. ARAM Mayhem shows items and
spells side by side without runes.

**Team damage.** 28px bars: AD (red text on a red-tinted fill), AP (blue on
a blue-tinted fill) and true damage (white on gray), each as wide as its
share, 3px apart. The text is 13px; the true damage box can shrink to 17px
and then shows no percent. Hovering a block draws a frame around it. "Click
to send to lobby chat" at the right of the label
once the team has data; three empty slots before that.

**Player cards** (about 206 x 352, 16px radius): 2px border in a dark mix of
the rank
color (SHADE6 when unranked) with a 2px SHADE10 ring inside it, champion
loading art at 22% (14% before the lock) faded into SHADE8. The local player gets the logo mark before
the name. From the top: rank wings over the top border, division and
"132W - 117L" in the rank color ("Unranked" in `TEXT_HINT`, or two skeleton
bars while the rank loads), spells (top left) and the three most played
champions (top right, 16px circles; hover shows their records), name `tab`
semibold, champion name uppercase `micro`, a 40px round portrait or a helmet
in a `HELMET_WELL` circle, the role icon beside it where the role is known,
"Mastery N", "-- WR / -- KDA / -- Games / - / - / -" at 11px (`SHADE4`,
filled from recent games in `STATS_LABEL`), and a 23px damage bar at the
bottom (AP, AD, true,
labels at the left). Clicking an enemy card opens [Champion] (primary),
[Counters], [Synergies].

**ARAM and ARAM Mayhem.** The strip slots are 48px (42px image) with a 2px
frame in the champion's tier color (yellow for the player) and a 15px tier
shield over the bottom edge. A small switch left of the bench, a shield over
"%", shows win rates instead of tiers. Empty slots are near black with a
helmet. The rerolls left stand at the right end of the bench label. Only the
Builds tab, the focus switch and the champion chip. While the client offers a
choice, the panel shows "Pick a Champion" (22px) with one 260 x 321 card per
champion: centered splash art under a dark tint, name over "41% WR", red
under 50%, cyan from 50%, and a 2px frame in that color 4px outside the art.
"Focus Riftlight in Champ Select" is under them.

**Arena.** Suggestions: "Your Favorite Arena Picks (Click to Pick)" with 12
slots, then three columns with 14px titles: "Crowd Favorites" and "Best Arena
Champions", "Best Synergies with <champion>" (the portrait of the teammate's
champion, or "with Teammate" before one is picked), "Best Arena 3v3" (rows of
40px with three 33px portraits and a
tier shield). Rows are 46px (36px portrait) and end with "1st. Place 16%" over "Avg.
Place 3.3". A hovered row gets a yellow "Click to Lock In X" bar under it
and the other rows of that list dim. Builds:
"Prismatics", "Common Items", "Starting & Boots" (36px items with a tier
shield and the pick rate) and a ruled "Skill Order" with the ability icons
and `SHADE9` cells. One "Lobby Damage" bar and
twelve cards in rows of six. Arena God, Season Journey and Hide Completed
are left out: there is no data for them.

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
   Builds"). Under it, build rows 50px: build name (`section` semibold) over
   "47,363 GAMES" (`micro` secondary), then keystone and two core item icons
   (26px) and a WR chip ("52%", `caption`). The live game list leaves the
   keystone out. The chip text and fill fade from neutral at 50% to the
   loss color at 47% and below and to the win color at 53% and above.
3. Group label for one-trick builds, then rows with avatar 36px (region tag
   overlaid at the bottom), Riot ID over rank text in the rank color.
4. Group label "Pro Builds", then rows 52px: avatar 36px with region tag, name
   (`body` semibold, gold token) over relative time (`micro` secondary), then
   keystone, two item icons, "vs", and the opponent's 22px portrait.
5. The list scrolls inside the card; the card does not grow.

In champ select, a "Matchup Builds (vs <Champion>)" group (the header's
matchup) comes before the one-trick group. Its rows start with "VS" and the
opponent's round 36px portrait. One-trick and
pro rows there use the 50px build row (player name, keystone, two items), and
a group that is loading shows one skeleton row. A failed group shows the
reason and "Retry".

**Runes (middle).**

1. "Runes" title centered, with an enable toggle next to it in the app.
2. Keystone variant chips in a row, each 108x60: keystone icon 28px, WR chip
   top right, "41,003 GAMES" `micro` under it. Every chip has the `shade5`
   fill without a visible border; the selected one gets a 1px lighter
   border. Clicking a chip swaps the page.
3. Two tree columns side by side, 28px apart (439px in all). They never
   stack: in a window under about 1088px wide, Riftlight shrinks the runes,
   shards and gaps together until both columns fit beside the build list and
   the items (about 70% at the 960px minimum).
   - Primary tree (253px wide): a row of five 16px tree icons (active one in
     its tree color), then the keystone row 22px below (52px icons, 67px
     pitch, the chosen one lit and the others dimmed), then 22px lower three
     rows of 3 minor runes (46px circles, 56px pitch both ways). Chosen runes
     have a 2px ring in the tree color.
   - Secondary tree: tree icon row, then three rows of 3 (46px), two chosen,
     then three rows of 3 stat shards (30px circles, 38px pitch), chosen ones
     with a gold ring.
   - In champion select, a 6px dot at the top right of a rune that is not
     picked marks an alternative: this build has games with it. The reference
     shows such dots on several runes of one row, so they cannot mean the
     rune on the client's page.
   - Champion select shows the keystone chips for their numbers only;
     clicking one does not swap the page.

**Rune hover, tooltip and keystone badge.** Read from blitz.gg's stylesheet
on 2026-11-25 (champion build page); the numbers are theirs, the wording
ours.

- Every rune icon has a 2px border in its tree's color and animates
  opacity, scale and border color over 150 ms (ease-out).
- A rune that was not picked: opacity 0.38, color reduced to 25%
  saturation, border in `shade6`.
- Hover, on any rune, picked or not: full color, opacity 1, border in the
  tree color (gold for stat shards), scaled to 1.1.
- Keystones are 1.5 times the base rune size and have no border; stat
  shards are 0.65 times.
- Rune tooltip: the rune icon and name, the long description (it ends with
  the cooldown), then a stats box: `shade6` at 50% fill, 8px radius, 8px by
  12px padding, 16px between entries, labels in `shade1` and values in
  `shade0`: "WR: 53.2%", "Games: 2,463", "PR: 5.15%".
- Keystone chips and build rows: the secondary tree icon (12px) sits in a
  16px circle filled with the chip's own background, 2px padding, over the
  bottom right of the keystone (bottom about -2px, right about -6px).

Riftlight (`build_widget::rune_option`) fades the same properties over
150 ms with an ease-out curve. gpui 0.2.2 has no CSS transitions, so a hover
listener records the rune the pointer entered or left and that rune runs a
gpui animation. Images can only be fully gray, so picked and unpicked runes
differ more. There are no transforms, so the 1.1 scale changes the size and
uses a negative margin to keep neighbors in place. The badge circle is
`shade7` everywhere.

**Spells and items (right).**

1. "Summoner Spells" (`section`) with an import toggle. Two rows 190x36, raised
   fill: two 26px spell icons, WR chip, "33,714 GAMES" `micro`.
2. "Items" (`section`) with an import toggle. Then four groups, each a `body`
   secondary label and a wrap of 32px icons with 3px gaps (6 per row):
   Starting Items, Build Order, Completed Items, Situational Items.

**Ability Max Order and skill grid (bottom).**

- The two blocks sit 16px apart, centered under the runes and items.
- Left block: "Ability Max Order" (14px semibold), a WR chip and "10,229 GAMES"
  `micro`, then three 36px ability icons joined by small chevrons. Each
  icon sits in a 2px frame of its key color (mixed 60% into `shade10`)
  with the key letter in a dark tab in the bottom right corner. Without
  the champion's Data Dragon detail, letter keys stand in.
- Right block: a grid with 19 columns. The header row starts with the
  champion's passive icon and shows levels 1 to 18 in `meta`
  semibold `GRID_LEVEL`.
  Rows: Q, W, E, R, each led by the plain 18px ability icon (no letter).
  Cells 18x18 with a 4px gap (22px pitch), `shade9` fill. The cell for the
  ability taken at that level shows the letter in `meta` bold in that
  ability's color: Q orange `#FF5F00`, W cyan `#00F0E5`, E blue `#00B0FF`,
  R yellow `#FCD600`, sampled from the reference. Grid width is about
  420px.

### Interaction flow

1. Riftlight detects the champion select session and switches the sidebar
   selection to Champion Select (with the active dot).
2. During bans, the Suggestions tab shows the bans layout. Clicking a ban
   suggestion, tier list row or favorite hovers that ban in the client, and
   the header's "Ban X" button confirms it. A click never confirms a ban.
   In the pick turn a click hovers the champion, and locks it in while
   "1-Click Champion Picks" is on.
3. As soon as the player hovers or locks a champion, the panel switches to
   Builds (except during the player's own ban turn), fills the champion and
   role dropdowns from the session, and selects the first build in the list.
4. With the import toggles on, Riftlight writes runes, spells and the item set
   to the client once the pick is locked and after each build change. The
   result shows in the import row under the build list ("Imported runes and
   spells"); only problems raise a toast.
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

1. Role segmented group: 5 buttons, 45x36 each, Riot's position icon at
   19px, white in every state. Selected segment raised.
2. Rank dropdown (Riot's small crest with a white plus for "and above",
   "Emerald+", caret), ~144px.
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

A card with a dim `body` title and a 29px tall segmented bar (radius 8) across
the full width. Three segments sized by share: physical, magic, true. Each
segment has a 9% fill, a 1px border in its color and a 14px label inside
("72% AP"). Segments below 8% have no label.

### Item performance table

- Tab row above it (two tabs) with a "Min pick rate" label and a 20x12 switch
  at the right.
- Header row 34px, 11px labels, no fill, a line below. Columns: ITEM (flex, ~330px), WRI (with
  an info icon), PRE-BUY WR, WIN RATE, PICK RATE (sorted column, primary text
  plus a caret), PURCHASES. All numeric columns centered, ~150px each.
- Rows 59px. The ITEM cell is a 32px icon and name (`body` semibold) on top of
  a horizontal bar that fades from clear to `item_bar`; its width, up to
  292px, is the item's pick rate relative to the top item. WRI is signed and colored win or loss. Under the
  sorted column's value sits a 46x2 dashed micro bar (6 dashes) filled in
  proportion, in a lime accent for pick rate.
- Clicking a header sorts by it; clicking again flips the direction.
- The Item Builder tab lists its tables on the page, without a card, a header
  fill or micro bars.

### Prose cards

Build guide: title in `title` regular, paragraphs in `body` secondary with
underlined links to other tabs. Insights card (24px padding): three groups,
each a colored 16px label (cool accent for insights, win for strengths, loss
for weaknesses) and a list in 16px primary text with ring bullets. Ability
icons are 24px, inline in the text, with the key letter over the top right
corner. Riftlight generates its own text for these.

### Similar champions

A card with a title, a subtitle, a full-width divider and a row of six equal
tiles, 21px padding above and below: 62px portrait and 14px name. Clicking opens that champion's build in the same role.

### Interaction flow

- Changing role, rank, region or matchup reloads stat strip, build card and
  tables together, keeps the scroll position, and shows skeletons in each.
- Selecting a build in the left list swaps runes, spells, items and skill order
  only; the stat strip does not change.
- Tabs switch the content below the tab row and keep the filter row values.

### Riftlight champion page (all tabs)

`views/champion/`: one page entity for every `Page::Champion(ChampionTab)`.
Header, then the 40px tab row (URF greyed out and inert while Blitz.gg has
no URF stats), then the tab's blocks 20px apart. Each block loads its own
`PartKey` and shows a skeleton at its final size, an empty line inside a
card, or the error with Retry.

- Build: filter row (role group, rank pool menu, "World", "Select Matchup"
  menu, patch), the 7-cell stat strip (Tier shield, Win Rate in win or loss
  color, Win Rate Change signed, Pick rate, Ban rate, Lane WR, Matches), the
  build card, damage breakdown (AD, AP, True segments sized by share), the
  Item Performance / Item Builder sub tabs with the "Min pick rate" switch
  (hides items under 1%), Key Insights (ability icons inline) and Similar
  Champions (six tiles).
- Build card list: a full-height column on `BUILD_LIST_BG` (#1A1D24, no
  border) with rows edge to edge. On top, three equal pills (Best / Win
  Rate / Common) in a 40px `shade8` frame, and a crown button that switches
  between the standard and the high-elo pool; then 14px medium group labels,
  "<rank> Builds" variants with a small arrow when the win rate moved by 2
  points or more since the last patch, "<champion> OTP Builds" (52px rows:
  36px framed picture with region tag, player in `otp_title`, rank emblem,
  rank and LP), "Pro Builds" (52px rows: 36px framed initials with region
  tag, name, time ago, keystone with its secondary tree, two items, vs
  opponent; five rows). Keystone chips (icon, win rate chip, games) sit above the rune
  page and swap it; spells are up to two rows with win rate and games;
  Ability Max Order shows the champion's ability icons with key letters and
  the order's win rate.
- ARAM and URF: region and patch, 4-cell strip (Tier, Win rate, Pick rate,
  Matches), build card, damage breakdown, similar champions.
- ARAM Mayhem: augments card (Prismatic, Gold, Silver groups, 166x56 tiles
  with a 6px gap, a 46px icon box framed in the tier color, the tier shield and
  a 12px name; group titles are inset 8px, six per group until "Show All Augments"), then the build card
  without runes (items wide, spells on the right), then similar champions.
- Arena: 7-cell strip (Tier, Patch, Avg. Place, 1st Place, Top 4, Pick Rate,
  Appearances), Prismatics and Common Items side by side, Starting & Boots
  and Skill Order (the level grid only), then Augments; 56px cells (76px
  pitch): a 1px frame in the tier color, a 3px dark gap, the icon, a 17px
  tier shield over the bottom edge and "x% PR". The two columns are 40px
  apart.
- Classic: parchment card (`classic_*` tokens): build tabs, item boxes,
  runes (46px rows with Riot's rune icon) with totals, three mastery trees
  over the client's painted panel (the `mastery_*` gradients until it is on
  disk), the navy skill table; then ability cards with 56px icons. Mastery
  icons are 48px in a frame with metal corners: gold at the highest rank,
  green below it, gray when not taken. A bar joins a mastery to the one it
  needs.
- Pro Builds: role group, summary row (18px values, 28px icons, skill keys
  as 28px tinted tiles), 76px game rows 8px apart (radius 16): 4x56 result
  bar (red loss, lime win) on a matching tint that fades out, 52px framed
  player picture with the region tag, 32px round champion portraits, 34px
  keystone, 26px spells and six 32px items 4px apart.
- One Tricks: role group (with the champion's own 28px portrait on "All")
  and region, sortable table with micro bars.
- Counters: role, rank, region, "Laning Only" switch, patch; two tables
  side by side sorted by percentage points; a row opens that champion.
- Synergies: 201px search, role group, "with" ally role group (without the
  role already chosen), rank, region; table RANK, CHAMPION, TIER, WIN RATE, WIN RATE DELTA, GAMES.
- Abilities: P/Q/W/E/R row of 40px icons with the key letter in a 20px tab
  in the top left corner (blue tab and outline on the selected one), then the name with key (18px bold), Cooldown,
  Cost, Range in blue and the description. No video, so the card is 420px
  tall instead of about 690px.

Demo: `RIFTLIGHT_PAGE=champion_build_<mode>`, `champion_pro_builds`, ...;
`RIFTLIGHT_DEMO_PARTS=loading|error|empty` shows the other states.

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

- Header row 34px, `micro` secondary: CHAMPION (flex), TIER (86px), PP (84px,
  info icon and sort caret), WIN RATE (98px), GAMES (80px).
- Rows 59px: portrait 34px with a 1px border in green (strong table) or red
  (weak table), name `body` semibold; tier badge 20px; PP as "+4.5 pp" in the
  win token or "-4.6 pp" in the loss token; WR in the same color; games in
  14px semibold `stats_label`. Under PP and WR, the 6-dash micro bar in the row's color.
- Strong table sorts by PP descending, weak table ascending. Both scroll with
  the page (no inner scroll), and both have the same row count.
- Clicking a row opens the build page with that champion set as the matchup.

## Champion stats (Champions menu)

References: `champions-ranked-stats`, `champions-mastery-stats`,
`champions-aram-stats`, `champions-urf-stats`, `champions-arena-stats`,
`champions-arena-3v3-stats`, `champions-synergies`. Code:
`views/champion_stats.rs`, shared parts in `views/stats_common.rs`.

### Layout (web px)

```
column, 1056px wide
  page header: 68px mode tile, title "LoL Meta Ranked Champion Stats" with
    "for Emerald+ Patch 26.23" in secondary, description, "Data updated ..."
  tab bar: Ranked Stats, Mastery Stats, ARAM Stats, URF Stats, Arena Stats,
    Arena 3v3 Stats, Synergies
  filter row 36px, gap 8: search 200px, role group (All + 5 roles),
    rank dropdown, region dropdown, "Patch: 26.23"
  table card, 20px below the filter row
```

- Filters per tab: Ranked and Mastery have roles, rank and region. ARAM and
  URF have region only. Arena and Arena 3v3 have no filters (the API rejects
  them). Synergies has a duo picker (Top, Jungle, Mid or Bot, then the ally
  role, default Bot with Support), rank and region, and no patch label.
- Rank dropdown: Challenger down to Iron, with the "+" variants, each with a
  small rank emblem. Region dropdown: World and 14 regions with a globe icon.
  Both menus open below the trigger and are shared with the tier list page.

### Table

- Card: background `STATS_CARD`, 1px border and row dividers `STATS_BORDER`,
  card radius. Rows alternate `STATS_CARD` and `STATS_ROW_ALT`.
- Header 35px plus divider, labels `caption` semibold uppercase in
  `STATS_LABEL`. Clicking a numeric header sorts by it (best first, again
  for worst first); the sorted header has a small chevron.
- Rows 46px plus divider (47px pitch). Cells are centered on fixed column
  centers measured from the references, so each tab keeps its own spacing.
- Rank number, 26px role icon, 30px portrait with the name, an 18px tier shield
  (S to D, colored like the tier list blocks).
- Numbers: `body` semibold, tabular. Win rates (also lane and mastery win
  rates) use the win to loss tint (`theme::win_rate_color`). Arena
  placement and top rates use the same tint scaled to the column's range.
  Ban, pick and play rates and match counts are `STATS_LABEL`.
- Under each number sits a dashed micro bar: 6x2 dashes with a 2px gap on
  `DASH_TRACK`, the filled part scaled to the column's range. Each column
  has its own bar color, sampled from the reference (`columns` in
  `champion_stats.rs`).
- Patch WR change: a green up or red down chevron with the signed delta
  when the change is at least 1.2 points, else a grey value without arrow.
- Mastery table: win rate at mastery 5+, 20+, 50+ and 100+, the
  improvement (100+ minus 5+) and a 124x24 line across the levels with a
  dashed mark at 50%.
- Arena 3v3 table: three portraits and names per row, average placement,
  1st place, top 2, top 4 and appearances.
- Synergies: two portraits per row, both names, the duo tier, win rate and
  games.

### States and interaction

- Loading: header and 12 skeleton rows at final sizes. Error: the reason and
  a Retry button that refetches. Empty: "No champion matches the filters."
  for a search or role with no rows; URF says the mode is not in rotation;
  any other empty table says Blitz.gg has no stats for it yet.
- Search filters rows by name as you type; Enter opens the first row.
- Clicking a row opens that champion's Build tab for the matching mode and
  role.

## Tier list

References: `tier-list-ranked-solo-duo`, `tier-list-aram-mayhem`,
`tier-list-league-classic`, `tier-list-aram`, `tier-list-urf`,
`tier-list-arena`, `tier-list-arena-3v3`. Code: `views/tier_list.rs`.

### Layout (web px)

```
column, 1056px wide
  breadcrumbs "League of Legends / Tier Lists / <mode> Tier List"
  page header: mode tile, title "LoL Tier List: Best Champions by Role, Patch 26.23"
    (other modes: "<mode> Tier List Patch 26.23"), description, updated time
  tabs: Ranked Solo Duo, ARAM Mayhem, League Classic ("New" tag), ARAM, URF,
    Arena, Arena 3v3
  filter row 36px: search 200px, role group (Ranked and League Classic),
    rank and region (Ranked), region (ARAM, URF), patch
  tier blocks, 12px apart
```

### Tier block

```
row, gap 8
  badge column   fixed 127px, radius 16, gradient top to bottom
  card           flex 1, radius 16, padding 17px vertical, 16px left
```

- Badge column: `tier_block_colors(grade).top` to `.bottom`, with a 36.5px
  tier shield (colored part, 4px dark outline outside, soft shadow) 33px
  from the top, centered, on a lighter spot.
- Card: `tier_block_colors(grade).card` with a 1px `.border`. Tiles wrap
  with a 6px column gap and a 20px row gap (151px by 68px pitch, 6 tiles per
  row at 1056px).
- Champion tile, 145px wide: 48px portrait with a 2px frame in the tier
  color, a 20px role badge at its bottom right (when the mode has roles),
  10px gap, name (`body` semibold, cut to 72px with an ellipsis)
  over the rate (`meta` semibold). Ranked shows the win rate in the win to
  loss tint; ARAM and URF show it in `STATS_LABEL`; Arena shows the top 4
  rate in `STATS_LABEL`; ARAM Mayhem and League Classic show no rate.
- Arena 3v3 tile, 175px wide: three framed portraits (40, 48, 40px in
  110px, the sides under the middle one, which has a dark ring), the three names stacked, and the
  first place rate as "x% WR" in `STATS_LABEL`.
- Tier order: S, A, B, C, D. Empty tiers are hidden.

### States and interaction

- Loading: skeleton blocks at final sizes. Error: reason and Retry. Empty:
  a short message when the search or role leaves nothing, or when the mode
  has no data (URF out of rotation).
- Role buttons and search filter the tiles and hide tiers that end up empty.
  Enter in the search box opens the first tile.
- Hover lightens the tile. Click opens the champion's Build tab for the
  mode (League Classic opens the ranked build).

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

## Live game

References: the Summoner's Rift, ARAM Mayhem and Arena live game screens.
The page column is 1056px wide and maps 1:1 onto the 2560px reference.

### Summoner's Rift and ARAM

```
column
  two halves, gap 25: "Your Team Damage" | "Enemy Team Damage", each a 29px damage bar
  card rows, mt 14: allies, then enemies 16px lower; 5 cards of 208x353, gap 4
  build panel: "Builds" badge, champion / role / vs dropdowns, "Focus
    Riftlight", "Patch:" line, Best / Win Rate / Common pills, a 328px build
    list, items and skill order
```

Player card, positions from the card top: rank crest over the top edge,
division at 20, W - L at 35 (rank text color), Riot ID at 90 (14px bold),
champion name at 106 (micro, #828186), portrait 40px centered at 175,
"Mastery N" at 250, win rate and KDA at 270, games and average K / D / A at
286 at 11px (win rate in its color, gray "--" without games), the
damage bars 23px tall at the bottom with 14px insets. The loading art fills the
card at 22% opacity under a gradient to the card fill; a 2px border in a mix
of the rank color (16px radius) sits outside a 2px dark ring. The top three
mastery champions are 18px circles in the top right corner. Premades have a
badge in the top left: one dot per player and DUO or TRIO, without a fill. In
Arena DUO is purple and TRIO blue. The local player has the Riftlight mark
before the name. ARAM cards keep "Mastery N" and drop the stats block.

In ARAM the build panel loads Blitz.gg ARAM builds (no role). ARAM Mayhem
hides the runes, as in the reference.

After the game the page shows the end-of-game summary until the game is in
the match history, then the match details (summary card, Overview, tabs) in
place.

Damage bars: physical (AD red), magic (AP blue) and true damage (gray, on the
right) share the width by their shares. On team bars the true damage box is at
least 17px and leaves out its percent when that does not fit; on player cards
no box gets narrower than its percent. Each bar has a dark tint of its color,
a dim border and the percentage in bold.

### Arena

The build panel shows Prismatics, Common Items and Starting & Boots as 36px
items with a tier letter and pick rate under each, and a skill order grid
with the ability icons.
Riftlight adds an Augments row under them (the champion's best augments
as the same tiles). Choosing another player's champion in the menu shows a
note, since the data is loaded for your champion only.
Under it a lobby damage bar, then 16 cards of 172x300, 6 per row, with the
mastery 236px and the stats 256px from the top.

### States

- Loading: skeleton cards at the final sizes.
- Not in game: an empty state "Not in a game".
- Error: the message and a Retry button (sends Refresh).

## In-game overlays

References: the eleven in-game overlay screenshots (2000x1125). Every widget
is its own small window placed over the game at the reference position and
size. Positions are measured on the 2000x1125 screen and follow the nearest
screen edge: top right widgets keep their distance to the right edge, HUD
widgets keep their distance to the screen center, and everything scales with
the screen height and the UI scale setting. Widget windows are transparent;
panels use a dark fill (#17191E) whose opacity follows the BG transparency
setting. Widgets that follow the minimap are placed for `MinimapScale=2.25`;
they scale with the minimap's size and corner instead of the UI scale. The
loading screen cards lie on League's cards and the item differences on its
scoreboard, so the UI scale does not apply to them either.

| Widget | Place (x, y, w, h) | Shows |
|---|---|---|
| Loading screen | 247, 36, 1643 x 1064, no UI scale | while the game loads, never again once it has started; not in Arena |
| Benchmark box | 1872, 62, 126 x (33 + 18.5 per row) | always, or while dead |
| Settings panel | 1825, 62, 172 x 528 | gear in the benchmark box |
| Objective alert | 840, 143, 146 x 31, 30 more for its close button | for 5 s, from 1 minute before an epic monster spawns; its settings change the size, time and number of reminders |
| Item difference per row | 976, 342, 48 x 357, no UI scale | while the scoreboard is open |
| Item difference of the teams | 974, 226, 52 x 47, no UI scale | with the rows |
| Skill order | 842, 970, 174 x 18 | while a skill point is unspent |
| Trinket reminder | 1219, 1017, 24 x 18 | level 9+ with a Stealth Ward |
| Ultimate timers | 1650, 610, 340 x 18, follows the minimap | Summoner's Rift and ARAM, while an ally's ultimate is on cooldown, unless the portraits are on the left |
| ARAM relic timers | 1730, 880, 180 x 135, follows the minimap | ARAM, before 2:30 |
| Augments / Arena items | 540, 682, 920 x 68 (Mayhem 548, 695, 904 x 67) | while cards with known tiers are on screen |
| Timer panel | 24, 180, 300 x 515 px, not scaled; 323 px high with only the camps, 234 px with only the objectives | Summoner's Rift |

### Loading screen

The cards lie exactly on League's own cards, which differs from the
reference (owner's choice, 2026-12-31): same rows, columns and player order.
There is no panel behind them. Measured on two 2560x1440 loading screens:
cards of 264x480, 308.6px apart and centered on x 996.5, with the rows at y 71
and 617.5. League scales them with the screen height, so they stay centered at
16:10 and 21:9. A team with fewer than five players is centered too.

The blue team (100) is always on top, whichever team the local player is on.
Within a team the cards go by position, top to support. In modes without
positions (ARAM) they follow the game's own player list
(`LiveRoster::players`).

Cards use the Live Game card layout at loading screen size: division at 10,
W - L under it, name at 132 (16px), champion under it, portrait at 196,
mastery at 282, stats under it, damage bars 17px tall 13px from the bottom.
The local player's name has the Riftlight mark in front. Cards have radius 10
and a 2px dark ring between the border and the picture.

The gap between the rows holds the five lane rows, one per column, 37px tall
at y 566: ally portrait, a bar filled to the lane win rate with the rate in
13.5px bold, enemy portrait. They pair players by position, so in role queue
games each one sits between the two cards it compares.

Beside each row, 8px right of the last card, is the panel of that team, "Your
Team" (cyan) or "Enemy Team" (orange red), 136x266: the title in 15px,
"Damage Mix N/10" with ten small blocks, a Physical / Magic / True legend and
a damage donut of 108px with "NN% AD" in its center (physical, magic and true
damage clockwise from the top). It fits the free space of a 16:10 screen. A
4:3 screen has no space beside the cards, so the window ends at the screen's
edge and the panels are cut off.

A "Click to Hide" button of 120x24 above the last column closes the overlay
for that game.

### Benchmark box and settings

The box shows the RIFTLIGHT wordmark in a darker 28px strip; on hover (or
always, with "Hide Settings" off) the Riftlight mark, a lock and a gear. The
panel under the pointer uses the Hover Transparency setting. Rows are 18.5px: label (10.5px bold) and "value / target" (11px),
the value teal at or over the target, gray within 10% under it and red
further under. The player's value is a number from the first second ("0.0",
"0%", level 1); only an unknown target prints "--". CSM uses the exact creep
score from the game's HUD, or the API's value, which counts in tens, when the
HUD cannot be read. GPM counts the gold in hand and the full cost of the
items. CSM and GPM divide by at least one minute. The value stays gray for the
first two minutes, KP also until the team has a kill, and KDA until the player
has a kill, death or assist. The lock lets the overlay windows be dragged; the
gear opens the settings panel.

Settings panel: RIFTLIGHT wordmark with a close button, then BENCHMARKING
(CSM, GPM, KP, KDA, LVL, Always Visible), OTHER OVERLAYS (Item Difference,
Jungle Path, Objective Alerts, Minimap Timers, Ultimate Timers, Skill Order, Trinket
Reminder) and GENERAL (Hide Settings, then the UI Scale, BG Transparency and
Hover Transparency sliders). The reference's "Click Through UI" is left out:
widgets always let clicks through, except on their controls. Rows are 19.5px
with 25x14 switches; sliders are 14px dark blue bars with a blue thumb and the
value centered.

### Small widgets

- Objective alert: monster icon, name and "57s" in 11.5px bold, with a 2.5px
  bar in the monster's color along the bottom that runs out over a dim track
  in the 5 s the alert shows. From over a minute the time reads "1:30". Alerts
  due at the same time show one after the other. The X beside it closes this
  reminder. Small is 0.8 and Large 1.25 times the size of Medium.
- Item difference: one 29px diamond per scoreboard row, 79px apart like the
  rows, in the gap between the teams. Dark blue (#0B2033) when the ally
  leads, dark red (#371616) when the enemy leads, with a 1.7px olive edge
  (#3B392E). One arrow (6 x 9.4px, #52B3FA or #D6374F; two at 3000 and over)
  points to the side with more item value. The difference is under it in 10px
  bold (#6A9DCA or #B3524D) with a dark edge. The blue side is always on the
  left, so on the red side the allies are on the right. A row with a player
  on one side only has no diamond.
- Item difference of the teams: the same diamond at 32px with a 12px number,
  on the top edge of the scoreboard's header, just above the sword between
  the kill scores. It counts every player and has two arrows from 15,000.
  The reference also shows each team's own total beside it; Riftlight leaves
  them out, so the window covers less of the game.
- Both compare the full cost of the items players hold, not their gold: the
  game reports no gold for other players.
- Skill order: a white down chevron (24x15, dark outline) above the level-up
  button of the next ability. The reference also frames the button in gold;
  Riftlight leaves the button uncovered so it stays clickable.
- Trinket reminder: the same chevron over the trinket slot.
- Ultimate timers: a pill with the seconds left above the orb of each ally
  whose ultimate is on cooldown, "~118" while the time is rough. Nothing over
  a ready one.
- ARAM relic timers: four m:ss countdowns at the relic spots on the minimap,
  white with a black edge and no box.
- Augments and Arena items: a box under each of the three offers with the
  champion name and 19px icon, "Tier" and the app's tier shield, and the pick
  rate (red under 1%, teal from 15%, gray in between). ARAM Mayhem boxes have no pick rate. An augment without a
  tier on the champion shows its tier over all champions, with "ALL
  CHAMPIONS" in place of the champion.

### Timer panel

The objective and camp timer panel is a 300px wide window on the left, high
enough for five objectives and every camp (layout below). It shows on
Summoner's Rift when either timer setting is on; its close button turns both
off. Inhibitors can make it scroll; then its right edge takes the mouse too.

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

See "Benchmark box and settings" under "In-game overlays".

### Ultimate timers, skill order, trinket reminder, augments

These are in-game overlay widgets now (see "In-game overlays").

## Settings dialog

References: `settings-app.png`, `settings-league-1.png`, `settings-league-2.png`,
`settings-account.png`, `overlays-list-1.png`, `overlays-list-2.png` and the
five `overlays-customize-*.png`. Measured at 1:1 on the 2560x1392 shots.

```
dialog    1262px wide (window width - 40 when smaller), window height - 78 tall,
          centered, radius 10, shade9, 1px shade6 border
  nav     287px, shade8, 16px padding, right border
          account row: 46px avatar, name 16 bold, "View Details" 12 shade2
          rows 32px, radius 6, icon 18, label 14; selected #353940, semibold
          "LEAGUE OF LEGENDS" label 11 semibold accent, 13px above, 2px below
  header  56px, title 14 medium shade1 at 33px, close 28px, bottom border
  content scrolls, 33px padding, groups 24px apart
```

Groups are `shade8` cards (radius 10, 1px `shade6` border) of rows with 1px
dividers. A row is 69px for a one-line description: title 14 semibold over a
13px `shade2` description (max 540px wide), the control on the right, 20px
side padding. A row whose switch is on is tinted `row_on`. Section titles
are 14 semibold, 16px in and 8px above their group.

Controls: the switch is 42x24 (track `toggle_on` / `toggle_off`, knob 16px
`online` when on, 13px `toggle_knob_off` when off). Pills are 38px tall on a
`pill_track` track with 4px padding and radius 8; the selected pill is `shade0` with dark text. Dropdowns are 36px,
`shade6` with a `MENU_HOVER` border and an 8px radius. Plain buttons ("Open Build Folder") are
36px `shade6` with `shade1` text.

Tabs:

- App: the games card (one League of Legends tile, "Enabled" in `online`),
  language and the overlay master switch, Riot API (region, key, crawler),
  About (version and changelog, support, settings file, data sources, legal
  notice).
- League of Legends: "Accounts" (22 bold) with 290x138 tiles of the accounts
  seen on this computer (68px icon over a dimmed copy of itself, a 2px border
  and a 2px gap around it, Riot ID below),
  Builds Importing, Build Source, auto accept, saved builds (opens the
  override folder).
- Overlays: first a group with the "Enable overlays" switch row
  (`overlay.enabled`, the same switch as in App), since the cards only pick
  which overlays show. Then 290x340 cards, 16px apart, 3 per row: 186px preview, title 16
  semibold, description 13 `shade2`, then a 36px "Enabled" (`enabled_fill`,
  `online` text) or "Disabled" (`shade6`) button and "Customize"
  (`#242A2B`). Customize replaces the card with its options panel (`shade8`,
  12px padding, 32px close button). The previews are drawn with elements and
  Data Dragon icons, not screenshots.
- Account: profile card (47px banner, 64px avatar in a 4px `shade9` ring,
  name 20 bold beside it, a box in `info_box` 24px in with Riot ID,
  level, region, PUUID masked until Show Details and last login, 36px
  buttons), App Data (folder tiles 162x120) and League Accounts (rows 16px
  title, 36px red Forget). Section cards have 20px padding, a 16px title,
  a 13px subtitle and a full-width divider under the header.

The reference's Blitz account, sign out, payment, sessions and transaction
parts have no Riftlight equivalent and are left out.

## Setup dialog

Riftlight's own design (Blitz has no first-run setup); it reuses the
Settings dialog's parts. `views/onboarding.rs`, demo page `onboarding`.

- Frame: 660px wide, at most 860px high and fixed at that height (or the
  window height minus 39px margins, at least 400px), so the footer does not
  jump between steps. `shade9` fill, card radius, over the dimmed app.
- Header: "Set up Riftlight" and a close button (same as skipping).
- Step tabs: Your account, Champ select, In game, Player search. The
  current tab has primary text and a 24x3 `accent` bar under it; finished
  steps show a check icon. Tabs are clickable.
- Scene: a 248px example of what the step changes, drawn with the real
  components (profile header, rune and item rows, overlay panel, search
  row). It follows the switches below it: a part whose setting is off
  fades to 0.25 opacity.
- Body: the step's settings as Settings rows (`toggle_row`, `pills`), with
  the on-row tint. The account step lists regions as a 4-column grid like
  the language dialog; the search step has the masked API key input and a
  link to the Riot developer portal.
- Footer: "Skip setup" (last step: "Skip this step") as a ghost button on
  the left; Back and "Continue" (last step: "Finish setup") on the right.
- Escape and backdrop clicks do not close it. Closing shows an info toast.

## Small dialogs and support

- Language (`dialog-language-selector.png`): 600px, 24px padding, 4 columns
  of 126x48 cells 15px apart; the current locale has a `shade6` fill, a check
  mark and semibold text. Locales with several regions show a small region
  tag.
- Changelog (`dialog-changelog.png`): 800x714, `shade9`, 22px bold title,
  156px release list (semibold versions, "Latest" in `blue`, age below) with
  a 7px scroll mark when the list is longer than the dialog, notes with 26px
  section headings behind a tinted 28px icon, 16px note headings and 15px
  medium body text.
- Feedback (no reference shows a form): 640px, kind pills, title and details
  inputs, "Include app version and system" switch, Cancel and "Open in
  Browser". It opens a new GitHub issue with the text filled in; Riftlight
  sends nothing.
- Search (`dialog-search.png`): 680px, 16px from the top, a 56px `#181A20`
  input row (22px icon, 16px text, "0 / 3" 13 bold), `shade9` body, 11px
  labels, 40px result rows with 32px portraits and 20px chips (12 semibold
  `shade2`) 4px apart.
- Support (`support.png`): Riftlight's mark in a 190px glow, "Support" 48px
  regular, a 24px semibold line, then two 312x237 `menu_surface` cards 16px
  apart (80px `shade6` icon tile 41px from the top, 24px title, 16px medium
  subtitle): Report a Bug and Project Page.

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
| Deepest well (overlay base) | `shade10` | `#07090E` |
| Cards, panels, sidebar | `shade8` | `#15181E` |
| Card border | `card_border` | `#1C1F25` |
| Top bar | `nav_bar` | `#101318` |
| Wells inside cards | `shade7` | `#16181D` |
| Dropdowns, chips | `shade6` | `#1D1F26` |
| Row hover, menu borders | `shade5` | `#2E3138` |
| Scrollbars, strong outlines | `shade4` | `#53575F` |
| Primary text | `shade0` | `#EBECF0` |
| Secondary text | `shade1` | `#AFB1B6` |
| Labels, inactive tabs and nav icons, table headers | `shade2` | `#999CA3` |
| Hints, placeholders (at 75%), disabled, "--" | `shade3` | `#787C87` |

### Accent and semantic colors

| Role | Token | Value |
| --- | --- | --- |
| Selected tab bar, selected nav bar, focus ring | `primary` | `#F5003D` |
| Primary buttons, left end of the gradient | `primary_from` | `#FF005C` |
| Primary buttons, right end of the gradient | `primary_to` | `#FF0027` |
| Primary button hover | `primary_hover` | `#DE4A5E` |
| Positive deltas, high WR | `win` | `#30D9D3` |
| Negative deltas, low WR | `loss` | `#E44E4E` |
| Page player's values, countdown warning | `yellow` | `#FCD600` |
| Victory, LP gains, key insights label, build titles | `turq` | `#00F0E5` |
| MVP games | `mvp` | `#FFC562` |
| Blue team name and damage bars | `blue` | `#00B0FF` |
| Defeat, red team name and damage bars | `red` | `#FF3900` |
| Second place in Arena | `arena_second` | `#BA65C6` |
| Magic damage segment | `ap` | `#7E88F7` |
| Physical damage segment | `ad` | `#FF5757` |
| True damage segment | `true_dmg` | `#EBECF0` (same as `shade0`) |
| Dashed micro bars under pick rate | `bar` | `#30D9D3` (same as `win`) |
| Remake / neutral result | `shade3` | `#787C87` |

Result tints on match cards: mix the result color into `shade8` at 10% at the
top left and fade it to `STATS_CARD` at the right. The border has 5% opacity,
35% on hover.

KDA colors (`theme::kda_color`) get warmer the higher the KDA is: `#828790`
below 2, `#978D87` from 2, `#C4A889` from 3.5, `#DEAF78` from 5, `#E6A850`
from 7, and `#FF9417` from 10 and for games without a death. A win rate
around 50% is `tier_4`.

### Settings controls

| Role | Token | Value |
| --- | --- | --- |
| Switch knob on, "Enabled" text, online dot | `online` | `#00E600` |
| Track of a pill group | `pill_track` | `#20232A` |
| Switch track on | `toggle_on` | `#0F5016` |
| Switch track off | `toggle_off` | `#32353B` |
| Switch knob off | `toggle_knob_off` | `#73777F` |
| Overlay card "Enabled" button | `enabled_fill` | `#0C3412` |
| Settings row whose switch is on | `row_on` | `#141E1D` |
| Fields box of the account card | `info_box` | `#181C22` |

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
| Q | `key_q` | `#FF5F00` |
| W | `key_w` | `#00F0E5` |
| E | `key_e` | `#00B0FF` |
| R | `key_r` | `#FCD600` |

### League Classic card

| Role | Token | Value |
| --- | --- | --- |
| Parchment background | `classic_parchment` | `#F1E2B8` |
| Frame and boxes | `classic_frame` | `#C98A35` |
| Body text | `classic_ink` | `#3A2A15` |
| Section titles | `classic_title` | `#660000` |
| Skill table header and taken cells | `classic_navy` | `#071D2B` |
| Offense tree | `mastery_offense` | `#8E1E16` |
| Defense tree | `mastery_defense` | `#1C4F8F` |
| Utility tree | `mastery_utility` | `#3D7A1F` |

### Overlay panel

| Role | Token | Value |
| --- | --- | --- |
| Panel fill | `overlay_bg` | `shade10` at 75% opacity |
| Panel border | `overlay_border` | `#FFFFFF` at 15% opacity |
| Text outline | `overlay_text_shadow` | `#000000` at 60% opacity, 1px |

## Content pages: League Classic, augments, articles

References: `league-classic-*.png`, `aram-mayhem-augments-*.png`,
`arena-augments-tier-list.png`, `articles-*.png`, `article-guide-detail.png`,
`new-dawn-article.png`. All sizes are reference pixels in the 1056px column.
Code: `views/classic.rs`, `views/augments.rs`, `views/articles.rs`, shared
pieces in `views/content_ui.rs`.

### Header

48px emblem square (1px `CLASSIC_GOLD` border, Riftlight's own glyph), then
a 20px bold title, a 13px secondary description and, on the tier lists, a
13px semibold "Data for patch" line. The reference's share link button is
left out.

### League Classic

- The page body starts 28px below the header.
- Champions: 11 columns of 96px cells, 15px row gap. Portrait 82px with a
  1px `CLASSIC_GOLD` frame and 2px dark gap, 8px above the name; name 12px
  semibold on 16px lines, centered.
- Items: 16 columns of 66px cells, 8px row gap. Icon 60px in the same frame,
  6px above the name; name 12px semibold on 16px lines, a word that is wider
  than the cell is cut to fit and ends in "...". Order: total
  cost, then name. Hover card: 350px wide, square corners, 1px gold
  border, `shade10` fill, 46px framed icon, 16px semibold name, cost in
  `CLASSIC_PRICE`, 13px medium description on 16px lines in game colors with
  small stat icons, "Builds from" with 20px component icons.
- Masteries: a parchment panel (`PARCHMENT`, 2px `PARCHMENT_EDGE`, 24px
  padding). Left column 212px: light 36px search, points per tree, "Points
  Available", Reset, help box. Three 446px tree columns (dark at the top to
  red, blue or green) in a 3px near-black frame, six rows of four 48px slots.
  Slots that can take a point (or have one) get a 2px `ONLINE` border; rank
  badge "0 / 4" (16px, `ONLINE` text and border on near-black) at the bottom
  right. Unspent masteries that cannot take a point use the grey icon.
- Runes: parchment panel. Left 166px: slot filter dropdown, light 30px
  search, rune list (50px rows). Board 656x437 with the client's painted
  board, 27 stone hexagon slots (46x53: marks red, seals olive, glyphs blue)
  and three glowing quintessence glyphs, all Riot's art. Until a file is on
  disk, flat drawn shapes stand in. "Clear Runes" at the bottom right.
  Right: "Statistics", one joined list with 44px rows.

### Augment tier lists

Search (36px, `AUGMENT_CARD` fill, `MENU_HOVER` border) across the column;
Arena narrows it to 505px and puts the Group segmented filter after it
(All Augments, Prismatic, Gold, Silver). One section per rarity: 20px title
in `AUGMENT_PRISMATIC`, `AUGMENT_GOLD` or `AUGMENT_SILVER`, 13px description,
then cards in four 252px columns with 16px gaps. Card: `AUGMENT_CARD` fill,
10px radius, 72px icon, 15px semibold name, 12px description in game colors
with small stat icons,
up to five 30px top champions (click opens the champion's mode build). The
tier is the shared 19px shield with the letter (S to D), 30px in from the top
right corner.

### ARAM Mayhem update

Four 42px section buttons (New Augments, Removed Augments, Headliners,
Audition Missions), 12px above the first section. With none chosen every
section shows; clicking one shows
it alone, clicking it again shows all. Cards reuse the augment card with a
NEW (`MARKUP_CRIT`) or REMOVED (`REMOVED`) label and a 12px grey description.
Headliner cards: 56px icon, 16px name, 12px semibold summary, 12px
description, MISSIONS label when the band has
missions. Superstar Rank card has a `MARKUP_CRIT` border and five milestone
columns; each band card lists missions (tier count badge) and rewards with
Fame.

### Articles

- List: the grid is inset 10px on both sides; three columns of 335px cards,
  16px gap, 30px row gap. Cover 167px high, 8px radius, a 24px League badge
  on a dark gold fill at the top left. The text below is inset 11px: age 11px
  uppercase hint; title 18px semibold, two lines; description 14px on 19px
  lines, two lines.
- Detail: centered breadcrumb, 28px bold title, author and date, "Source"
  line with a link to the original, 528px hero image with a 2px border and 14px radius. Below,
  a 150px table of contents (level 2 headings) and a 720px body: 15px text
  with 25px lines, 19px bold headings, bullets, quotes, images, video cards
  and embedded build blocks. A bold or linked champion name starts with a
  22px portrait. A video card shows YouTube's thumbnail with a 67x47 play
  button and opens the video in the browser. A build block has the full rune
  page at 75%, the build patch, core items (48px), the item build path and
  situational items (28px), and the champion's splash art at the right.

## Screens and their references

| Screen | Reference |
| --- | --- |
| App shell (title bar, nav row, menus) | Every shot; `menu-*.png` for the menus and switchers |
| Home / profile | Website profile, desktop profile image |
| Match history row | Website profile, desktop profile image |
| Match detail / post-match | Website match detail, desktop coaching image |
| Champion select build panel | Desktop builds image, website build card |
| Champion select ban phase | Desktop ban suggestions image |
| Champion build page | Website Ahri and Thresh build pages |
| Matchups | Website counters page |
| Tier list | Website tier list, desktop tier list image |
| One tricks, pro builds | Website one tricks, desktop pro builds images |
| Live game | Live game screens (Summoner's Rift, ARAM Mayhem, Arena) and the in-game overlay screenshots |
| Overlays and timers | Desktop overlay images |
| Settings | no reference found |
| League Classic, augments, articles | Desktop `league-classic-*`, `*-augments-*`, `articles-*`, `article-guide-detail`, `new-dawn-article` images |
| Loading, empty and error states | no reference found |
