# Riftlight website

GitHub Pages publishes [Riftlight](https://hideoneric.github.io/riftlight/) from the root of the
`gh-pages` branch of [hideoneric/riftlight](https://github.com/hideoneric/riftlight).
Open `index.html` to preview the site. It needs no build or package install.
Keep `.nojekyll` at the root so GitHub serves the static files directly.

## Releases

When publishing a new [Riftlight release](https://github.com/hideoneric/riftlight/releases/latest),
update the version, installer URLs, file sizes, and changelog in `index.html`.
Push the changes to the app repository's `gh-pages` branch to publish them.

## Assets

The logo, lettering, palette, and demo screenshots come from Riftlight.
`motion.js` draws the light trails in WebGL 2 and uses the scroll position to reveal champion select.
Browsers without WebGL use a still frame in `assets/orbit.webp`. Reduced motion skips the pinned transition.
The browser loads the rune icons and map from Riot's [Data Dragon](https://developer.riotgames.com/docs/lol#data-dragon).
It loads the rank and objective icons from [CommunityDragon](https://www.communitydragon.org/), as Riftlight does.
Riot Games owns the League of Legends artwork.
The [Inter license](assets/fonts/OFL.txt) accompanies the local font.
