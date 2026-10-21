use super::*;

pub(crate) fn catalogue() -> BankCatalogue {
    let mut bytes = 1u16.to_le_bytes().to_vec();
    bytes.extend_from_slice(&0xffffu16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&6u16.to_le_bytes());
    bytes.extend_from_slice(b"Sample");
    for text in ["Jump phrase", "Jump1.wav", "Synthetic jumping speech"] {
        bytes.push(text.len() as u8);
        bytes.extend_from_slice(text.as_bytes());
    }
    bytes.extend_from_slice(&0x89abcdefu32.to_le_bytes());
    BankCatalogue::from_bytes(&bytes).unwrap()
}
pub(crate) fn pcm(amplitude: i16) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&8000u32.to_le_bytes());
    b.extend_from_slice(&16000u32.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&4u32.to_le_bytes());
    b.extend_from_slice(&amplitude.to_le_bytes());
    b.extend_from_slice(&(-amplitude).to_le_bytes());
    b
}
pub(crate) struct Files(pub crate::test_support::TestDirectory);
impl Files {
    pub(crate) fn new() -> Self {
        let root = crate::test_support::TestDirectory::new("w2-bank74");
        Self(root)
    }
}

#[test]
fn native_codec_rejects_corruption_truncation_and_unknown_version_without_legacy_rewrite() {
    let mut e = BankEditor::new(BankLibrary::default());
    let id = e.create("Codec", &catalogue(), "").unwrap();
    e.replace_sound(id, 0, pcm(2222)).unwrap();
    e.add_effect(id, "WormSpring.wav", "Spring effect").unwrap();
    let b = e.library().to_bytes().unwrap();
    assert_eq!(BankLibrary::from_bytes(&b).unwrap(), *e.library());
    for n in 0..b.len() {
        assert!(BankLibrary::from_bytes(&b[..n]).is_err(), "prefix {n}");
    }
    for at in [0, 8, 16, 30, b.len() / 2, b.len() - 9, b.len() - 1] {
        let mut bad = b.clone();
        bad[at] ^= 1;
        assert!(BankLibrary::from_bytes(&bad).is_err());
    }
    assert_eq!(
        &e.library().bank(id).unwrap().catalogue_bytes[..],
        catalogue().raw_bytes()
    );
}

#[test]
fn atomic_content_save_interruption_and_restart_keep_prior_committed_user_sound() {
    let files = Files::new();
    let original = Files::new();
    let store = BankStore::new(files.0.clone(), vec![original.0.clone()]).unwrap();
    let mut editor = BankEditor::new(BankLibrary::default());
    let id = editor.create("Saved", &catalogue(), "").unwrap();
    editor.replace_sound(id, 0, pcm(1111)).unwrap();
    store.save(editor.library()).unwrap();
    let before = std::fs::read(store.content().path()).unwrap();
    editor.replace_sound(id, 0, pcm(7777)).unwrap();
    let mut step = 0;
    assert!(
        store
            .save_checked(editor.library(), || {
                step += 1;
                if step == 3 {
                    Err("synthetic interruption before rename".to_owned())
                } else {
                    Ok(())
                }
            })
            .is_err()
    );
    assert_eq!(std::fs::read(store.content().path()).unwrap(), before);
    assert_eq!(
        store.load().unwrap().unwrap(),
        BankLibrary::from_bytes(&before).unwrap()
    );
    assert_eq!(
        std::fs::read_dir(&files.0).unwrap().count(),
        1,
        "failed private temporary file cleaned"
    );
    assert!(BankStore::new(original.0.join("UserBank"), vec![original.0.clone()]).is_err());
    store.save(editor.library()).unwrap();
    assert_eq!(store.load().unwrap().unwrap(), *editor.library());
}
