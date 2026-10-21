use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use w2_assets::{AssetError, AssetSource, DirectoryLimits, NativeDirectory};

mod support;
use support::Fixture;

#[test]
fn public_stream_uses_its_own_budget_and_retains_casing_and_ordered_raw_bytes() {
    let fixture = Fixture::new();
    let bytes = [
        0, 1, 0x80, 0xff, 13, 10, 0, 0x81, 0x7f, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0xa5, 0x5a, 0,
        0xfe,
    ];
    fixture.put("Data/Wav/Synthetic.wav", &bytes);
    fixture.put("Music/Synthetic.ogg", &bytes);
    let directory = NativeDirectory::with_limits(
        fixture.path(),
        DirectoryLimits {
            max_file_bytes: 8,
            ..DirectoryLimits::default()
        },
    )
    .unwrap();

    for (requested, retained) in [
        ("DATA\\WAV\\SYNTHETIC.WAV", "Data/Wav/Synthetic.wav"),
        ("music/synthetic.OGG", "Music/Synthetic.ogg"),
    ] {
        assert!(matches!(
            directory.read(requested),
            Err(AssetError::FileTooLarge {
                bytes: 24,
                maximum: 8,
                ..
            })
        ));
        assert!(matches!(
            directory.open_stream(requested, 23),
            Err(AssetError::FileTooLarge {
                bytes: 24,
                maximum: 23,
                ..
            })
        ));
        let mut reader = directory.open_stream(requested, 24).unwrap();
        assert_eq!(reader.info().path, retained);
        assert_eq!(reader.info().bytes, 24);
        let mut prefix = [0; 4];
        reader.read_exact(&mut prefix).unwrap();
        assert_eq!(prefix, bytes[..4]);
        let mut suffix = Vec::new();
        reader.read_to_end(&mut suffix).unwrap();
        assert_eq!(suffix, bytes[4..]);
        assert_eq!(fs::read(fixture.path().join(retained)).unwrap(), bytes);
    }
    assert_eq!(directory.files().count(), 2);
    assert!(!fixture.path().join("worms2.exe").exists());
}

#[test]
fn public_reader_is_send_and_keeps_owned_handle_after_index_drop_through_seeks_and_eof() {
    fn assert_send<T: Send>(_: &T) {}

    let fixture = Fixture::new();
    fixture.put("Data/Tone.wav", b"0123456789");
    fixture.put("Data/Empty.wav", b"");
    let directory = NativeDirectory::open(fixture.path()).unwrap();
    let mut reader = directory.open_stream("data/tone.WAV", 10).unwrap();
    let mut empty = directory.open_stream("data/empty.wav", 1).unwrap();
    assert_send(&reader);
    assert_send(&empty);
    drop(directory);

    assert_eq!(reader.info().path, "Data/Tone.wav");
    assert_eq!(reader.seek(SeekFrom::Start(2)).unwrap(), 2);
    let mut middle = [0; 3];
    reader.read_exact(&mut middle).unwrap();
    assert_eq!(&middle, b"234");
    assert_eq!(reader.seek(SeekFrom::Current(-2)).unwrap(), 3);
    assert_eq!(reader.seek(SeekFrom::End(-2)).unwrap(), 8);
    let mut tail = [0; 2];
    reader.read_exact(&mut tail).unwrap();
    assert_eq!(&tail, b"89");
    let mut at_end = [0xa5; 3];
    assert_eq!(reader.read(&mut at_end).unwrap(), 0);
    assert_eq!(at_end, [0xa5; 3]);
    assert_eq!(reader.seek(SeekFrom::Start(0)).unwrap(), 0);
    let mut complete = [0; 10];
    reader.read_exact(&mut complete).unwrap();
    assert_eq!(&complete, b"0123456789");

    assert_eq!(empty.info().bytes, 0);
    assert_eq!(empty.seek(SeekFrom::End(0)).unwrap(), 0);
    assert_eq!(empty.read(&mut at_end).unwrap(), 0);
    assert_eq!(at_end, [0xa5; 3]);
    assert_eq!(
        fs::read(fixture.path().join("Data/Tone.wav")).unwrap(),
        complete
    );
    assert!(
        fs::read(fixture.path().join("Data/Empty.wav"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn rejected_seeks_and_observable_mutation_leave_source_and_destination_bytes_untouched() {
    let fixture = Fixture::new();
    fixture.put("Tone.wav", b"original");
    let path = fixture.path().join("Tone.wav");
    // Make the later same-length write observable without sleeps or assumptions
    // about the filesystem's resolution for closely spaced current timestamps.
    // Windows needs write access to change a file's times.
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    let directory = NativeDirectory::open(fixture.path()).unwrap();
    let mut reader = directory.open_stream("tone.WAV", 8).unwrap();
    assert_eq!(reader.seek(SeekFrom::Start(2)).unwrap(), 2);
    for invalid in [
        SeekFrom::Current(-3),
        SeekFrom::End(1),
        SeekFrom::Start(u64::MAX),
    ] {
        let error = reader.seek(invalid).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert!(error.to_string().contains("Tone.wav"));
        assert_eq!(reader.stream_position().unwrap(), 2);
    }
    let mut next = [0];
    reader.read_exact(&mut next).unwrap();
    assert_eq!(next, [b'i']);
    assert_eq!(fs::read(&path).unwrap(), b"original");

    // This is an explicitly owned synthetic fixture, never an original asset.
    fs::write(&path, b"modified").unwrap();
    let mut destination = [0xa5; 3];
    let error = reader.read(&mut destination).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("Tone.wav"));
    assert_eq!(destination, [0xa5; 3]);
    assert!(reader.seek(SeekFrom::Start(0)).is_err());
    assert_eq!(reader.info().bytes, 8);
    assert_eq!(fs::read(&path).unwrap(), b"modified");
}
