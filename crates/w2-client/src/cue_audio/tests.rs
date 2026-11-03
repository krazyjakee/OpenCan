//! Original handle lifetime for object sounds (#95).
use super::*;
use std::{cell::RefCell, rc::Rc};
use w2_platform::audio::{AudioVoice, BackendError};
use w2_platform::audio_settings::AudioSettings;

/// Each prepared voice's `finished` flag, which the test sets.
type Rows = Rc<RefCell<Vec<bool>>>;
struct Backend(Rows);
struct Voice(Rows, usize);
impl AudioVoice for Voice {
    fn set_gain(&mut self, _: f32) {}
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn stop(&mut self) {}
    fn finished(&self) -> bool {
        self.0.borrow()[self.1]
    }
    fn failure(&self) -> Option<BackendError> {
        None
    }
    fn sample_rate(&self) -> Option<u32> {
        Some(8000)
    }
    fn set_frequency(&mut self, _: i32) -> Result<(), BackendError> {
        Ok(())
    }
}
impl AudioBackend for Backend {
    type Voice = Voice;
    fn open(&mut self) -> Result<(), BackendError> {
        Ok(())
    }
    fn close(&mut self) {}
    fn device_lost(&self) -> bool {
        false
    }
    fn prepare(&mut self, _: AudioChannel, _: AudioInput) -> Result<Voice, BackendError> {
        let mut rows = self.0.borrow_mut();
        rows.push(false);
        Ok(Voice(Rc::clone(&self.0), rows.len() - 1))
    }
}

/// A crate, mine, drum or grave keeps its bounce sound (`[cue, 0, ...]`)
/// bound to itself, but 413e50 releases the handle once it has finished.
/// Holding every finished one until its object was removed ran the 32
/// original handles out after the `**supershopper**` shower, and every later
/// match sound failed.
#[test]
fn finished_object_sounds_release_their_handles_while_the_object_lives() {
    let root = crate::test_support::TestDirectory::with_files(
        "w2-entity-voices",
        &[(
            "Data/Wav/Effects/CrateImpact.wav",
            crate::bank_library::tests::pcm(1000),
        )],
    );
    let source = NativeDirectory::open(&root).unwrap();
    let rows = Rows::default();
    let mut audio = AudioService::new(Backend(Rc::clone(&rows)), AudioSettings::default());
    audio.retry().unwrap();
    let mut cues = CueAudio::default();
    let mut alive = Vec::new();
    for slot in 0..64 {
        let entity = EntityAudioIdentity {
            slot: 48 + slot,
            appearance: slot as u64,
        };
        alive.push(entity);
        cues.play_entity_raw(
            &mut audio,
            &source,
            CueRequest {
                tick: TickIndex(slot as u64),
                actor: ActorAudioIdentity { team: 0, worm: 0 },
                cue: 0x4c,
                banked: false,
                bank: "",
            },
            [0x4c, 0, 0, 0, 0],
            entity,
        )
        .unwrap_or_else(|error| panic!("object sound {slot}: {error}"));
        rows.borrow_mut().fill(true);
        cues.retain_entity_sources(&mut audio, &alive, &[]).unwrap();
        assert!(cues.actors.is_empty(), "{slot}");
    }
    // An unfinished sound stays bound to its living object.
    cues.play_entity_raw(
        &mut audio,
        &source,
        CueRequest {
            tick: TickIndex(64),
            actor: ActorAudioIdentity { team: 0, worm: 0 },
            cue: 0x4c,
            banked: false,
            bank: "",
        },
        [0x4c, 0, 0, 0, 0],
        alive[0],
    )
    .unwrap();
    cues.retain_entity_sources(&mut audio, &alive, &[]).unwrap();
    assert_eq!(cues.actors.len(), 1);
    cues.retain_entity_sources(&mut audio, &[], &[]).unwrap();
    assert!(cues.actors.is_empty());
}
