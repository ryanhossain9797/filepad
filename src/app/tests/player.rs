use super::*;

#[rstest]
#[case("clip.mp4")]
#[case("song.flac")]
fn play_comes_first_for_video_and_audio_and_needs_opengl(#[case] name: &'static str) {
    let mut pad = Pad::new(one_file(name));
    assert_eq!(pad.selected_name(), name);
    pad.presses(&[Start, A]);
    assert!(pad.app().app().is_none(), "{name} opened something");
    let notice = pad.notice().unwrap_or_default();
    assert!(
        notice.starts_with(&format!("Can't play {name}: ")),
        "{notice}"
    );
    assert!(notice.contains("needs OpenGL"), "{notice}");
}

#[test]
fn play_isnt_offered_for_a_file_that_isnt_media() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.presses(&[Start, A]);
    assert!(
        pad.app().staged.is_some(),
        "the first option should have been Cut"
    );
    assert!(pad.notice().is_some_and(|n| n.starts_with("Cut ")));
}

struct WindowEngine {
    events: Vec<crate::embedded::player::engine::Event>,
}

impl crate::embedded::player::engine::Engine for WindowEngine {
    fn run(&mut self, _: crate::embedded::player::engine::Command) -> Result<(), String> {
        Ok(())
    }
    fn tracks(
        &self,
        _: crate::embedded::player::engine::TrackKind,
    ) -> Vec<crate::embedded::player::engine::Track> {
        Vec::new()
    }

    fn state(&self) -> crate::embedded::player::engine::State {
        crate::embedded::player::engine::State::default()
    }

    fn poll_event(&mut self) -> Option<crate::embedded::player::engine::Event> {
        self.events.pop()
    }

    fn render(&mut self, _: crate::embedded::player::engine::Target) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn the_explorer_leaves_window_state_to_the_compositor() {
    let mut pad = Pad::new(folders);
    for fullscreen in [true, false, true] {
        let viewport = pad
            .harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap();
        viewport.fullscreen = Some(fullscreen);
        viewport.maximized = Some(true);
        pad.harness.step();
        assert!(!window_commands(&pad).iter().any(|cmd| matches!(
            cmd,
            egui::ViewportCommand::Fullscreen(_) | egui::ViewportCommand::Maximized(_)
        )));
    }
}

#[test]
fn playback_failure_also_leaves_fullscreen() {
    let mut pad = Pad::new(|home| fs::write(home.join("clip.mp4"), []).unwrap());
    let player = crate::embedded::player::Player::with_engine(
        Box::new(WindowEngine {
            events: vec![crate::embedded::player::engine::Event::Failed(
                "decoder failed".to_owned(),
            )],
        }),
        &pad.path("clip.mp4"),
        "clip.mp4".to_owned(),
    );
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Player(player));
    pad.harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .fullscreen = Some(true);
    pad.harness.step();
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "clip.mp4");
    assert!(pad.notice().unwrap().contains("decoder failed"));
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
}

#[test]
fn the_player_controls_enter_fullscreen_and_b_leaves_it_back_to_the_video_in_the_explorer() {
    let mut pad = Pad::new(|home| fs::write(home.join("clip.mp4"), []).unwrap());
    let player = crate::embedded::player::Player::with_engine(
        Box::new(WindowEngine { events: Vec::new() }),
        &pad.path("clip.mp4"),
        "clip.mp4".into(),
    );
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Player(player));
    pad.harness.step();
    pad.presses(&[Right, Right, Right]);
    send(&mut pad, A, true);
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(true)));
    send(&mut pad, A, false);
    let viewport = pad
        .harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap();
    viewport.fullscreen = Some(true);
    viewport.maximized = Some(true);
    pad.harness.step();
    send(&mut pad, B, true);
    assert!(pad.app().app().is_some());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    send(&mut pad, B, false);
    send(&mut pad, B, true);
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "clip.mp4");
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    assert!(
        !window_commands(&pad)
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::Maximized(_)))
    );
}
