use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{builder, load_file};

fn headless() -> rsmpv::Mpv {
    headless_at_volume(100.0)
}

fn headless_at_volume(volume: f64) -> rsmpv::Mpv {
    builder(false, volume)
        .unwrap()
        .set_property("vo", "null")
        .unwrap()
        .set_property("ao", "null")
        .unwrap()
        .set_property("pause", true)
        .unwrap()
        .build()
        .unwrap()
}

#[test]
fn a_non_utf8_path_reaches_the_decoder() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp
        .path()
        .join(OsString::from_vec(b"clip-\xff.mp4".to_vec()));
    std::fs::write(&path, include_bytes!("../../../../tests/data/clip.mp4")).unwrap();
    let mut core = headless();
    load_file(&core, &path).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match core.wait_event(0.1) {
            Some(rsmpv::Event::FileLoaded) => {
                assert!(core.get_property::<f64>("duration").unwrap() > 0.0);
                assert!(core.get_property::<bool>("pause").unwrap());
                return;
            }
            Some(rsmpv::Event::EndFile {
                error: Some(error), ..
            }) => panic!("{error}"),
            _ => {}
        }
    }
    panic!("the clip never loaded");
}

#[test]
fn a_nul_in_a_path_is_reported() {
    let core = headless();
    let path = OsString::from_vec(b"bad\0path.mp4".to_vec());
    assert!(
        load_file(&core, Path::new(&path))
            .unwrap_err()
            .to_string()
            .contains("open the file")
    );
}

#[test]
fn real_track_metadata_selection_subtitle_off_and_volume_reach_mpv() {
    use super::{parse_tracks, run_command};
    use crate::embedded::player::engine::{Command, TrackKind};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("tracks.mkv");
    std::fs::write(&path, include_bytes!("../../../../tests/data/tracks.mkv")).unwrap();
    let mut core = headless();
    load_file(&core, &path).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "the tracks fixture never loaded");
        if matches!(core.wait_event(0.05), Some(rsmpv::Event::FileLoaded)) {
            break;
        }
    }
    let tracks = |kind| parse_tracks(core.get_property("track-list").unwrap(), kind);
    let audio = tracks(TrackKind::Audio);
    let subtitles = tracks(TrackKind::Subtitle);
    assert_eq!(audio.len(), 2);
    assert_eq!(subtitles.len(), 2);
    assert!(audio[0].label.contains("English"));
    assert!(audio[1].label.contains("Japanese"));
    assert!(subtitles[1].label.contains("Thai"));
    run_command(&core, Command::Audio(audio[1].id)).unwrap();
    assert_eq!(core.get_property::<i64>("aid").unwrap(), audio[1].id);
    run_command(&core, Command::Subtitle(Some(subtitles[1].id))).unwrap();
    assert_eq!(core.get_property::<i64>("sid").unwrap(), subtitles[1].id);
    run_command(&core, Command::Subtitle(None)).unwrap();
    assert_eq!(core.get_property::<String>("sid").unwrap(), "no");
    run_command(&core, Command::Volume(45.0)).unwrap();
    run_command(&core, Command::Mute(true)).unwrap();
    assert_eq!(core.get_property::<f64>("volume").unwrap(), 45.0);
    assert!(core.get_property::<bool>("mute").unwrap());
    run_command(&core, Command::SeekTo(1.0)).unwrap();
}

#[test]
fn audio_without_video_plays_seeks_pauses_and_replays_after_eof() {
    use super::run_command;
    use crate::embedded::player::engine::Command;

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("tone.flac");
    std::fs::write(&path, include_bytes!("../../../../tests/data/tone.flac")).unwrap();
    let mut core = headless();
    load_file(&core, &path).unwrap();
    wait_for(&mut core, |core| {
        core.get_property::<i64>("aid").is_ok_and(|id| id > 0)
            && core.get_property::<f64>("duration").is_ok()
    });
    assert_eq!(core.get_property::<f64>("duration").unwrap(), 20.0);
    assert!(core.get_property::<i64>("aid").is_ok_and(|id| id > 0));
    assert!(core.get_property::<i64>("vid").is_err());
    assert!(core.get_property::<bool>("seekable").unwrap());

    run_command(&core, Command::TogglePause).unwrap();
    wait_for(&mut core, |core| {
        core.get_property::<f64>("time-pos").is_ok_and(|t| t > 0.05)
    });
    run_command(&core, Command::TogglePause).unwrap();
    assert!(core.get_property::<bool>("pause").unwrap());
    run_command(&core, Command::SeekTo(10.0)).unwrap();
    wait_for(&mut core, |core| {
        core.get_property::<f64>("time-pos")
            .is_ok_and(|t| (t - 10.0).abs() < 0.5)
    });
    assert!(core.get_property::<bool>("pause").unwrap());
    run_command(&core, Command::TogglePause).unwrap();
    run_command(&core, Command::SeekTo(19.9)).unwrap();
    wait_for(&mut core, |core| {
        core.get_property::<bool>("eof-reached") == Ok(true)
    });
    run_command(&core, Command::TogglePause).unwrap();
    wait_for(&mut core, |core| {
        core.get_property::<bool>("eof-reached") == Ok(false)
            && core.get_property::<f64>("time-pos").is_ok_and(|t| t < 1.0)
    });
    assert!(!core.get_property::<bool>("pause").unwrap());
}

#[track_caller]
fn wait_for(core: &mut rsmpv::Mpv, ready: impl Fn(&rsmpv::Mpv) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if ready(core) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "playback never reached the expected state: time={:?}, paused={:?}, ended={:?}, seeking={:?}",
            core.get_property::<f64>("time-pos"),
            core.get_property::<bool>("pause"),
            core.get_property::<bool>("eof-reached"),
            core.get_property::<bool>("seeking"),
        );
        if let Some(rsmpv::Event::EndFile {
            error: Some(error), ..
        }) = core.wait_event(0.01)
        {
            panic!("{error}");
        }
    }
}

#[test]
fn saved_volume_is_applied_before_loading_and_survives_file_changes() {
    for volume in [0.0, 37.5, 100.0] {
        let mut core = headless_at_volume(volume);
        assert_eq!(core.get_property::<f64>("volume").unwrap(), volume);
        for name in ["clip.mp4", "tone.flac"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data")
                .join(name);
            load_file(&core, &path).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                assert!(Instant::now() < deadline, "{name} never loaded");
                if matches!(core.wait_event(0.05), Some(rsmpv::Event::FileLoaded)) {
                    break;
                }
            }
            assert_eq!(core.get_property::<f64>("volume").unwrap(), volume);
        }
    }
}

fn watched_clip(name: &str, bytes: &[u8]) -> (rsmpv::Mpv, super::Media, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    let core = headless();
    super::observe(&core).unwrap();
    load_file(&core, &path).unwrap();
    (core, super::Media::default(), temp)
}

fn pump(
    core: &mut rsmpv::Mpv,
    media: &mut super::Media,
    what: &str,
    done: impl Fn(&super::Media) -> bool,
) -> Vec<crate::embedded::player::engine::Event> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while !done(media) {
        assert!(Instant::now() < deadline, "mpv never reported {what}");
        if let Some(event) = core.wait_event(0.05) {
            events.extend(media.apply(event));
        }
    }
    events
}

#[test]
fn mpv_events_alone_keep_the_state_and_tracks_current() {
    use super::run_command;
    use crate::embedded::player::engine::{Command, TrackKind};
    let (mut core, mut media, _temp) = watched_clip(
        "clip.mp4",
        include_bytes!("../../../../tests/data/clip.mp4"),
    );
    let events = pump(&mut core, &mut media, "the loaded clip", |m| {
        m.state.loaded && m.state.has_video && m.state.duration.is_some() && m.state.seekable
    });
    assert_eq!(events, Vec::new());
    assert!(media.state.paused);
    assert!(!media.state.ended);
    assert_eq!(media.state.volume, 100.0);
    assert!(!media.state.muted);
    assert_eq!(
        super::parse_tracks(media.tracks.clone(), TrackKind::Audio).len(),
        1
    );

    run_command(&core, Command::Volume(40.0)).unwrap();
    run_command(&core, Command::Mute(true)).unwrap();
    pump(&mut core, &mut media, "the volume and mute", |m| {
        m.state.volume == 40.0 && m.state.muted
    });

    let duration = media.state.duration.unwrap();
    run_command(&core, Command::SeekTo(duration)).unwrap();
    run_command(&core, Command::TogglePause).unwrap();
    pump(&mut core, &mut media, "the end of the clip", |m| {
        m.state.ended
    });
    assert!(media.state.loaded);

    run_command(&core, Command::TogglePause).unwrap();
    pump(&mut core, &mut media, "the replay", |m| {
        !m.state.ended && !m.state.paused
    });

    core.command(&["stop"]).unwrap();
    let events = pump(&mut core, &mut media, "the stop", |m| !m.state.loaded);
    assert_eq!(events, Vec::new());
}

#[test]
fn a_file_mpv_cant_play_fails_and_unloads() {
    let (mut core, mut media, _temp) = watched_clip("notes.mp4", b"not a video at all");
    media.state.loaded = true;
    let events = pump(&mut core, &mut media, "the failure", |m| !m.state.loaded);
    assert!(
        matches!(
            events.as_slice(),
            [crate::embedded::player::engine::Event::Failed(_)]
        ),
        "{events:?}"
    );
}
