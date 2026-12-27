use super::controls::{Menu, SEEK_STEP};
use super::engine::{Command, Engine, Event, State, Target, Track, TrackKind};
use super::{Player, format_time};
use crate::input::Input;
use crate::input::gamepad::PadButton;
use egui_kittest::{Harness, kittest::Queryable};
use rstest::rstest;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

struct Fake {
    ran: Rc<RefCell<Vec<Command>>>,
    state: State,
    events: Vec<Event>,
    reject_commands: bool,
    lagging: bool,
    audio: Vec<Track>,
    subtitles: Vec<Track>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            ran: Rc::default(),
            state: State {
                loaded: true,
                has_video: true,
                time: Some(20.0),
                duration: Some(120.0),
                volume: 60.0,
                seekable: true,
                ..State::default()
            },
            events: Vec::new(),
            reject_commands: false,
            lagging: false,
            audio: vec![
                Track {
                    id: 7,
                    label: "English".into(),
                    selected: true,
                },
                Track {
                    id: 19,
                    label: "Japanese".into(),
                    selected: false,
                },
            ],
            subtitles: vec![
                Track {
                    id: 5,
                    label: "English subtitles".into(),
                    selected: true,
                },
                Track {
                    id: 42,
                    label: "Thai subtitles".into(),
                    selected: false,
                },
            ],
        }
    }
}

impl Engine for Fake {
    fn run(&mut self, command: Command) -> Result<(), String> {
        self.ran.borrow_mut().push(command);
        if self.reject_commands {
            return Err("Track is unavailable".into());
        }
        if self.lagging {
            return Ok(());
        }
        match command {
            Command::TogglePause => self.state.paused = !self.state.paused,
            Command::Volume(value) => self.state.volume = value,
            Command::Mute(value) => self.state.muted = value,
            Command::Audio(id) => {
                for track in &mut self.audio {
                    track.selected = track.id == id;
                }
            }
            Command::Subtitle(id) => {
                for track in &mut self.subtitles {
                    track.selected = Some(track.id) == id;
                }
            }
            Command::SubtitleDelay(seconds) => self.state.sub_delay = seconds,
            _ => {}
        }
        Ok(())
    }
    fn state(&self) -> State {
        self.state
    }
    fn tracks(&self, kind: TrackKind) -> Vec<Track> {
        match kind {
            TrackKind::Audio => self.audio.clone(),
            TrackKind::Subtitle => self.subtitles.clone(),
        }
    }
    fn poll_event(&mut self) -> Option<Event> {
        self.events.pop()
    }
    fn render(&mut self, _: Target) -> Result<(), String> {
        Ok(())
    }
}

fn player(engine: Fake) -> Player {
    Player::with_engine(
        Box::new(engine),
        Path::new("/v/clip.mkv"),
        "clip.mkv".into(),
    )
}

#[test]
fn controller_selects_track_ids_not_list_offsets_and_can_disable_subtitles() {
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    for input in [
        Input::Right,
        Input::Right,
        Input::Confirm,
        Input::Right,
        Input::Confirm,
    ] {
        assert!(!player.handle(input, &ctx));
    }
    assert_eq!(*ran.borrow(), [Command::Audio(19)]);
    assert_eq!(player.controls.menu, Some(Menu::Tracks));
    assert!(player.audio[1].selected);
    assert!(player.subtitles[0].selected);
    for input in [Input::Down, Input::Right, Input::Confirm] {
        player.handle(input, &ctx);
    }
    assert_eq!(ran.borrow().last(), Some(&Command::Subtitle(Some(42))));
    assert!(player.audio[1].selected);
    assert!(player.subtitles[1].selected);
    for input in [Input::Left, Input::Left, Input::Confirm] {
        player.handle(input, &ctx);
    }
    assert_eq!(ran.borrow().last(), Some(&Command::Subtitle(None)));
    assert!(!player.subtitles.iter().any(|t| t.selected));
    assert!(player.audio[1].selected);
    assert!(!player.handle(Input::Back, &ctx));
    assert!(!player.controls.bar.visible);
    assert!(player.handle(Input::Back, &ctx));
}

#[test]
fn controller_seek_and_player_volume_use_the_engine() {
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    for input in [
        Input::Confirm,
        Input::Up,
        Input::Right,
        Input::Down,
        Input::Right,
        Input::Confirm,
        Input::Up,
        Input::Confirm,
        Input::Confirm,
        Input::Back,
    ] {
        assert!(!player.handle(input, &ctx));
    }
    assert_eq!(
        *ran.borrow(),
        [
            Command::TogglePause,
            Command::Seek(SEEK_STEP),
            Command::Volume(65.0),
            Command::Mute(true),
            Command::Mute(false),
        ]
    );
    assert_eq!(player.controls.menu, None);
}

#[test]
fn poll_reports_engine_events_and_a_broken_surface_once() {
    let mut player = player(Fake {
        events: vec![Event::Failed("unrecognized file format".into())],
        ..Fake::default()
    });
    assert_eq!(
        player.poll(),
        Some(Event::Failed("unrecognized file format".into()))
    );
    player.broken = Some("couldn't make a 1280×800 video surface".into());
    assert_eq!(
        player.poll(),
        Some(Event::Failed(
            "couldn't make a 1280×800 video surface".into()
        ))
    );
    assert_eq!(player.poll(), None);
}

fn assert_visible(harness: &Harness<'_, Player>, label: &str) {
    let role = if label == "Playback position" {
        egui::Role::Slider
    } else {
        egui::Role::RadioButton
    };
    let rect = harness
        .query_by_role_and_label(role, label)
        .unwrap_or_else(|| harness.get_by_role_and_label(egui::Role::Button, label))
        .rect();
    assert!(
        harness.ctx.content_rect().contains_rect(rect),
        "{label} {rect:?}"
    );
}

fn larger_text(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (egui::TextStyle::Body, 18.0),
            (egui::TextStyle::Button, 18.0),
            (egui::TextStyle::Heading, 26.0),
            (egui::TextStyle::Small, 14.0),
        ] {
            style.text_styles.get_mut(&kind).unwrap().size = size;
        }
    });
}

fn many_audio_tracks() -> Fake {
    let mut engine = Fake::default();
    for id in 20..50 {
        engine.audio.push(Track {
            id,
            label: format!("Audio language {id}"),
            selected: false,
        });
    }
    engine
}

fn small_overlay(engine: Fake) -> Harness<'static, Player> {
    let harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([320.0, 200.0])
        .build_ui_state(
            |ui, player: &mut Player| {
                player.overlay(ui, ui.ctx().content_rect());
            },
            player(engine),
        );
    larger_text(&harness.ctx);
    harness
}

#[test]
fn controls_and_nested_menus_fit_a_small_window_at_200_percent() {
    let mut harness = small_overlay(many_audio_tracks());
    harness.run_steps(5);
    for label in [
        "Pause",
        "Volume",
        "Tracks",
        "Fullscreen",
        "Hide",
        "Playback position",
    ] {
        assert_visible(&harness, label);
    }
    let ctx = harness.ctx.clone();
    for input in [Input::Right, Input::Right, Input::Confirm] {
        harness.state_mut().handle(input, &ctx);
    }
    harness.run_steps(10);
    assert_visible(&harness, "English");
    assert_visible(&harness, "Back");
    for _ in 0..31 {
        harness.state_mut().handle(Input::Down, &ctx);
    }
    harness.run_steps(30);
    assert_visible(&harness, "Audio language 49");
    for size in [egui::vec2(640.0, 400.0), egui::vec2(320.0, 200.0)] {
        harness.set_size(size);
        harness.run_steps(10);
        assert_visible(&harness, "Audio language 49");
    }
    harness.state_mut().handle(Input::Back, &ctx);
    for input in [Input::Menu, Input::Right, Input::Confirm] {
        harness.state_mut().handle(input, &ctx);
    }
    harness.run_steps(10);
    assert_eq!(harness.state().controls.menu, Some(Menu::Volume));
    assert_visible(&harness, "Mute");
    assert_visible(&harness, "Back");
}

#[test]
fn the_mouse_wheel_scrolls_a_menu_until_the_controller_moves_again() {
    let mut harness = small_overlay(many_audio_tracks());
    harness.run_steps(5);
    let ctx = harness.ctx.clone();
    for input in [Input::Right, Input::Right, Input::Confirm] {
        harness.state_mut().handle(input, &ctx);
    }
    for _ in 0..31 {
        harness.state_mut().handle(Input::Down, &ctx);
    }
    harness.run_steps(30);
    assert_visible(&harness, "Audio language 49");
    harness
        .get_by_role_and_label(egui::Role::RadioButton, "Audio language 49")
        .hover();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(30);
    assert!(
        !harness.ctx.content_rect().contains_rect(
            harness
                .get_by_role_and_label(egui::Role::RadioButton, "Audio language 49")
                .rect()
        ),
        "mouse scrolling was pulled back to the controller selection"
    );
    for input in [Input::Up, Input::Down] {
        harness.state_mut().handle(input, &ctx);
    }
    harness.run_steps(30);
    assert_visible(&harness, "Audio language 49");
}

#[test]
fn times_read_like_a_player() {
    assert_eq!(format_time(0.0), "0:00");
    assert_eq!(format_time(65.9), "1:05");
    assert_eq!(format_time(3725.0), "1:02:05");
    assert_eq!(format_time(-3.0), "0:00");
}

#[test]
fn mouse_seekbar_click_sends_an_absolute_seek() {
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([640.0, 400.0])
        .build_ui_state(
            |ui, player: &mut Player| player.overlay(ui, ui.ctx().content_rect()),
            player(engine),
        );
    harness.run_steps(5);
    harness
        .get_by_role_and_label(egui::Role::Slider, "Playback position")
        .click();
    harness.run_steps(3);
    assert!(
        ran.borrow()
            .iter()
            .any(|cmd| matches!(cmd,Command::SeekTo(seconds) if (*seconds-60.0).abs()<1.0))
    );
    assert!(!ran.borrow().contains(&Command::TogglePause));
}

#[test]
fn without_audio_tracks_the_picker_starts_at_subtitles_off() {
    let engine = Fake {
        audio: Vec::new(),
        ..Fake::default()
    };
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    for input in [
        Input::Right,
        Input::Right,
        Input::Confirm,
        Input::Right,
        Input::Confirm,
    ] {
        assert!(!player.handle(input, &ctx));
    }
    assert_eq!(player.controls.menu, Some(Menu::Tracks));
    assert_eq!(player.track_label(0), "Subtitles off");
    assert_eq!(*ran.borrow(), [Command::Subtitle(Some(5))]);
}

#[test]
fn rejected_track_selection_keeps_the_menu_open_and_playback_alive() {
    let mut player = player(Fake {
        reject_commands: true,
        ..Fake::default()
    });
    let ctx = egui::Context::default();
    for input in [
        Input::Right,
        Input::Right,
        Input::Confirm,
        Input::Right,
        Input::Confirm,
    ] {
        assert!(!player.handle(input, &ctx));
    }
    assert_eq!(player.controls.menu, Some(Menu::Tracks));
    assert_eq!(player.notice.as_deref(), Some("Track is unavailable"));
    assert!(!player.handle(Input::Back, &ctx));
    assert!(player.handle(Input::Back, &ctx));
}

#[rstest]
#[case(false, true)]
#[case(true, false)]
fn the_fullscreen_control_follows_the_window_state(
    #[case] fullscreen: bool,
    #[case] expected: bool,
) {
    let mut player = player(Fake::default());
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .fullscreen = Some(fullscreen);
    let mut output = ctx.run_ui(input, |ui| {
        for input in [Input::Right, Input::Right, Input::Right, Input::Confirm] {
            assert!(!player.handle(input, ui.ctx()));
        }
    });
    output.textures_delta.clear();
    let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&egui::ViewportCommand::Fullscreen(expected)));
}

#[test]
fn inhibition_follows_loaded_playback_pause_eof_replay_and_drop() {
    let mut player = player(Fake {
        state: State {
            loaded: false,
            ..Fake::default().state
        },
        ..Fake::default()
    });
    let (inhibit, changes) = crate::platform::inhibit::Inhibitor::recording();
    player.inhibit = Some(inhibit);
    assert_eq!(player.poll(), None);
    assert!(changes.try_recv().is_err());

    player.engine = Box::new(Fake::default());
    player.poll();
    assert_eq!(changes.try_recv(), Ok(true));
    player.poll();
    assert!(changes.try_recv().is_err());
    let ctx = egui::Context::default();
    player.handle(Input::Confirm, &ctx);
    assert_eq!(changes.try_recv(), Ok(false));
    player.handle(Input::Confirm, &ctx);
    assert_eq!(changes.try_recv(), Ok(true));

    player.engine = Box::new(Fake {
        state: State {
            ended: true,
            ..Fake::default().state
        },
        ..Fake::default()
    });
    player.poll();
    assert_eq!(changes.try_recv(), Ok(false));
    player.engine = Box::new(Fake::default());
    player.poll();
    assert_eq!(changes.try_recv(), Ok(true));
    drop(player);
    assert_eq!(
        changes.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    );
}

#[test]
fn failed_playback_releases_inhibition() {
    let mut player = player(Fake::default());
    let (inhibit, changes) = crate::platform::inhibit::Inhibitor::recording();
    player.inhibit = Some(inhibit);
    player.poll();
    assert_eq!(changes.try_recv(), Ok(true));
    player.engine = Box::new(Fake {
        events: vec![Event::Failed("decoder failed".into())],
        ..Fake::default()
    });
    assert!(matches!(player.poll(), Some(Event::Failed(_))));
    assert_eq!(changes.try_recv(), Ok(false));
}

fn shows_text(harness: &Harness<'_, Player>, wanted: &str) -> bool {
    harness.output().shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == wanted)
            && harness
                .ctx
                .content_rect()
                .contains_rect(shape.shape.visual_bounding_rect())
    })
}

#[rstest]
#[case([640.0, 400.0])]
#[case([320.0, 200.0])]
fn audio_shows_its_title_and_status_only_while_the_controls_are_hidden(#[case] size: [f32; 2]) {
    let mut player = player(Fake {
        state: State {
            has_video: false,
            paused: true,
            ..Fake::default().state
        },
        ..Fake::default()
    });
    player.name = "song.flac".into();
    let mut harness = Harness::builder().with_size(size).build_ui_state(
        |ui, player: &mut Player| {
            player.presentation(ui, ui.ctx().content_rect(), player.engine.state());
        },
        player,
    );
    harness.run_steps(5);
    let status = "Paused · 0:20 / 2:00";
    assert!(harness.query_by_label(status).is_none(), "{size:?}");
    for label in ["Play", "Volume", "Tracks", "Fullscreen", "Hide"] {
        let button = harness.get_by_role_and_label(egui::Role::Button, label);
        assert!(harness.ctx.content_rect().contains_rect(button.rect()));
    }
    let ctx = harness.ctx.clone();
    harness.state_mut().handle(Input::Menu, &ctx);
    harness.run_steps(3);
    let label = harness.get_by_label(status);
    assert!(harness.ctx.content_rect().contains_rect(label.rect()));
    assert!(shows_text(&harness, "song.flac"), "{size:?}");
    assert!(
        harness
            .query_by_role_and_label(egui::Role::Button, "Play")
            .is_none()
    );
    harness.state_mut().handle(Input::Menu, &ctx);
    harness.run_steps(3);
    assert!(harness.query_by_label(status).is_none(), "{size:?}");
}

#[rstest]
#[case(false, false, false, true)]
#[case(false, true, false, false)]
#[case(false, false, true, false)]
#[case(true, false, false, false)]
fn the_clock_timer_only_runs_for_playing_audio(
    #[case] has_video: bool,
    #[case] paused: bool,
    #[case] ended: bool,
    #[case] ticking: bool,
) {
    use std::time::Duration;
    let mut player = player(Fake {
        state: State {
            has_video,
            paused,
            ended,
            ..Fake::default().state
        },
        ..Fake::default()
    });
    player.controls.hide();
    let mut harness = Harness::builder().with_size([640.0, 400.0]).build_ui_state(
        |ui, player: &mut Player| {
            player.presentation(ui, ui.ctx().content_rect(), player.engine.state());
        },
        player,
    );
    harness.run_steps(6);
    let delay = harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    if ticking {
        assert!(delay <= Duration::from_millis(250), "{delay:?}");
    } else {
        assert!(delay > Duration::from_secs(1), "{delay:?}");
    }
}

#[test]
fn refreshing_tracks_preserves_focus_by_kind_and_id_and_handles_removal() {
    let mut player = player(Fake::default());
    player.reload_tracks(true);
    player.controls.selected = 4;
    let mut replacement = Fake::default();
    replacement.audio.reverse();
    replacement.audio.push(Track {
        id: 42,
        label: "Audio with shared ID".into(),
        selected: false,
    });
    player.engine = Box::new(replacement);
    player.reload_tracks(false);
    assert_eq!(player.controls.selected, 5);
    assert_eq!(player.track_command(5), Some(Command::Subtitle(Some(42))));
    player.controls.selected = 3;
    player.engine = Box::new(Fake::default());
    player.reload_tracks(false);
    assert_eq!(player.controls.selected, 2);
    assert_eq!(player.track_command(2), Some(Command::Subtitle(None)));
    player.controls.selected = 4;
    player.engine = Box::new(Fake {
        audio: Vec::new(),
        subtitles: Vec::new(),
        ..Fake::default()
    });
    player.reload_tracks(false);
    assert_eq!(player.controls.selected, 0);
    assert_eq!(player.track_command(0), Some(Command::Subtitle(None)));
}

#[test]
fn track_picker_has_separate_rows_and_independent_radios_with_pointer_selection() {
    let mut engine = Fake::default();
    engine.audio[0].id = engine.subtitles[0].id;
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    player.perform(super::controls::Action::Open(Menu::Tracks), &ctx);
    let mut harness = Harness::builder()
        .with_size([1280.0, 800.0])
        .build_ui_state(
            |ui, player: &mut Player| player.overlay(ui, ui.ctx().content_rect()),
            player,
        );
    harness.run_steps(5);
    let audio = harness.get_by_role_and_label(egui::Role::RadioButton, "English");
    let subtitle = harness.get_by_role_and_label(egui::Role::RadioButton, "English subtitles");
    assert!(audio.rect().bottom() < subtitle.rect().top());
    harness
        .get_by_role_and_label(egui::Role::RadioButton, "Japanese")
        .click();
    harness.run_steps(3);
    harness
        .get_by_role_and_label(egui::Role::RadioButton, "Thai subtitles")
        .click();
    harness.run_steps(3);
    assert_eq!(
        *ran.borrow(),
        [Command::Audio(19), Command::Subtitle(Some(42))]
    );
    assert!(harness.state().audio[1].selected);
    assert!(harness.state().subtitles[1].selected);
    assert_eq!(harness.state().controls.menu, Some(Menu::Tracks));
}

#[rstest]
#[case::audio_tracks(false)]
#[case::subtitle_tracks(true)]
fn track_refresh_never_retargets_a_pointer_click_to_a_different_track(#[case] subtitles: bool) {
    let mut player = player(Fake::default());
    let ctx = egui::Context::default();
    player.perform(super::controls::Action::Open(Menu::Tracks), &ctx);
    let mut harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([1280.0, 800.0])
        .build_ui_state(
            |ui, player: &mut Player| player.overlay(ui, ui.ctx().content_rect()),
            player,
        );
    harness.run_steps(5);
    let label = if subtitles {
        "Thai subtitles"
    } else {
        "Japanese"
    };
    let target = harness
        .get_by_role_and_label(egui::Role::RadioButton, label)
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(target));
    let event = |pressed| egui::Event::PointerButton {
        pos: target,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(event(true));
    harness.run_steps(2);
    let mut changed = Fake::default();
    if subtitles {
        changed.subtitles.reverse();
    } else {
        changed.audio.reverse();
    }
    let ran = changed.ran.clone();
    harness.state_mut().engine = Box::new(changed);
    harness.state_mut().reload_tracks(false);
    harness.event(event(false));
    harness.run_steps(3);
    let intended = if subtitles {
        Command::Subtitle(Some(42))
    } else {
        Command::Audio(19)
    };
    assert!(
        ran.borrow().iter().all(|&command| command == intended),
        "click applied to a replacement track: {:?}",
        ran.borrow()
    );
}

#[test]
fn track_picker_exposes_the_full_focused_title_without_mouse_hover() {
    let prefix = "English · Dolby TrueHD 7.1 Surround sound";
    let original = format!("{prefix} - Original audio");
    let commentary = format!("{prefix} - Director commentary");
    let mut engine = Fake::default();
    engine.audio[0].label.clone_from(&original);
    engine.audio[1].label.clone_from(&commentary);
    let mut player = player(engine);
    let ctx = egui::Context::default();
    player.perform(super::controls::Action::Open(Menu::Tracks), &ctx);
    let mut harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([320.0, 200.0])
        .build_ui_state(
            |ui, player: &mut Player| player.overlay(ui, ui.ctx().content_rect()),
            player,
        );
    harness.run_steps(5);
    let title = harness.get_by_role_and_label(egui::Role::Label, &original);
    assert!(harness.ctx.content_rect().contains_rect(title.rect()));
    let title_x = |harness: &Harness<'_, Player>| {
        harness
            .output()
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.job.text == original
                    && !text.galley.elided
                {
                    Some(text.pos.x)
                } else {
                    None
                }
            })
            .unwrap()
    };
    let start = title_x(&harness);
    harness.run_steps(240);
    assert!(harness.state().controls.bar.visible);
    assert!(title_x(&harness) < start, "full title did not scroll");
    let ctx = harness.ctx.clone();
    harness.state_mut().handle(Input::Down, &ctx);
    harness.run_steps(5);
    let title = harness.get_by_role_and_label(egui::Role::Label, &commentary);
    assert!(harness.ctx.content_rect().contains_rect(title.rect()));
    assert_visible(&harness, "Back");
}

#[test]
fn track_picker_keeps_titles_and_errors_visible_in_a_small_window() {
    let mut player = player(Fake {
        reject_commands: true,
        ..Fake::default()
    });
    let ctx = egui::Context::default();
    player.perform(super::controls::Action::Open(Menu::Tracks), &ctx);
    player.perform(super::controls::Action::ChooseTrack(1), &ctx);
    let mut harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([320.0, 200.0])
        .build_ui_state(
            |ui, player: &mut Player| player.overlay(ui, ui.ctx().content_rect()),
            player,
        );
    larger_text(&harness.ctx);
    harness.run_steps(10);
    assert_visible(&harness, "Back");
    let error = harness.get_by_label("Track is unavailable").rect();
    assert!(harness.ctx.content_rect().contains_rect(error));
    let title = harness
        .get_by_role_and_label(egui::Role::Label, "Japanese")
        .rect();
    assert!(harness.ctx.content_rect().contains_rect(title));
}

#[test]
fn controller_and_mouse_volume_changes_are_saved_and_failed_commands_are_not() {
    use crate::settings::Settings;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    let mut player = player(Fake::default());
    let ctx = egui::Context::default();
    for input in [Input::Right, Input::Confirm, Input::Down] {
        player.handle(input, &ctx);
        player.save_volume(&mut settings);
    }
    assert_eq!(Settings::load_from(path.clone()).0.player_volume(), 55.0);
    let mut harness = Harness::builder().with_size([640.0, 400.0]).build_ui_state(
        |ui, (player, settings): &mut (Player, Settings)| {
            player.overlay(ui, ui.ctx().content_rect());
            player.save_volume(settings);
        },
        (player, settings),
    );
    harness.run_steps(5);
    harness
        .get_by_role_and_label(egui::Role::Slider, "Volume")
        .click();
    harness.run_steps(3);
    let saved = Settings::load_from(path.clone()).0.player_volume();
    assert!((saved - 50.0).abs() < 1.0, "{saved}");
    let (player, settings) = harness.state_mut();
    player.engine = Box::new(Fake {
        reject_commands: true,
        ..Fake::default()
    });
    player.handle(Input::Up, &ctx);
    player.save_volume(settings);
    assert_eq!(Settings::load_from(path).0.player_volume(), saved);
}

#[test]
fn a_failed_volume_save_is_visible_and_keeps_the_live_preference() {
    use crate::settings::Settings;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path);
    std::fs::create_dir(dir.path().join("settings.toml.filepad-part")).unwrap();
    let mut player = player(Fake::default());
    player.run(Command::Volume(35.0));
    player.save_volume(&mut settings);
    assert_eq!(settings.player_volume(), 35.0);
    assert!(player.notice.as_deref().unwrap().contains("Couldn't save"));
}

#[rstest]
#[case(PadButton::Left, -1.0)]
#[case(PadButton::Right, 1.0)]
fn held_seeking_grows_its_step_in_both_directions_and_a_fresh_press_stays_precise(
    #[case] button: PadButton,
    #[case] direction: f64,
) {
    use crate::input::Mapper;
    use std::time::{Duration, Instant};
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    player.handle(Input::Up, &ctx);
    let mut mapper = Mapper::default();
    let start = Instant::now();
    mapper.pad(button, true, start);
    for elapsed in (0..=2500).step_by(16) {
        let now = start + Duration::from_millis(elapsed);
        let (inputs, _) = mapper.take(now);
        player.hold(mapper.held(now));
        for input in inputs {
            player.handle(input, &ctx);
        }
    }
    let steps: Vec<f64> = ran
        .borrow()
        .iter()
        .map(|command| match command {
            Command::Seek(seconds) => seconds * direction,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(steps.first(), Some(&SEEK_STEP));
    assert!(steps.windows(2).all(|pair| pair[0] <= pair[1]), "{steps:?}");
    for step in [30.0, 60.0, 120.0] {
        assert!(steps.contains(&step), "{steps:?}");
    }
    let release = start + Duration::from_secs(5);
    mapper.pad(button, false, release);
    mapper.pad(button, true, release);
    let (inputs, _) = mapper.take(release);
    player.hold(mapper.held(release));
    for input in inputs {
        player.handle(input, &ctx);
    }
    assert_eq!(
        ran.borrow().last(),
        Some(&Command::Seek(direction * SEEK_STEP))
    );
}

#[test]
fn holding_off_the_seekbar_moves_between_buttons_one_at_a_time() {
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    player.hold(std::time::Duration::from_secs(5));
    player.handle(Input::Right, &ctx);
    assert_eq!(player.controls.button, 1);
    assert!(ran.borrow().is_empty());
}

#[test]
fn the_volume_sent_is_saved_before_mpv_reports_it() {
    use crate::settings::Settings;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    let mut player = player(Fake {
        lagging: true,
        ..Fake::default()
    });
    let ctx = egui::Context::default();
    for input in [Input::Right, Input::Confirm, Input::Down] {
        player.handle(input, &ctx);
    }
    player.save_volume(&mut settings);
    assert_eq!(Settings::load_from(path).0.player_volume(), 55.0);
}

#[test]
fn a_volume_drag_is_saved_once_when_it_ends() {
    use crate::settings::Settings;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    let mut player = player(Fake::default());
    player.dragging_volume = true;
    for volume in [40.0, 30.0, 20.0] {
        player.run(Command::Volume(volume));
        player.save_volume(&mut settings);
        assert!(!path.exists());
    }
    player.finish_volume(&mut settings);
    assert_eq!(Settings::load_from(path).0.player_volume(), 20.0);
}

#[test]
fn a_volume_drag_cut_short_by_hiding_the_controls_still_saves() {
    use crate::settings::Settings;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (settings, _) = Settings::load_from(path.clone());
    let mut harness = Harness::builder()
        .with_step_dt(1.0 / 60.0)
        .with_size([640.0, 400.0])
        .build_ui_state(
            |ui, (player, settings): &mut (Player, Settings)| {
                player.overlay(ui, ui.ctx().content_rect());
                player.save_volume(settings);
            },
            (player(Fake::default()), settings),
        );
    harness.run_steps(3);
    let ctx = harness.ctx.clone();
    for input in [Input::Right, Input::Confirm] {
        harness.state_mut().0.handle(input, &ctx);
    }
    harness.run_steps(5);
    let slider = harness
        .get_by_role_and_label(egui::Role::Slider, "Volume")
        .rect();
    let pointer = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(egui::Event::PointerMoved(slider.center()));
    harness.event(pointer(slider.center(), true));
    harness.run_steps(2);
    let lower = slider.center() + egui::vec2(0.0, slider.height() * 0.25);
    harness.event(egui::Event::PointerMoved(lower));
    harness.run_steps(3);
    let dragged = harness.state().0.engine.state().volume;
    assert!(dragged < 50.0, "{dragged}");
    assert!(!path.exists(), "saved mid-drag");
    harness.state_mut().0.handle(Input::Menu, &ctx);
    harness.run_steps(3);
    assert_eq!(Settings::load_from(path).0.player_volume(), dragged);
}

fn to_sync_tile(player: &mut Player, ctx: &egui::Context) {
    for input in [
        Input::Right,
        Input::Right,
        Input::Confirm,
        Input::Down,
        Input::Right,
        Input::Right,
        Input::Right,
    ] {
        player.handle(input, ctx);
    }
    assert_eq!(
        player.track_label(player.controls.selected),
        "Sync subtitles"
    );
}

#[test]
fn sync_subtitles_is_the_last_tile_in_tracks_and_pauses_until_its_closed() {
    let engine = Fake::default();
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    to_sync_tile(&mut player, &ctx);
    player.reload_tracks(false);
    assert_eq!(player.controls.selected, player.sync_index());
    player.handle(Input::Confirm, &ctx);
    assert_eq!(player.controls.menu, Some(Menu::Sync));
    assert!(player.engine.state().paused);
    for _ in 0..3 {
        player.handle(Input::Left, &ctx);
    }
    player.handle(Input::Back, &ctx);
    assert_eq!(player.controls.menu, None);
    assert!(!player.engine.state().paused);
    assert_eq!(
        *ran.borrow(),
        [
            Command::TogglePause,
            Command::SubtitleDelay(-0.1),
            Command::SubtitleDelay(-0.2),
            Command::SubtitleDelay(-0.3),
            Command::TogglePause,
        ]
    );
}

#[test]
fn a_paused_video_stays_paused_after_syncing() {
    let mut engine = Fake::default();
    engine.state.paused = true;
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    to_sync_tile(&mut player, &ctx);
    player.handle(Input::Confirm, &ctx);
    player.handle(Input::Back, &ctx);
    assert!(player.engine.state().paused);
    assert_eq!(*ran.borrow(), []);
}

#[test]
fn sync_subtitles_is_refused_with_subtitles_off() {
    let mut engine = Fake::default();
    for track in &mut engine.subtitles {
        track.selected = false;
    }
    let ran = engine.ran.clone();
    let mut player = player(engine);
    let ctx = egui::Context::default();
    to_sync_tile(&mut player, &ctx);
    player.handle(Input::Confirm, &ctx);
    assert_eq!(player.controls.menu, Some(Menu::Tracks));
    assert_eq!(
        player.notice.as_deref(),
        Some("Choose a subtitle track first")
    );
    assert_eq!(*ran.borrow(), []);
}
