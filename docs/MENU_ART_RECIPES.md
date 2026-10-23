# Menu art recipes

The menu ships no original art. When it starts, it reads the player's own
Worms 2 files and derives every image it shows with the recipes below.
Nothing derived is written back to the game folder or committed to this
repository.

The recipes run on a background thread while the title screen loads, and take
about half a second. Each one is a plain pixel operation on the decoded
source, so it is a pure function of the player's files.

| Code | What it does |
| --- | --- |
| `crates/w2-client/src/menu_art/recipes.rs` | The pixel operations and recipes |
| `crates/w2-client/src/menu_art/frontend.rs` | Reads `frontend.exe` bitmaps and runs the recipes |
| `crates/w2-client/src/menu_art/sprites.rs` | Decodes the battlefield's sprites |
| `crates/w2-client/src/desktop/menu/art.rs` | Turns the results into textures, and decodes weapon icons |
| `crates/w2-client/src/desktop/menu/bitmap_text.rs` | Packs and draws the bitmap title font |

## Sources

| Source | What the menu takes from it |
| --- | --- |
| `frontend.exe` BITMAP resources (language 2057, then 1033, then any) | Parchment, title flag, mascot icons, framed cards, nation flags, icon strips |
| `Data/Gfx/Gfx.dir` | Worm animations, weapon icons, explosions, clouds, the title font |
| `Data/LEVEL/<theme>/LEVEL.DIR` | Theme soil, grass, sky, background, debris, objects |
| `Data/Water/<colour>/Water.dir` | Wave strips and water fill |
| `Data/Wav/Effects`, `Data/Wav/Speech/<bank>` | Explosion, splash and battle-start sounds, and speech. The gentler interaction sounds (focus, select, back, tabs, values, switches, dialogs) are synthesised in code: `desktop/menu/synth.rs` |
| `music/TrackNN.ogg` (or the player's music-file rule) | Menu music, track 3 |

## Conventions

- An **image** is RGBA, 8 bits per channel. A **mask** has one bit per pixel:
  1 keeps the pixel, 0 clears it.
- **Luma** of a colour is `0.2126·R + 0.7152·G + 0.0722·B`, on 0–255
  values with no gamma conversion.
- A **disk of radius r** is every offset `(dx, dy)` with `dx² + dy² ≤ r²`.
- **Dilate(r)** keeps a pixel if any pixel under the disk is kept. **Erode(r)**
  keeps a pixel only if every pixel under the disk is kept, and pixels outside
  the image count as cleared. **Open = dilate(erode)**, **close =
  erode(dilate)**.
- **Drop small regions(n)** flips every 8-connected region of equal mask
  value with fewer than `n` pixels. This works on both values, so it removes
  stray kept specks and fills pin-holes.
- **Feather** sets alpha to 255 × the mean of the mask over the 3×3 window,
  clipped at the image edge, and never raises the source alpha. Edges get one
  soft pixel.
- **Trim** crops to the bounding box of pixels with alpha above 0.

## Recipes

### `paper`: plain parchment

Bitmap 249, 630×360. Crop to x 6–623, y 0–353 to remove the shaded left,
right and bottom edges. Panels and cards stretch it to cover themselves. If
it were tiled instead, the shaded edges would show as stripes at the seams.

### `logo`: the WORMS:2 flag

Bitmap 333 is the parchment page with the coloured flag; 249 is the same page
without it.

1. Mask: keep a pixel when its largest per-channel difference from 249 is
   over 24, unless it is only shadow. A pixel counts as shadow when its three
   channel ratios to 249 (`333 / 249`, per channel) are within 0.15 of each
   other and their mean is between 0.45 and 1. That means the parchment has
   been evenly darkened. Outlines and bullet holes are darker than 0.45, so
   they are kept.
2. Close(2) to seal the gaps inside the flag.
3. Drop small regions(800) to remove parchment grain and fill holes.
4. Erode(1) to pull the edge off the soft shadow fringe.
5. Apply the mask with feather, then trim. The result is about 403×324.

The menu draws its own drop shadow in place of the flag's baked one, which
the recipe removes along with the parchment.

Use the per-channel maximum, not luma, for the difference. The cloth is white
and the parchment yellow, so they differ mostly in blue. Luma weights blue at
7%, and a version that used luma lost most of the cloth.

### `s<id>`: mascot stickers

These are red worm icons drawn on parchment:

| Icon | Bitmaps |
| --- | --- |
| Helmet worm at a computer | 211/218 |
| Question-mark worm | 212/219 |
| Worm with a bone | 216/217 |
| Medal | 262/264 |
| Trophy | 265/266 |
| Human/computer pills | 270–273 |
| Worm with a question-mark box | 334/335 |
| Network ring | 242/440/442 |
| Satellite | 438/439/446 |
| TCP/IPX pills | 443–449 |
| Back arrow | 451/452 |

Each pair is the frontend's normal and highlighted state; the menu swaps to
the second on focus.

1. Mask: clear where `G − B > 26 and G > 97 and R > 128`. That is warm,
   bright yellow, which the red, pink, white and grey art never is.
2. Open(1), then close(1).
3. Drop small regions(60).
4. Apply the mask with feather, then trim.

`s262grey` is `s262` converted to luma grey. Locked missions use it.

### `wormStrip`: the team-editor worm line-up

Bitmap 230, 518×88. Crop 6 px from every side to remove the red frame, then
apply the sticker recipe.

### `strip340`, `strip341`, `strip244`: icon strips

Clear pixels that exactly match the key colour:

- purple `#800080` for 340 (22×18 cells) and 341 (44×18 cells);
- magenta `#ff00ff` for 244.

### Nation flags

The menu draws nations 1–49 as vector flags in code
(`desktop/menu/flags.rs`), not from these bitmaps. Each design is a short list
of layers (stripes, blocks, bands, discs, stars and emblem outlines) painted
into the flag's rectangle, so flags stay sharp at any menu size. They show
today's national flags; complex emblems are simplified (Spain without its
arms, Portugal's sphere as a ring and shield). Nation *n* follows the original
order: 0 Unknown, 1 United Kingdom, then string 391 + *n* (2 Argentina to 49
United States of America).

Nations without a vector design (0, Unknown) fall back to the original cells:
bitmaps 394 (30 cells) and 395 (22 cells) are strips of 44×36 cells with no
key. Nation *n* is cell *n* of 394 when *n* < 30, otherwise cell *n* − 30 of
395.

### Used as they are

These need no recipe:

- 227 (help page);
- 231, 233/234 (door card, shut/open), 235–239, 256–258 (framed menu cards);
- 275/278 (Cheese preview frames, for mission briefings);
- 323/324.

### Title font

Titles, headings and buttons can use the game's Medium white font,
`data\fnt\medwht1.fnt` in `Gfx.dir` (24-pixel cells, 160 glyphs). It is
decoded with the in-match font reader and packed into one texture: glyph *i*
sits in column *i* mod 16 and row *i* div 16 of a grid, with one transparent
pixel around each glyph. Each pixel keeps its own colour from the font (white
with dark anti-aliasing), and index 0 is transparent.

The texture is sampled nearest-neighbour. Each font pixel covers a whole
number of screen pixels, chosen so its 15-pixel capitals match the 0.7 em
capitals of Lilita One at the requested size. The menu's outline, drop and
colour styles tint the glyphs. Text containing a character the font does not
map, or anything outside ASCII, uses the system face. Body text always uses
the system face.

Settings → Display → **Menu titles** picks between this font and the system
face. By default the menu uses the system face; the game font is opt-in.

## Battlefield sprites

The live battlefield behind the menus uses the in-game sprites unchanged:

- **Packed sprites** (worms, effects): `sprite::SpriteEnvelope`,
  `sprite_layout::SpriteLayout` and `sprite_decode::SpriteDecoder`, with the
  sprite's own palette.
- **Weapon icons and theme textures**: `image::ImageRecord`. Palette index
  *k* is triplet *k* − 1, and index 0 is transparent.
- **Theme backgrounds and waves**: `theme_sprite::PlainThemeSprite`.
- **Theme debris**: unpacked theme sprites.

How the battlefield is put together (`desktop/menu/diorama`):

- The view is about 480 game pixels tall, scaled up by a whole number with
  nearest-neighbour sampling.
- The sky is the theme's 8-pixel-wide gradient strip, stretched over the view.
- The island is a heightmap of four summed sines, filled with the soil
  texture. The top edge is drawn column by column from the left 64 columns of
  the grass strip, and four theme objects are planted behind the surface.
  Explosions punch holes in this layer, and worms stand on its alpha.
- Water is staggered rows of the wave strip over the fill tile. Two rows sit
  behind the island and three in front.
- Animations step at 50 Hz, the original's rate. Ping-pong sprites play
  forward and then back.

## Edge cases

- **Other languages.** Bitmaps are read from language 2057, then 1033, then
  whichever language the executable has. The logo recipe needs 333 and 249
  from the same file.
- **Missing resources.** If a recipe's source is missing or malformed, the
  menu draws nothing in its place and stays usable with plain panels. Without
  the title font, titles use the system face.
- **Determinism.** The recipes are pure functions of the source bytes.

To inspect the results on your own machine, run:

```sh
W2_MENU_ART_ROOT=/path/to/worms2 W2_MENU_ART_OUT=/tmp/menu-art \
    cargo test -p w2-client --lib derive_from_installation -- --ignored
```

This writes raw RGBA files under `/tmp`. Never commit them.
