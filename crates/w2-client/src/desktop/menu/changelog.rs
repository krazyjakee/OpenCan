//! What's new: the release notes from CHANGELOG.md, opened from Home.

use super::*;
use chrome::scoped;
use theme::TextStyle;
use widgets::ButtonStyle;

/// A copy of the root CHANGELOG.md, which a test keeps identical. The client
/// policy rejects compiling in outside files, so the notes are a literal.
const CHANGELOG: &str = r#"# Changelog

What changed in each OpenCan release, newest first. The game shows these
notes under What's new on the Home screen.

## 0.2.3 — 2026-11-27

- Horizontal air strikes (Air Strike, Homing Strike, Napalm Strike, Mail Strike, Sheep Strike and Carpet Bomb) now default to flying from left to right and launch immediately on click or Fire without needing a Left/Right press first.
- Clicking a blocked or out-of-range Girder spot now plays a warning beep and keeps the Girder preview open instead of silently closing the cursor, and the accessible target panel validates Teleport and Girder targets before firing.
- Selecting a weapon from idle now pulls it out immediately (except Ninja Rope, Bungee and Parachute), as in the original, so clicking right after picking Teleport, Girder or a strike uses it on the first click.
- Left and Right keys now walk the worm again during Retreat and whenever the target cursor is closed, instead of staying bound to strike direction or Girder rotation, and accidental Fire presses during Retreat no longer cancel movement controls.
- Re-selecting a targeted weapon with F-keys or weapon-cycling keys now re-opens the target cursor, and vertical strikes (MB Bomb and Concrete Donkey) no longer show or accept horizontal strike direction.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.2.2 — 2026-11-25

- Action replays can now be saved from the replay bar (`replays/*.w2replay` in your settings folder) and loaded back in a matching session.
- A CPU worm with the Shotgun now takes both shots in one turn without switching to another worm, and picking Teleport keeps the target cursor active without flashing the system pointer.
- Worms walking on slopes in the menu battlefield now use uphill and downhill walking poses.
- Locate game now opens a folder picker, checks more Steam, GOG, Heroic and Wine install locations automatically, and shows a checklist of required files when something is missing.
- Window size, maximized and fullscreen state are remembered between runs, Alt+Enter (Ctrl+Cmd+F on macOS) toggles fullscreen, and systems without hardware GPU acceleration fall back to software rendering.
- Windows launches without an extra console window, missing system fonts fall back cleanly instead of blocking startup, and fatal startup or panic errors write a crash log and show a native dialog.
- Windows and macOS packages are signed (and notarized on macOS) with native OpenCan app icons, macOS ships as `OpenCan.app`, and new installs store settings in `opencan` (existing `worms2` folders continue to work automatically).
- Faster CPU turn planning, smoother UI rendering and smaller release binaries.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.2.1 — 2026-11-16

- Linux .deb and .rpm installs now update from inside the game: it downloads the new package, checks it, and asks for your password so the system package manager can install it.
- Classic controls: moving the mouse scrolls the camera, as in the original, without holding a button.
- Music plays `TrackNN.flac` in place of `TrackNN.ogg` when the lossless file is present.
- A CPU team that changes worm between Shotgun shots now ends its turn, as in the original, instead of a second worm firing two more shots (Mission 12).
- A dud mine puffs smoke, as in the original.
- A placed Ming Vase no longer trails particles on land.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.2.0 — 2026-11-15

- Before a throw, the weapon panel shows the weapon's actual fuse, including fixed timers and scheme overrides, or says "Not applicable" for weapons without a fuse.
- An unset Override fuse in a scheme no longer locks timed weapons to a 224-second fuse.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.1.10 — 2026-11-03

- Clicking the map with the Teleport, Girder or a strike weapon out now uses it, as in the original; before, the click only placed the target.
- Timed weapons show their fuse countdown once thrown, turning red for the last three seconds.
- Super Shopper no longer crashes the match when a secret-weapon crate is collected, and no longer silences match sounds. It needs Secret weapons turned on in the scheme, as in the original.
- Worms hit by explosions or blows throw the original's hit particles, which `**redblood**` turns red.
- Worms hurt by an explosion play their hurt idle animation, as they already did after a direct hit.
- Plain = (without Shift) sets the maximum bounce, like +.
- The in-match Escape menu plays its sounds again.
- The title screen no longer overlaps the version number on short, wide screens, and drops the click-the-island hint.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.1.9 — 2026-11-02

- The in-match Escape menu has an Options page for sound volumes, battle view, fullscreen and chat censoring. It works in every match, online included.
- CPU teams choose their worm in about a second and a half instead of four, and no longer cycle through their other worms after firing.
- The Play card no longer shows a strip of weapon icons, and Play mission stays on screen on short displays and at large menu sizes.
- Online lobbies show only the invite code, and network matches no longer show the player status panel.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.1.8 — 2026-10-28

- A controller's Select button no longer swaps the match for an on-screen panel you could not leave. Matches stay full screen, and Ctrl+F10 no longer opens that panel either.

## 0.1.7 — 2026-10-26

- Multiplayer matches no longer freeze when a turn times out with input queued.
- Online play responds faster, especially for joining players, and uses less network traffic.
- Joining players automatically take the first open team, or watch as spectators when every team is taken. Choosing another team moves your seat when you are at the team limit.
- The multiplayer tick readout is hidden during play and appears in the player panel while chat is open.
- Multiplayer sessions and shared replays from earlier versions are incompatible; all players need the same version.

## 0.1.6 — 2026-10-26

- Releases and their files are named OpenCan. The Linux package is now `opencan` and upgrades an installed `worms2` in place.
- The match no longer freezes when a turn ends with the worm on the Ninja Rope.
- A Ninja Rope that has caught once is selected again before it fires, so its launcher no longer vanishes. Modern controls reselect it for you.
- Modern controls: W and S climb the Ninja Rope, and mouse aim works at once while you can still pick another worm. A held walk key now beats mouse aim.
- Sudden-death crate drops no longer bring health crates.
- A dying worm's last words are no longer cut off.
- CPU worms stop after their two Shotgun shots.
- The battlefield and menu backdrop stay crisp and even at in-between window sizes, without shimmer while panning.
- Video detail is always at its highest, so background debris and parallax always move.
- Action replays play sound, and a replay can no longer get stuck on "Preparing replay…".
- Mission briefings say when worms cannot walk (Artillery).

## 0.1.5 — 2026-10-25

- On first run the game asks whether you want Classic or Modern controls. Classic is the default, and Settings → Controls still switches.
- Cheat words work in local matches outside missions: type `**`, the word and `**`, then press Backspace. Letters typed inside a word no longer pause, replay or move the worm.
- The OpenCan logo no longer shows boxes between its letters on Windows.
- Once a Kamikaze or Fire Punch starts, the crosshair disappears.
- A worm picked with Tab can change weapon even after a melee or tool turn.

## 0.1.4 — 2026-10-23

- Modern controls are the default: aim and fire with the mouse, pick worms with the wheel, and scroll at the window edges. Classic keeps the original keys.
- What's new on Home shows these notes.
- The game checks GitHub for a newer release and can update itself.
- Action replays start from the beginning of the shot instead of partway through.
- Mad Cow and Cloned Sheep spend one from stock per animal and fire once per turn.
- Kamikaze and herd weapons can be used mid-jump.
- A blast that reaches the Ninja Rope detaches it.
- Fire releases parachuting crates during a crate drop.
- Fixed worms that could not switch away from the Bazooka.
- Cheat words work in every local match outside missions.
- Team bars close up when a team is eliminated, and damage notices show the damage taken.
- Flags for all 49 nations. Menu titles use the system font by default.
- The mouse wheel no longer changes menu values, and scrollbars can be dragged.
- Replays recorded with earlier versions no longer play back.

## 0.1.3 — 2026-10-23

- Fixed a crash at launch on Windows.

## 0.1.2 — 2026-10-23

- The project is now called OpenCan.
- A new full-window menu over a live battlefield, covering every page.
- Action replay: watch the last action again, with pause, quarter speed and fast-forward.
- Online series play to a number of victories across rounds.
- Online matches keep real time on the joining side.
- Real projectile art, shell cases, and firable MB Bomb and Donkey.
- Worms lean on slopes.
- Mission passwords are gone. Won missions keep their progress, and Settings can reset game data.
- Many gameplay, audio, camera and menu fixes from play testing.

## 0.1.1 — 2026-10-21

- Reworked Internet multiplayer, with configurable servers.
- If the game data is missing, a file picker asks for the game.
- A new icon.

## 0.1.0 — 2026-10-21

- First public release.
"#;

enum Line<'a> {
    Release(&'a str),
    Item(&'a str),
}

/// Release headings and their bullets; the title and intro are for readers
/// of the file.
fn lines(notes: &str) -> impl Iterator<Item = Line<'_>> {
    notes
        .lines()
        .filter_map(|line| match line.strip_prefix("## ") {
            Some(release) => Some(Line::Release(release)),
            None => line.strip_prefix("- ").map(Line::Item),
        })
}

impl DesktopShell {
    pub(super) fn changelog_dialog(&mut self, kit: &mut Kit, screen: Rect, rem: f32) {
        let inner = kit.modal_box(
            screen,
            vec2(40.0 * rem, 30.0 * rem),
            "What's new",
            None,
            0.0,
        );
        let close = Rect::from_center_size(
            pos2(inner.center().x, inner.bottom() - 1.5 * rem),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let body = Rect::from_min_max(inner.min, pos2(inner.right(), close.top() - 0.8 * rem));

        // The wheel over the notes, or Up and Down, scroll them.
        let step = 3.0 * rem;
        let mut scroll = self.menu.changelog_scroll;
        if kit
            .ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| body.contains(pos))
        {
            scroll -= kit.ui.input(|input| input.raw_scroll_delta.y);
        }
        match kit.nav.actions.dir {
            Some(focus::Dir::Up) => scroll -= step,
            Some(focus::Dir::Down) => scroll += step,
            _ => {}
        }
        let max_scroll = (self.menu.changelog_height - body.height()).max(0.0);
        scroll = scroll.clamp(0.0, max_scroll);
        self.menu.changelog_scroll = scroll;

        let painter = kit.painter().with_clip_rect(body);
        let bullet = 1.2 * rem;
        let width = body.width() - bullet - 1.2 * rem;
        let top = body.top() - scroll;
        let mut y = top;
        for (index, line) in lines(CHANGELOG).enumerate() {
            match line {
                Line::Release(release) => {
                    if index > 0 {
                        y += 0.9 * rem;
                    }
                    y += theme::text(
                        &painter,
                        pos2(body.left(), y),
                        release,
                        1.25 * rem,
                        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                    )
                    .y;
                    y += 0.4 * rem;
                }
                Line::Item(item) => {
                    theme::text(
                        &painter,
                        pos2(body.left() + 0.3 * rem, y),
                        "•",
                        0.95 * rem,
                        TextStyle::Plain(theme::INK),
                    );
                    y += theme::paragraph(
                        &painter,
                        pos2(body.left() + bullet, y),
                        width,
                        item,
                        0.95 * rem,
                        theme::INK,
                    );
                    y += 0.3 * rem;
                }
            }
        }
        self.menu.changelog_height = y - top;
        if max_scroll > 0.0 {
            let track = Rect::from_min_max(
                pos2(body.right() - 0.35 * rem, body.top()),
                body.right_bottom(),
            );
            let length = (body.height() / self.menu.changelog_height * track.height())
                .max(2.0 * rem)
                .min(track.height());
            let thumb = Rect::from_min_size(
                pos2(
                    track.left(),
                    track.top() + (track.height() - length) * scroll / max_scroll,
                ),
                vec2(track.width(), length),
            );
            painter.rect_filled(track, track.width() / 2.0, theme::ink(0.1));
            painter.rect_filled(thumb, track.width() / 2.0, theme::INK_SOFT);
        }
        let text: Vec<&str> = lines(CHANGELOG)
            .map(|line| match line {
                Line::Release(text) | Line::Item(text) => text,
            })
            .collect();
        kit.describe(
            Id::new("menu-changelog-notes"),
            body,
            ui::WidgetType::Label,
            &text.join(". "),
            true,
        );

        let state = scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-changelog-close"));
            kit.button(
                Id::new("menu-changelog-close"),
                close,
                "Close",
                ButtonStyle::Primary,
                true,
            )
        });
        if state.activated {
            self.menu.request(Request::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_match_the_changelog_file() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md");
        let file = std::fs::read_to_string(path).expect("CHANGELOG.md");
        assert!(
            file == CHANGELOG,
            "CHANGELOG.md changed: copy it into CHANGELOG in desktop/menu/changelog.rs"
        );
    }

    #[test]
    fn every_release_heading_has_notes() {
        let mut lines = lines(CHANGELOG).peekable();
        assert!(matches!(lines.peek(), Some(Line::Release(_))));
        while let Some(line) = lines.next() {
            if let Line::Release(release) = line {
                assert!(
                    matches!(lines.peek(), Some(Line::Item(_))),
                    "{release} has no notes"
                );
            }
        }
    }
}
