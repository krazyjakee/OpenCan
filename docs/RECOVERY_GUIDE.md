# Recovery guide

This guide lists the failures a player can meet, the message the client shows,
and what to do. The client never changes your original game data, and a failed
load, save or import keeps what you had before. The
[player guide](PLAYER_GUIDE.md) describes normal use.

## Missing or wrong original data

| Message | Meaning |
| --- | --- |
| "No game-data folder found in the usual locations. Choose your game-data folder." | None of the usual install folders exists. |
| "No usable game-data folder found. *folder*: *reason* Choose your game-data folder." | A usual folder exists but its terrain or graphics would not load; the reason names the file. |
| "*file* is missing", "*file* cannot be read (…)" or "*file* is damaged (…)" | That required file needs replacing. Every affected file is listed. |
| "… differs from the tested English GOG release …" | The data loads but comes from another edition; some content may not display correctly. |
| "Could not check game-data folders: … Choose your game-data folder." | The candidate list itself was invalid. |
| "Enter a game-data folder path containing 1 through 4096 characters." | The typed path is empty or too long. |
| "Original frontend samples are missing. Retry artwork import in Data and controls." | The original menu sound samples are unavailable. |
| "Menu artwork loading was cancelled. Retry from Settings." | The menu artwork import was cancelled. |

To recover:

1. Find the folder that contains `Data/Gfx/Gfx.dir`, `Data/land.dat` and
   `Weapons/Worms.wep`, under their original directory names
   ([supported original data](PLAYER_GUIDE.md#supported-original-data)).
2. Start the client with `--asset-root /absolute/path/to/that/folder`, or
   choose **Locate game…** on the Welcome screen (or in
   **Settings → Game data**) and select the game's `.exe` file in
   that folder. You can also type the folder path and choose **Inspect**.
   With Classic menus, these are on the Home screen and in
   **Settings → Data and controls**, where the button is **Inspect folder**.
3. The folder is inspected. The status line names every required file that
   is missing, unreadable or damaged; a folder that cannot be opened reports an
   error and keeps the previous listing.
4. If menus appear without the original artwork, retry the artwork import from
   **Settings → Data and controls**.

A missing or corrupt terrain or graphics file is reported in Setup. The client
never substitutes other data, and the previous draft and preview stay intact.
A failed or cancelled setup import keeps the previous Setup.

Replace each file the status line names from your original installation. To
look inside an archive or terrain file in more detail, build the read-only
asset inspector from source (`cargo build -p w2-asset-inspect`):

```sh
w2-asset-inspect --asset-root /path/to/data Data/Gfx/Gfx.dir --summary --check-images
w2-asset-inspect --asset-root /path/to/data Data/land.dat
```

Replace a damaged file from your original installation media.

## Permission loss

Settings and edits live in your settings folder
([storage](PLAYER_GUIDE.md#storage)).

| Message | Meaning |
| --- | --- |
| "Preview keys not saved: user storage is unavailable. Applied keys work for this run." | The settings folder cannot be written. |
| "Control storage unavailable; applied for this run." | Controls cannot be saved. |
| "Audio settings not saved or applied: … Current settings retained." | Audio settings cannot be saved. |
| "User content storage must be outside original game data." | The settings folder points inside the game data. |

When a save fails, applied values work for the current run and the previous
saved file stays intact. To recover:

1. Make the settings folder writable by your user, or, on Linux, set
   `XDG_CONFIG_HOME` to an absolute writable folder before starting the
   client.
2. Keep the settings folder outside the original data folder. The client
   rejects storage there, following symbolic links to check.
3. If saves report no free temporary slot, close the client and remove the
   leftover hidden temporary files beside the saved file. They are named
   `.<file>.tmp.<slot>`, for example `.display-v1.conf.tmp.0`.
4. Apply the settings again.

If folder browsing is denied, grant access or type a readable path in
Settings; your Setup choices are kept. If the data folder itself becomes
unreadable, saved content that depends on it fails safely. Choose the folder
again once it is readable.

## Corrupt saves and settings

Every saved file has a version, a size limit and, for libraries, a checksum.
A corrupt, truncated, oversized or newer-version file is never partly loaded,
and loading never rewrites it.

| File | Message or behaviour |
| --- | --- |
| `teams-v1.w2lib` | "Team library checksum failed. Existing teams retained." Unsupported versions and oversized files are also rejected. |
| `setup-profile.w2` | "Unrecognized saved setup header." The current Setup is kept. |
| Preference files (`*.conf`, `audio-settings.bin`) | Defaults or current values stay in use. |
| A file saved by a newer version | The save is refused and the file kept: "… was saved by a newer version and has been kept unchanged. Move it aside to save from this version." |
| Replays | Saved under `replays/*.w2replay` in your settings folder. A corrupt or incompatible replay reports a mismatch diagnostic and returns to the match. |

To recover a file that keeps failing:

1. Close the client.
2. Move the named file out of the settings folder; keep it as a backup.
3. Start the client. That feature starts from defaults, and the next save
   writes a new file.
4. Restore your content from a backup of the settings folder if you have one.

The client does not repair a corrupt file in place.

## Network desync and disconnects

Network matches compare state hashes every 16 ticks. If one game disagrees,
the match stops for that player rather than continuing with different results.

| Message | What to do |
| --- | --- |
| "Player N lost their connection; the match waits for them." | The player can reconnect while the host stays in the game; the match waits. |
| "The match stopped because the players' games disagreed. No winner was recorded." | Start a new match from the lobby. Check that every player uses the same original data; the lobby compares file hashes before readiness. |
| "The host left the game. The session has ended." | Host loss is final; there is no host migration. Host a new game. |
| "The connection to the host was lost." | Click **Reconnect** on the Multiplayer screen to rejoin while the host session is still active, or join another game. |
| "Could not join: …" | The reason follows: the other player left, the connection timed out, or it was refused (for example a version mismatch, a full game or an expired ticket). |

A player who drops keeps their identity and is restored from a recovery
snapshot if they reconnect while the host stays up. The host can also end the
session; everyone then returns to multiplayer Setup. Connections time out after
5 to 10 seconds without traffic.

After a transient drop from an active host, **Multiplayer** shows a one-click
**Reconnect** button for that session until you leave, host, or join another
game. If a Noray service is unavailable, use a direct `enet://IP:PORT` address
instead.

## Audio, graphics and controllers

- **Audio output lost.** "Audio output is unavailable. Retry it in Audio
  levels and device." Choose **Retry audio device**. Audio never affects the
  match.
- **No window at start.** "Could not open the desktop window: …" means no
  usable graphics adapter or desktop session. The client needs Vulkan, OpenGL
  or another wgpu backend and a desktop session. On Linux,
  `WGPU_BACKEND=gl` selects the OpenGL backend if Vulkan is unavailable.
- **Graphics device lost.** "Graphics device unavailable. Your scene and
  setup are retained; restart the application to restore rendering." Restart
  the client.
- **Controller disconnected.** "Controller disconnected. Keyboard/mouse remain
  available; reconnect or Retry controller input in Settings." Held controls
  and charges are cancelled.
