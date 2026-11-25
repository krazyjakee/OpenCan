# Player guide

This guide takes you from an original Worms 2 installation to an offline match,
then covers controls, editors, missions, networking, replays and where your
files are kept. If something goes wrong, see the
[recovery guide](RECOVERY_GUIDE.md); for platform limits, see the
[support matrix](SUPPORT_MATRIX.md).

The client reads your original game data and never writes to it. It ships no
original artwork, audio or executables.

## Supported original data

You need your own copy of the original Worms 2 data. The minimal set is these
files, under their original directory names:

- `Data/Gfx/Gfx.dir`
- `Data/land.dat`
- `Weapons/Worms.wep`

No original executable, launcher, DLL or Wine prefix is needed. The reference
installation is the English GOG release; retail CD layouts and other language
editions are untested. Folder and file names are matched without regard to
case; case collisions and symbolic links are rejected. Text is read as
Windows-1252.

The four supplied option/weapon scheme pairs (Tournament, Worms, WormsDC and
WormsUtd) and the frontend defaults with `Worms.wep` all work in the normal
setup.

The original menus are drawn from the original frontend artwork, taken from the
first of these that exists:

1. `Data/Frontend/frontend-menu-2057.w2ui` in the data folder.
2. A cached copy in your settings folder.
3. A one-time import from `frontend.exe`, if present.

Without the artwork the client shows plain functional menus, with a message and
a retry button in Settings.

### Choosing the data folder

Start the client with the folder on the command line:

```sh
./w2-client --asset-root /absolute/path/to/your/original-data
```

`--help` prints usage. The only option is `--asset-root`, whose path must be 1
to 4096 characters long.

The client remembers the last folder it accepted, however you chose it, in
`data-folder-v1.conf` in your user settings folder. Without `--asset-root`, it
checks that folder first, then a few fixed places, in order, starting with
`./game` and `./Worms2`:

- **Linux:** `~/Games/worms2`, `~/Games/Worms2`, `~/Games/Worms 2`,
  `~/Games/worms2/game`, then `Worms 2` in the two usual Steam library folders.
- **Windows:** `C:\GOG Games\Worms 2`, then `Worms 2` under GOG Galaxy and
  Steam in `Program Files (x86)`.
- **macOS:** `~/Games/Worms 2`, `~/Games/worms2`, `~/Games/Worms2`.

It never searches subfolders, and a folder is accepted only if its terrain and
graphics files actually load. The status line then reports whether every
required file is present and readable, and notes when the graphics archive
differs from the tested English GOG release.

Until a folder is accepted, the menu shows a Welcome screen with
**Locate game…**, a folder field and **Quit** (with Classic menus, the Home
screen offers **Locate game…**, **Exit** and **Help**). **Locate game…**
opens your system's file dialog: choose the game's `.exe` file (for example
`FRONTEND.EXE`) and its folder is inspected. The executable is never opened or
run. To type a path instead, enter it in the Welcome screen's folder field and
choose **Inspect** (Classic menus: expand **Type the folder path instead** on
Home, or use **Settings → Data and controls**, and choose **Inspect folder**).
Cancelling the dialog keeps the current folder. Once the data loads, the
title screen follows. The first time you pass it, the menu asks which
controls you want (see [Controls](#controls)).

## The menu

The menu runs over a live battlefield built from your own copy of the game.
Mouse, keyboard and controller all move the same focus:

| | Keyboard | Controller | Mouse |
| --- | --- | --- | --- |
| Move | Arrows / WASD | D-pad / left stick | Hover |
| Select | Enter / Space | A | Click |
| Back | Esc / Backspace | B | Right-click |
| Change a value | ← → | ← → | Wheel or the arrows |
| Switch tab | Q / E | LB / RB | Click the tab |
| Context action | X | X | |
| Start battle | F1 | Y / Start | |

The prompts at the bottom of the screen follow whichever device you used
last. On the title screen, clicking anywhere away from the start button drops
a bomb on the island (there is no on-screen hint).

Settings → Display → **Classic menus** brings back the original screens. On
the original Settings page, **Modern menus** returns to this menu.
Settings → Display → **Menu titles** draws titles and buttons in the game's
own lettering (**Game font**) or in a font on your computer (**System font**).

The steps below describe the original screens; the modern Play screen offers
the same choices.

The Play screen remembers your last battle setup between launches: the teams
in the roster, worms per team, wins needed, the option and weapon schemes
(rule edits included, shown as **Custom**) and a generated landscape. It saves
whenever these change, on either set of screens, and restores them the next
time you open Play. A team deleted from your library is left out. Hand-drawn
and imported landscapes are not remembered. In the Workshop, **Apply** on the
option or weapon editor makes that scheme the one your next battles use.

## First offline match

1. Start the client and, if asked, choose **Locate game…** on the Home screen.
2. From the Home screen choose **Play**, then **Local hotseat setup**. With no
   saved teams the client supplies **Player 1** and **Player 2**; an empty
   saved library offers **Create starter teams**.
3. Choose rules. **Use ordinary defaults** uses the full frontend options and
   your installation's weapon file. **Use preview preset** is a calm
   two-weapon match without hazards. Neither changes your installation.
4. Set 1 to 8 worms per team, the starting team and the grenade fuse. A
   decimal seed repeats a match exactly; leave it blank for a new one.
5. Choose **Start match**.

For a quicker start, Home also offers **Quick 2 Player**, **Quick 1 Player**
(against an easy computer team) and **Computer vs computer**.

Results shows the winner or a draw and the seed. **Rematch with same seed**
replays the same start, **Rematch with this seed** takes another seed, and
**Back** returns to Setup. A series is won at two round wins.
**Full report** opens the statistics: ranked **Teams** and **Worms** in four
column groups, **Awards**, every completed **Round** with its seed, and the
weapon **Supplies** carried between rounds. **This round** and **Whole game**
switch between the last round and the series totals.

### Teams, schemes, terrain and computer players

- **Teams.** **Library → Teams** and **Setup → Teams** open the same editor:
  team name, eight worm names, computer skill and speech bank. Select up to six
  teams and choose **Use selected teams in setup**. **Add legacy teams**
  imports an original team pool.
- **Computer players.** In Setup, right-click a team or press **F2**, choose
  **Computer**, then Easy, Good, Hard or a skill from 1 to 100. Computer turns
  ignore human input; pause, the match menu and replay still work.
- **Schemes.** The options and weapons editors change your own copies, never
  the original files.
- **Terrain.** **Setup → Terrain** opens the terrain browser and editor.
  **Apply terrain to setup** commits; **Cancel terrain edits** keeps the
  previous choice.
- **Saved setup.** **Save setup profile** and **Restore saved setup** keep a
  complete Setup between runs.

## Controls

The first time you pass the title screen, the menu asks for **Classic
controls** or **Modern controls** before Home. **Classic controls**, the
default and what **Skip** chooses, is exactly the original game's keys,
shortcuts and mouse. **Modern controls** is the original Worms 2 keyboard,
WASD beside the arrows, and the mouse for aiming, firing, picking worms and
moving the camera. Change either any time under **Settings → Controls**.
Controls you already changed in Settings are kept and the question is not
asked. Controls you saved before Modern controls existed are kept as they
were; choose a preset to switch.

| Action | Keyboard | Modern mouse | Controller |
| --- | --- | --- | --- |
| Walk | Left / Right (Modern also A / D) | | D-pad or left stick |
| Aim | Up / Down | Point at the target | D-pad or left stick |
| Forward jump | Return; press again during the wind-up for a backward jump | | South |
| Vertical jump | Backspace (Modern also S); press again before take-off for a backflip | | East |
| Charge and fire | Hold and release Space | Hold and release the left button | Right trigger |
| Previous / next weapon | Q / E | | Shoulders |
| Weapon category | F1 to F12 (next weapon in that category) | | |
| Weapon menu | Right mouse button | Right button | |
| Choose a map target | Left mouse button | Left button | |
| Fuse or animal count | 1 to 5 directly; F cycles | Middle button cycles | Left trigger |
| Low / high grenade bounce | Minus / Plus | | |
| Skip turn | X | | North |
| Pause | P | | Start |
| Select worm (when the rules allow) | Tab | Mouse wheel | |
| Move the camera | Move the mouse | Rest the pointer at a screen edge | |
| Centre on the active worm | Home | | |
| Name and health labels | Delete (cycles both, health only, none) | | |
| Action replay | R | | |
| Chat | Backtick (the key left of `1`) | | |
| Match menu | Escape | | |

- **Modern mouse.** The battlefield shows your team's pointer. Once the
  pointer moves over the battlefield, the crosshair turns towards it, and a
  pointer well behind the worm turns it round with a short step. Mouse aim
  works with every weapon that shows a crosshair: the launched and thrown
  weapons, the guns, the Ninja Rope (before it is fired), Kamikaze, the Blow
  Torch and the Baseball Bat. Weapons with set positions or a limited arc
  (Kamikaze, Blow Torch, Bat, Mortar) take the position nearest the pointer. Pressing an
  aim or walk key, or the stick, hands the worm back until the pointer moves
  again. Mouse aim does not commit you to your worm, so the crosshair
  follows the pointer straight away and you can still scroll or press Tab to
  choose another worm. Walking or the aim keys commit you, as in the
  original, so while you can still choose, a pointer behind the worm waits
  for a left click to take the worm and turn it round; that click does not
  fire. While a weapon waits for a map target, the left button chooses the
  target, and the next left click fires. Each wheel notch selects the next
  worm, whichever way the wheel turns, because the original game has no
  previous-worm command. With edge scrolling, dragging no longer moves the
  camera. **Mouse aims**, **Wheel selects worm** and **Edge scrolling** each
  have their own switch under **Settings → Controls**; with all three off the
  mouse works as in Classic. The mouse only plays over the battlefield; clicks
  elsewhere stay with the interface.
- **Classic mouse.** As in the original, the battlefield shows no pointer and
  moving the mouse moves the camera the same way, with or without a button
  held. A small nudge leaves the camera alone unless you moved it a moment
  ago. The weapon panel, a map target, chat and the match menu take the mouse
  instead.
- **Pointer in the window.** During play, with either preset, the pointer
  stays inside the window, so edge scrolling works, the Classic mouse keeps
  moving the camera at an edge, and a click never lands outside. Pausing, the
  match menu, Settings or switching to another program lets it go. macOS
  cannot hold the pointer in a window, so there it stays free.

- **Remapping.** **Settings → Controls** holds one map covering keyboard,
  mouse and controller. Apply validates the whole map:
  duplicate inputs and the reserved navigation inputs (Escape, Tab, Enter and
  the controller's Select) are rejected. Cancel discards unapplied edits.
  Every action can have a second key; shortcuts take one.
  **Classic game controls** restores the default original layout, and **Modern
  game controls** switches to the WASD-and-mouse preset.
- **Grenade bounce.** Minus and Plus set the active worm's bounce for weapons
  with a variable bounce: Grenade, Cluster Bomb and Homing Cluster in the
  supplied schemes. Banana Bomb, Super Banana Bomb and Holy Hand Grenade keep
  their fixed bounce. The choice fires nothing, spends no ammunition, works
  while charging and stays with the worm across turns; new worms start on low.
- **Weapons.** The weapon panel shows categories 1 to 12. A weapon is
  selectable once its delay has expired. Opening the panel cancels an
  unfinished charge.
- **Targets.** There is no mouse-following target cursor. While a weapon waits
  for a target, click the map to choose it.
- **Match menu.** Sudden Death, Draw Game and Quit each ask for confirmation,
  defaulting to No. Quit returns to Setup. With the modern menu, the match
  menu takes its style and controls, and Back closes it.
- **Surrender.** Choose Surrender in the weapon panel or the accessible
  **Surrender team** action. It takes effect immediately.
- **Cheats.** In a local match that is not a mission, type `**`, a word and
  `**`, then press Backspace: `backflip`, `suicidebomber`, `godmode`,
  `sheepheaven`, `supershopper`, `redblood` or `highjump`. `*** OK ***`
  confirms the word, and the cheat lasts for the rest of the match. While a
  word is being typed its letters do not move, pause or replay; Backspace
  still jumps, as in the original. Online matches and missions ignore cheats.
- **Safety.** Losing window focus, pausing, opening a menu, rebinding or
  disconnecting a controller cancels held controls; a charged shot never
  fires on its own.

### Controllers and Steam Deck

Controllers are read natively through gilrs. In menus, the D-pad or left stick
moves focus, South activates and East goes back; a held direction repeats
after about 400 ms and then every 100 ms. The controller that navigated the
menus takes gameplay input, so another pad cannot interrupt it. If a controller
disconnects, keyboard and mouse keep working, and **Retry controller input** in
Settings reconnects without leaving the match.

On Steam Deck, use Steam Input's standard gamepad template. Steam+X opens the
on-screen keyboard for text fields; seeds are optional and team editors offer
**Randomize**, so a match never needs typed text. At 1280×800 the menus use
1× scale and are centred, and the match HUD stays anchored to the screen
edges. After a suspend longer than five seconds, a local match resumes where
it stopped instead of catching up. The client has not yet been tested on a
physical Deck.

## Accessibility

- **Screen readers.** On Linux, Orca reads Setup, the match HUD (health,
  wind, time, aim, charge and fuse), turn announcements and Results.
- **Keyboard only.** Setup, Start, the HUD and the return to Setup are
  reachable by keyboard at 640×480 to 1280×800, at 100% and 200% UI size.
- **UI size and zoom.** UI size and world zoom are separate settings, and
  neither affects gameplay.
- **Colour.** Turns name the team and worm, so colour is never the only cue.

Screen readers on Windows and macOS, physical listening and nonvisual aiming
have not yet been tested.

## Editors

All editors save your own copies in the settings folder.

- **Teams:** team names, worm names, computer skill and speech bank.
- **Options and weapons:** full scheme editors. Legacy user scheme files can be
  imported and exported.
- **Terrain:** import original terrain, browse the five original starting
  terrains, generate terrain from a shape code, or draw your own. **Save
  terrain** and **Restore saved terrain** keep your work.
- **Sound banks:** preview phrases, import your own WAV files, restore
  defaults and assign banks to teams.

## Missions

Choose **Play → Missions**, pick one saved human team, then **Prepare** and
**Start**. The 45 missions form Beginner (1 to 15), Medium (16 to 30) and
Expert (31 to 45). The first mission of each tier is always open; winning a
mission unlocks the next one. There are no passwords: progress is credited
only for a real win at Results and is saved automatically outside the game
data, so it is kept between sessions. **Settings → Game data → Reset
progress** starts the campaign again.

All 45 missions load, start, retry and replay. 42 have verified winning paths;
missions 20, 37 and 45 have not yet been completed in testing.

## Networking

Choose **Multiplayer** on the Home screen. The multiplayer screen uses the
frontend's parchment pages: enter a player name and Nation in the **Player**
box, then pick a tab. Help for whatever the pointer is over, and the result of
each action, appear in the speech bubble.

- **Internet.** Games Available lists games from a
  [nohub](https://github.com/foxssake/nohub) lobby service, and games connect
  through a [Noray](https://github.com/foxssake/noray) relay, so nobody needs
  to forward ports. **Quick Join** joins the fullest open game with a free
  seat. **Create a Game** lists a public game. **Host Private Game** creates
  an unlisted game, and its host sees a short join code with **Copy** in the
  lobby. Friends type that code under **Join with a code**.
- **Rooms.** Enter or create a room to chat with its members and join the
  games they create there.
- **Local network.** Create a game directly on UDP (default port 27215), join
  one found on your network, or join `enet://IP:PORT` or `noray://SERVER/ID`.
- **Options.** The game uses the project's hosted servers
  (`noray.cattrall.games`) by default. Set your own lobby service and relay
  here; **Use defaults** restores the hosted ones. With no relay, Internet
  games are hosted directly on UDP and need a forwarded port. The local-network
  search and the shared-replay check are here too.
- **Lobby.** Claim a team and mark **Ready**; the host starts the match with
  **Go** when every human team has a player. The original team list, game
  Settings, players' own teams, passwords and spectators (Having a Look) are
  kept. The red arrow leaves the game.

On the modern **Online** screen, **Host game** asks for an optional game name
and password. The games list shows each game's host and how many are
watching. In the lobby the host can rename the game or change its password,
then press **Apply**; the Options and Weapons rows open the Play setup, whose
changes also wait for Apply.

**Victories Required** (1 to 9, default 2) works online as it does locally:
the host sets it in the lobby (or the classic Settings tab) and every player
confirms it with Ready. Rematches from the lobby are rounds of one series;
the between-rounds page counts each team's round wins and names the first
team to reach the target. The next round then starts a new series. The target
cannot change while a series is in progress. A team that leaves between rounds
keeps its wins if it returns, and the series continues among the teams still
playing. If a player leaves during a round the game ends, and the series ends
without a winner. A player who joins between rounds sees no tally until the
next series starts.

Players chat in the lobby and, during a match, in the chat box opened with
backtick. Chat supports the original `/me`, `/msg` and F-key private messages.

Leaving restores your own Setup. If the host leaves, the session ends. Your
original game files are never sent; players compare file hashes before they
can mark ready. Traffic is not encrypted. IPX has no modern transport.
Networking is covered by automated loopback tests on Linux and Windows; it
has not been play-tested on real networks.

## Replays

During a match, **Replay this action (R)** replays the last action, and
**Review completed action** shows earlier actions, also from Results
(**Full report → Rounds → Watch last action** in the modern menu). Pause or
play, hold Space to fast-forward, choose **Quarter-speed replay**, and leave
with Escape or **Return to live match**. Replays play the action's sound
effects and speech, except while fast-forwarding, and never change the match.

Action replays can be saved from the replay bar (**Save replay**) to
`replays/*.w2replay` in your settings folder and loaded back (**Load replay**)
in a matching session; incompatible or damaged files are refused cleanly.

## Audio and music

**Settings → Audio levels and device** sets Music, Effects and Speech volume
and mute. If the output device is lost (a headset unplugged or switched off),
the game reopens it by itself every few seconds and the music carries on;
**Retry sound output** tries at once. The Music options page chooses
tracks. Instead of CD audio, **Music order tools → Game music files** plays
track N from `music/TrackNN.ogg` in the data folder, or from
`music/TrackNN.flac` when that lossless file is present; a missing track stays
silent with a message.

Until you choose your own order, battles use every track on the disc. The
menu music stops when a battle starts, and a battle never opens on the
menu's track. As in the original, a battle plays its checked tracks in
shuffled order. When a track ends, the next one starts at the following turn.
Music keeps playing while the game is paused or showing an action replay.
Results play track 11 on repeat. A won mission or network series plays track
13 once, and a lost one plays track 12 once.

## Updates

When the game starts, it asks GitHub whether a newer OpenCan release is out.
If one is, Home shows an **Update to …** button. **Update** downloads that
release for your platform, checks it against its published checksum and
replaces your copy; restart the game to use it. If you installed with the
Windows installer, it downloads the new installer instead, and **Install
now** closes the game while it runs. If you installed the `.deb` or `.rpm`
package, it downloads and checks the new package, then your system asks for
your password (through `pkexec`) so its package manager (`apt-get`, `dnf`,
`zypper`, or `dpkg`/`rpm` without those) can install it; restart the game
afterwards. Cancelling the password prompt, or a failed install, leaves your
current version in place. Your settings, teams and progress are kept: they
live in your own folders (see Storage), not in the game's install. Copies in
read-only folders, systems without `pkexec`, and other packaged installs
(Flatpak, Snap, Nix) are not touched: the dialog gives the release page to
download from instead.

Turn the check off, or look now, under **Settings → Game data → Updates**.
Builds you compile yourself never update themselves.

## Storage

Your settings and edits are stored outside the game data:

| Platform | Folder |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/opencan/` (if absolute), otherwise `~/.config/opencan/` (existing `worms2/` kept) |
| Windows | `%APPDATA%\opencan\` (existing `worms2\` kept) |
| macOS | `~/Library/Application Support/opencan/` (existing `worms2/` kept) |

The working directory is never used.

| File | Contents |
| --- | --- |
| `play-setup-v1.conf` | Last battle setup: roster, worms, wins, schemes, landscape |
| `setup-profile.w2` | Saved Setup |
| `teams-v1.w2lib` | Team library |
| `schemes-v1.w2schemes` | Option and weapon scheme copies |
| `terrain-v1.w2terrain` | Saved terrain |
| `sound-banks-v1.w2lib`, `bank-editor-wave-directory.txt` | Sound banks |
| `missions-v1.w2progress` | Mission progress |
| `gameplay-controls.conf`, `preview-keys-v1.conf` | Controls |
| `audio-settings.bin`, `cd-order-v1.bin`, `music-files-v1.txt` | Audio and music order |
| `display-v1.conf` | Display |
| `menu-v1.conf`, `comfort-v1.conf` | Menu size, background, fullscreen, censoring, classic menus, update checks, whether the first-run controls choice was made; accessibility |
| `multiplayer-v1.conf`, `multiplayer-servers-v1.conf` | Online name, nation and servers |
| `data-folder-v1.conf` | The game-data folder last used |
| `language.w2lang`, `logic-seed-v1.bin` | Language and seed state |
| `ui/frontend-menu-2057.w2ui` | Cached original menu artwork |

**Settings → Game data → Reset** offers three resets, each asking first:
**Reset progress** forgets mission wins at once; **Reset settings** returns
audio, music, display, controls, accessibility and menu choices to their
defaults; **Erase everything** also erases mission progress and your saved
teams, schemes, terrain, sound banks, setups and online identity. Both of the
last two close OpenCan; start it again to finish. Only the game-data folder
choice and the cached menu artwork are kept.

Every save writes a temporary file and renames it into place, so a failed save
keeps the previous file. Storage inside the original data folder is rejected.
Back up this folder to keep your teams, schemes, terrain and progress; see
[data compatibility](DATA_COMPATIBILITY.md) for how versions are handled.
