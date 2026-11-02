//! How quickly the CPU settles on a worm, against an original installation.
//!
//! The CPU can only step to the next worm, so it shows each one it weighs.
//! Its pauses there are shortened from the original's (about four seconds
//! a turn for four worms), and after its shot it keeps the worm that fired.
use crate::desktop::hotseat::HotseatRuntime;
use crate::hotseat_match::{MatchResourceSelection, NormalHotseatRuntime, SupportedMatchOptions};
use crate::shell::{Destination, Shell};
use w2_assets::NativeDirectory;
use w2_sim::hotseat_match::TurnPhase;

/// The install's cavern `land.dat`, served with the open-border scalar.
struct OpenLandscape(NativeDirectory);
impl w2_assets::AssetSource for OpenLandscape {
    fn read(&self, path: &str) -> Result<w2_assets::AssetData, w2_assets::AssetError> {
        let mut data = self.0.read(path)?;
        if path == "Data/land.dat" {
            data.bytes[16..20].copy_from_slice(&0_u32.to_le_bytes());
        }
        Ok(data)
    }
}

/// Two CPU teams of four worms with every ordinary weapon.
fn cpu_match(root: &str, seed: &str) -> NormalHotseatRuntime {
    let source = OpenLandscape(NativeDirectory::open(root).unwrap());
    let weapons = w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
        .unwrap()
        .bytes;
    let mut teams = super::files()
        .iter()
        .find(|(path, _)| *path == "Teams/Local.st1")
        .unwrap()
        .1
        .clone();
    for team in 0..2 {
        let cpu = team * w2_formats::team::TEAM_RECORD_BYTES + 0x180;
        teams[cpu..cpu + 4].copy_from_slice(&3_i32.to_le_bytes());
    }
    let mut shell = Shell::default();
    shell.enter(Destination::Play).unwrap();
    shell.hotseat().unwrap();
    shell
        .import_teams(
            crate::team_import::TeamImport::from_bytes(&teams).unwrap(),
            [0, 1, -1, -1, -1, -1],
        )
        .unwrap();
    shell
        .import_options(w2_formats::option_rules::ImportedOptions::frontend_defaults().unwrap())
        .unwrap();
    shell.import_weapons(&weapons).unwrap();
    shell.edit_seed(seed).unwrap();
    let setup = crate::network_lobby::NetworkSetup::from_host_with_terrain(
        &shell,
        None,
        SupportedMatchOptions {
            worms_per_team: [4, 4, 0, 0, 0, 0],
            first_team: 0,
            gravity_percent: 100,
            fuse_seconds: 3,
        },
        &MatchResourceSelection {
            landscape_path: "Data/land.dat".into(),
            sprite_archive_path: "Data/Gfx/Gfx.dir".into(),
        },
        &source,
        0,
        None,
    )
    .unwrap();
    NormalHotseatRuntime::new(setup.prepare_start(&source).unwrap()).unwrap()
}

/// One CPU turn: ticks until the first choice of worm settled (its run of
/// switches ended), until its last switch, the switches made, those made
/// after the shot, and the turn's length in ticks.
#[derive(Debug, Default)]
struct TurnPace {
    first_choice: u32,
    choosing: bool,
    settled: u32,
    switches: u32,
    after_shot: u32,
    ticks: u32,
}

/// The first CPU turns of a match, and the slowest single tick.
fn measure(seed: &str, turns: usize) -> (Vec<TurnPace>, std::time::Duration) {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = cpu_match(&root, seed);
    let mut paces = Vec::new();
    let mut slowest = std::time::Duration::ZERO;
    let mut current = TurnPace::default();
    // The last worm seen holding a turn; between turns nobody does.
    let mut active = runtime.core().turn.active;
    for _ in 0..60_000 {
        let started = std::time::Instant::now();
        runtime.advance_test_ticks(1).unwrap();
        slowest = slowest.max(started.elapsed());
        let Some((team, worm)) = runtime.core().turn.active else {
            continue;
        };
        current.ticks += 1;
        match active {
            Some((previous, _)) if previous != team => {
                paces.push(std::mem::replace(
                    &mut current,
                    TurnPace {
                        ticks: 1,
                        ..TurnPace::default()
                    },
                ));
                if paces.len() == turns {
                    break;
                }
            }
            Some((_, previous)) if previous != worm => {
                current.switches += 1;
                // Switches within two seconds of each other are one choice
                // (the original paused 84 ticks between worms).
                current.choosing = current.switches == 1
                    || (current.choosing && current.ticks - current.settled <= 100);
                if current.choosing {
                    current.first_choice = current.ticks;
                }
                current.settled = current.ticks;
                if runtime.core().turn.phase != TurnPhase::Active {
                    current.after_shot += 1;
                }
            }
            _ => {}
        }
        active = Some((team, worm));
    }
    (paces, slowest)
}

/// Two four-worm CPU teams: every turn's first choice of worm settles within
/// two seconds (the original took over four), and no worm changes after a
/// shot. Run with
/// `W2_MENU_ART_ROOT=<install> cargo test -p w2-client cpu_worm_choice -- --ignored --nocapture`.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn cpu_worm_choice_is_quick_and_stays_after_the_shot() {
    let mut paces = Vec::new();
    for seed in ["123", "4567", "89012"] {
        let (turns, slowest) = measure(seed, 6);
        println!("seed {seed}: slowest tick {slowest:?}");
        for pace in &turns {
            println!(
                "  chose after {:>4} ticks ({:>5.2} s), last switch {:>4}, {} switches ({} after the shot), turn {} ticks",
                pace.first_choice,
                pace.first_choice as f32 / 50.0,
                pace.settled,
                pace.switches,
                pace.after_shot,
                pace.ticks
            );
        }
        paces.extend(turns);
    }
    assert_eq!(paces.len(), 18, "every match reached six CPU turns");
    assert!(paces.iter().all(|pace| pace.after_shot == 0), "{paces:?}");
    assert!(
        paces.iter().all(|pace| pace.first_choice <= 100),
        "{paces:?}"
    );
}
