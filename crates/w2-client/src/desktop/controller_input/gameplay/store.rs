use super::{Binding, Bindings};
use crate::StringErr;
use crate::preview_preferences::settings_file::{exists, read_bounded, replace_file};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use w2_platform::controller::GameButton;
use w2_ui::{Key, PointerButton};

const LIMIT: usize = 4096;
const NAME: &str = "gameplay-controls.conf";

pub(super) fn encode(bindings: &Bindings) -> Vec<u8> {
    let play = bindings.mouse_play;
    let mut text = format!(
        "w2-gameplay-controls\nversion=5\nclassic={}\nmouse_play={},{},{}\n",
        u8::from(bindings.classic),
        u8::from(play.aim),
        u8::from(play.wheel_worm),
        u8::from(play.edge_pan),
    );
    for index in 0..super::Control::ALL.len() {
        let mouse = bindings.mouse[index].map_or("None".to_owned(), |button| format!("{button:?}"));
        let pad = if bindings.pad_enabled[index] {
            format!("{:?}", bindings.pads[index])
        } else {
            format!("None:{:?}", bindings.pads[index])
        };
        let alt = bindings.alt_keys[index].map_or("None", |key| key.name());
        text.push_str(&format!(
            "{},{},{},{alt}\n",
            bindings.keys[index].name(),
            mouse,
            pad
        ));
    }
    for shortcut in super::Shortcut::ALL {
        let index = shortcut as usize;
        let key = bindings.shortcuts.keys[index].map_or("None", |key| key.name());
        let mouse =
            bindings.shortcuts.mouse[index].map_or("None".into(), |value| format!("{value:?}"));
        let pad =
            bindings.shortcuts.pads[index].map_or("None".into(), |value| format!("{value:?}"));
        text.push_str(&format!("{key},{mouse},{pad}\n"));
    }
    text.into_bytes()
}

pub(super) fn decode(bytes: &[u8]) -> Result<Bindings, String> {
    if bytes.len() > LIMIT {
        return Err("Saved controls exceed the size limit.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Saved controls are not valid text.")?;
    let mut lines = text.split('\n');
    if lines.next() != Some("w2-gameplay-controls") {
        return Err("Saved controls have an unsupported format/version.".to_owned());
    }
    let version = match lines.next() {
        Some("version=1") => 1,
        Some("version=2") => 2,
        Some("version=3") => 3,
        Some("version=4") => 4,
        Some("version=5") => 5,
        _ => return Err("Saved controls have an unsupported format/version.".to_owned()),
    };
    //Older records keep exactly what they saved: no second keys or pointer play.
    let mut bindings = Bindings::legacy();
    if version >= 3 {
        bindings.classic = match lines.next() {
            Some("classic=0") => false,
            Some("classic=1") => true,
            _ => return Err("Saved classic preset marker is invalid.".into()),
        };
    }
    if version >= 5 {
        let flags: Vec<_> = lines
            .next()
            .and_then(|line| line.strip_prefix("mouse_play="))
            .ok_or("Saved mouse play settings are missing.")?
            .split(',')
            .map(|flag| match flag {
                "0" => Ok(false),
                "1" => Ok(true),
                _ => Err("Saved mouse play setting is invalid."),
            })
            .collect::<Result<_, _>>()?;
        let [aim, wheel_worm, edge_pan] = flags[..] else {
            return Err("Saved mouse play settings are invalid.".into());
        };
        bindings.mouse_play = super::MousePlay {
            aim,
            wheel_worm,
            edge_pan,
        };
    }
    //Migration retains all twelve prior bindings exactly, initializes only the
    //new classic keyboard choices and leaves their controller routes unbound.
    //An old remap already using +/- must retain that action; select an unused
    //key for the new choice instead of silently stealing the old binding.
    for index in 0..if version == 1 {
        12
    } else {
        super::Control::ALL.len()
    } {
        let fields: Vec<_> = lines
            .next()
            .ok_or("Saved controls are incomplete.")?
            .split(',')
            .collect();
        if fields.len() != if version >= 5 { 4 } else { 3 } {
            return Err("Saved control record is invalid.".to_owned());
        }
        if version >= 5 {
            bindings.alt_keys[index] = match fields[3] {
                "None" => None,
                name => Some(
                    Key::from_name(name)
                        .filter(|key| key.name() == name)
                        .ok_or("Saved second key is not canonical.")?,
                ),
            };
        }
        bindings.keys[index] = Key::from_name(fields[0]).ok_or("Saved key is unknown.")?;
        if bindings.keys[index].name() != fields[0] {
            return Err("Saved key is not canonical.".to_owned());
        }
        bindings.mouse[index] = match fields[1] {
            "None" => None,
            "Primary" => Some(PointerButton::Primary),
            "Secondary" => Some(PointerButton::Secondary),
            "Middle" => Some(PointerButton::Middle),
            "Extra1" => Some(PointerButton::Extra1),
            "Extra2" => Some(PointerButton::Extra2),
            _ => return Err("Saved mouse button is unknown.".to_owned()),
        };
        let (enabled, pad) = if version >= 2 {
            fields[2]
                .strip_prefix("None:")
                .map_or((true, fields[2]), |button| (false, button))
        } else {
            (true, fields[2])
        };
        bindings.pads[index] = GameButton::ALL
            .into_iter()
            .find(|button| format!("{button:?}") == pad)
            .ok_or("Saved controller button is unknown.")?;
        bindings.pad_enabled[index] = enabled;
    }
    if version == 1 {
        for index in 12..14 {
            if bindings.keys[..index].contains(&bindings.keys[index]) {
                bindings.keys[index] = Key::ALL
                    .iter()
                    .copied()
                    .find(|key| {
                        !matches!(key, Key::Escape | Key::Tab | Key::Enter)
                            && !bindings.keys[..index].contains(key)
                    })
                    .ok_or("No unused key is available for the new bounce control.")?;
            }
        }
    }
    if version >= 3 {
        //Version3 predates the appended Insert detail shortcut.
        let saved = if version == 3 {
            super::Shortcut::ALL.len() - 1
        } else {
            super::Shortcut::ALL.len()
        };
        for shortcut in &super::Shortcut::ALL[..saved] {
            let shortcut = *shortcut;
            let fields: Vec<_> = lines
                .next()
                .ok_or("Saved shortcuts are incomplete.")?
                .split(',')
                .collect();
            if fields.len() != 3 {
                return Err("Saved shortcut record is invalid.".into());
            }
            let index = shortcut as usize;
            bindings.shortcuts.keys[index] = match fields[0] {
                "None" => None,
                name => Some(
                    Key::from_name(name)
                        .filter(|key| key.name() == name)
                        .ok_or("Saved shortcut key is not canonical.")?,
                ),
            };
            bindings.shortcuts.mouse[index] = match fields[1] {
                "None" => None,
                "Primary" => Some(PointerButton::Primary),
                "Secondary" => Some(PointerButton::Secondary),
                "Middle" => Some(PointerButton::Middle),
                "Extra1" => Some(PointerButton::Extra1),
                "Extra2" => Some(PointerButton::Extra2),
                _ => return Err("Saved shortcut mouse button is unknown.".into()),
            };
            bindings.shortcuts.pads[index] = if fields[2] == "None" {
                None
            } else {
                Some(
                    GameButton::ALL
                        .into_iter()
                        .find(|button| format!("{button:?}") == fields[2])
                        .ok_or("Saved shortcut controller button is unknown.")?,
                )
            };
        }
    }
    if version == 3 && bindings.classic {
        //Initialize only the new classic choice, and only when Insert is not
        //already owned by a retained control or shortcut remap.
        let insert = Binding::Key(Key::Insert);
        if !bindings.keys.contains(&Key::Insert) && bindings.shortcut(insert).is_none() {
            bindings.shortcuts.keys[super::Shortcut::CycleDetail as usize] = Some(Key::Insert);
        }
    }
    if lines.next() != Some("") || lines.next().is_some() {
        return Err("Saved controls have trailing or missing data.".to_owned());
    }
    bindings.validate().map_err(str::to_owned)?;
    Ok(bindings)
}

fn regular(path: &Path, directory: bool) -> Result<bool, String> {
    exists(path, directory).map_err(|error| match error {
        None => "Control storage refuses symbolic links and non-regular paths.".to_owned(),
        Some(error) => error.to_string(),
    })
}

/// Caller verifies this trusted user directory against original data roots.
pub(super) fn load(directory: &Path) -> Result<Option<Bindings>, String> {
    if !regular(directory, true)? || !regular(&directory.join(NAME), false)? {
        return Ok(None);
    }
    let file = File::open(directory.join(NAME)).string_err()?;
    let bytes = read_bounded(file, LIMIT).string_err()?;
    decode(&bytes).map(Some)
}

/// Saved controls from a newer build are kept unchanged rather than replaced.
fn keep_newer_record(path: &Path) -> Result<(), String> {
    match crate::preview_preferences::newer_text_version(path, "w2-gameplay-controls", 5) {
        Some(_) => Err(
            "Saved controls were written by a newer version and have been kept unchanged."
                .to_owned(),
        ),
        None => Ok(()),
    }
}

pub(super) fn save(directory: &Path, bindings: &Bindings) -> Result<(), String> {
    bindings.validate().map_err(str::to_owned)?;
    if !regular(directory, true)? {
        fs::create_dir_all(directory).string_err()?;
    }
    regular(directory, true)?;
    let destination = directory.join(NAME);
    let check = || {
        regular(&destination, false)?;
        keep_newer_record(&destination)
    };
    check()?;
    replace_file(
        &destination,
        |file| file.write_all(&encode(bindings)),
        check,
        |from, to| fs::rename(from, to),
    )
    .map_err(|error| {
        error.into_message(
            "Control storage has no free temporary slot; previous saved controls retained.",
        )
    })
}
