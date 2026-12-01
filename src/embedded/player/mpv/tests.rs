use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::time::{Duration, Instant};

use rsmpv::Node;
use rstest::rstest;

use super::{builder, load_file, parse_tracks};
use crate::embedded::player::engine::{Track, TrackKind};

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

fn track(fields: &[(&str, Node)]) -> Node {
    Node::Map(
        fields
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
}

fn text(value: &str) -> Node {
    Node::String(value.into())
}

#[rstest]
#[case::a_known_language_code(vec![("lang", text("jpn"))], Some("Japanese"))]
#[case::a_two_letter_code_with_a_title(
    vec![("lang", text("en")), ("title", text("Stereo"))],
    Some("English · Stereo")
)]
#[case::a_title_equal_to_the_language(
    vec![("lang", text("tha")), ("title", text("thai"))],
    Some("Thai")
)]
#[case::an_unknown_code_kept_as_it_is(
    vec![("lang", text("nld")), ("title", text(" Director "))],
    Some("nld · Director")
)]
#[case::an_undetermined_language(
    vec![("lang", text("und")), ("title", text("Dub"))],
    Some("Dub")
)]
#[case::nothing_to_name_it_by(vec![("lang", text("und"))], Some("Track 7"))]
#[case::an_external_file(vec![("external", Node::Flag(true))], Some("Track 7 · External"))]
#[case::another_kind_of_track(vec![("type", text("audio"))], None)]
#[case::no_id(vec![("id", Node::None)], None)]
fn track_labels_come_from_language_title_and_origin(
    #[case] extra: Vec<(&str, Node)>,
    #[case] want: Option<&str>,
) {
    let mut fields = vec![("type", text("sub")), ("id", Node::Int64(7))];
    for (key, value) in extra {
        fields.retain(|(k, _)| *k != key);
        fields.push((key, value));
    }
    fields.push(("selected", Node::Flag(true)));
    let got = parse_tracks(Node::Array(vec![track(&fields)]), TrackKind::Subtitle);
    let want: Vec<Track> = want
        .into_iter()
        .map(|label| Track {
            id: 7,
            label: label.into(),
            selected: true,
        })
        .collect();
    assert_eq!(got, want);
}

#[test]
fn no_track_list_means_no_tracks() {
    assert_eq!(parse_tracks(Node::None, TrackKind::Audio), Vec::new());
}

#[test]
fn the_tracks_fixture_lists_its_audio_and_subtitles() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tracks.mkv");
    let mut core = headless();
    load_file(&core, &path).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "the tracks fixture never loaded");
        if matches!(core.wait_event(0.05), Some(rsmpv::Event::FileLoaded)) {
            break;
        }
    }
    let labels = |kind| {
        parse_tracks(core.get_property("track-list").unwrap(), kind)
            .into_iter()
            .map(|track| (track.id, track.label))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(TrackKind::Audio),
        [
            (1, "English · Stereo".into()),
            (2, "Japanese · Commentary".into())
        ]
    );
    assert_eq!(
        labels(TrackKind::Subtitle),
        [(1, "English".into()), (2, "Thai".into())]
    );
}

#[test]
fn picking_tracks_and_turning_subtitles_off_reach_mpv() {
    use super::run_command;
    use crate::embedded::player::engine::Command;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tracks.mkv");
    let mut core = headless();
    load_file(&core, &path).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(core.wait_event(0.05), Some(rsmpv::Event::FileLoaded)) {
        assert!(Instant::now() < deadline, "the tracks fixture never loaded");
    }
    run_command(&core, Command::Audio(2)).unwrap();
    assert_eq!(core.get_property::<i64>("aid").unwrap(), 2);
    run_command(&core, Command::Subtitle(Some(2))).unwrap();
    assert_eq!(core.get_property::<i64>("sid").unwrap(), 2);
    run_command(&core, Command::Subtitle(None)).unwrap();
    assert_eq!(core.get_property::<String>("sid").unwrap(), "no");
}

#[rstest]
#[case(0.0, 0.0)]
#[case(37.5, 37.5)]
#[case(150.0, 100.0)]
#[case(-20.0, 0.0)]
fn the_saved_volume_is_set_before_loading_and_kept_in_range(#[case] saved: f64, #[case] want: f64) {
    let core = headless_at_volume(saved);
    assert_eq!(core.get_property::<f64>("volume").unwrap(), want, "{saved}");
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
    use crate::embedded::player::engine::Command;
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
        parse_tracks(media.tracks.clone(), TrackKind::Audio).len(),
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

#[test]
fn an_audio_file_loads_without_a_video_track() {
    let (mut core, mut media, _temp) = watched_clip(
        "tone.flac",
        include_bytes!("../../../../tests/data/tone.flac"),
    );
    pump(&mut core, &mut media, "the loaded audio", |m| {
        m.state.loaded
            && m.state.duration.is_some()
            && !parse_tracks(m.tracks.clone(), TrackKind::Audio).is_empty()
    });
    assert!(!media.state.has_video);
    assert_eq!(media.state.duration, Some(20.0));
    assert_eq!(
        parse_tracks(media.tracks.clone(), TrackKind::Audio).len(),
        1
    );
}

#[rstest]
#[case::earlier(-1.2, -1.2)]
#[case::later(0.3, 0.3)]
#[case::clamped_late(90.0, 60.0)]
#[case::clamped_early(-90.0, -60.0)]
fn the_subtitle_delay_reaches_mpv_within_a_minute_either_way(
    #[case] asked: f64,
    #[case] want: f64,
) {
    use super::run_command;
    use crate::embedded::player::engine::Command;
    let core = headless();
    run_command(&core, Command::SubtitleDelay(asked)).unwrap();
    let got = core.get_property::<f64>("sub-delay").unwrap();
    assert!((got - want).abs() < 1e-6, "{got} for {asked}");
}

#[test]
fn playing_a_file_never_reaches_a_server_it_names() {
    let server = crate::files::frame::outside::Server::new();
    let tmp = tempfile::tempdir().unwrap();
    for path in server.lures(tmp.path()) {
        let mut core = builder(false, 0.0)
            .unwrap()
            .set_property("vo", "null")
            .unwrap()
            .set_property("ao", "null")
            .unwrap()
            .build()
            .unwrap();
        for (name, value) in crate::files::frame::CONTAINED {
            assert_eq!(core.get_property::<String>(name).unwrap(), value, "{name}");
        }
        load_file(&core, &path).unwrap();
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline && !server.contacted() {
            core.wait_event(0.1);
        }
        assert!(!server.contacted(), "{} connected", path.display());
    }
}
