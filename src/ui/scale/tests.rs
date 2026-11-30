use rstest::rstest;

use super::*;

fn settings() -> (tempfile::TempDir, Settings) {
    let dir = tempfile::tempdir().unwrap();
    let (settings, problem) = Settings::load_from(dir.path().join("settings.toml"));
    assert!(problem.is_none());
    (dir, settings)
}

fn unscanned(fit: bool) -> Scale {
    Scale {
        displays: Displays::without_sysfs(),
        ..Scale::new(fit)
    }
}

fn display(name: &str) -> Display {
    Display {
        key: name.to_owned(),
        name: name.to_owned(),
    }
}

#[rstest]
#[case(1.0)]
#[case(2.25)]
#[case(3.0)]
fn fitting_uses_real_pixels_and_ignores_guessed_dpi(#[case] native: f32) {
    assert_eq!(base_scale(true, native, vec2(1280.0, 800.0)), 1.0);
    assert_eq!(base_scale(true, native, vec2(1920.0, 1080.0)), 1.35);
    assert_eq!(base_scale(true, native, vec2(3840.0, 2160.0)), 2.7);
    assert_eq!(base_scale(false, native, vec2(3840.0, 2160.0)), native);
}

fn at(scale: &mut Scale, name: &str, now: f64, settings: &Settings) {
    scale.update_display(display(name), now, settings);
    scale.update_display(display(name), now + 0.5, settings);
}

#[test]
fn displays_remember_separate_zoom_and_a_new_one_starts_at_100() {
    let (_dir, mut settings) = settings();
    let mut scale = unscanned(true);
    at(&mut scale, "panel", 0.0, &settings);
    scale.change(ZoomAction::In, &mut settings).unwrap();
    at(&mut scale, "TV", 1.0, &settings);
    assert_eq!(scale.percent(), 100);
    scale.change(ZoomAction::Out, &mut settings).unwrap();
    at(&mut scale, "panel", 2.0, &settings);
    assert_eq!(scale.percent(), 110);
    at(&mut scale, "TV", 3.0, &settings);
    assert_eq!(scale.percent(), 90);
}

#[test]
fn a_window_straddling_displays_does_not_flip_flop() {
    let (_dir, settings) = settings();
    let mut scale = unscanned(false);
    scale.update_display(display("one"), 0.0, &settings);
    scale.update_display(display("two"), 0.1, &settings);
    scale.update_display(display("one"), 0.4, &settings);
    scale.update_display(display("two"), 0.5, &settings);
    scale.update_display(display("two"), 0.99, &settings);
    assert_eq!(scale.display_name(), "one");
    scale.update_display(display("two"), 1.0, &settings);
    assert_eq!(scale.display_name(), "two");
    scale.update_display(display("three"), 1.01, &settings);
    assert_eq!(scale.display_name(), "two");
    scale.update_display(display("three"), 1.51, &settings);
    assert_eq!(scale.display_name(), "three");
}

#[test]
fn zoom_changed_while_a_display_is_settling_isnt_saved_under_either() {
    let (_dir, mut settings) = settings();
    let mut scale = unscanned(false);
    scale.update_display(display("panel"), 0.0, &settings);
    scale.update_display(display("TV"), 1.0, &settings);
    scale.change(ZoomAction::In, &mut settings).unwrap();
    assert_eq!(scale.percent(), 110);
    assert_eq!(settings.zoom("panel"), Zoom::DEFAULT);
    assert_eq!(settings.zoom("TV"), Zoom::DEFAULT);
    scale.update_display(display("TV"), 1.5, &settings);
    assert_eq!(scale.percent(), 100);
}

fn frame(
    ctx: &egui::Context,
    scale: &mut Scale,
    settings: &Settings,
    native: f32,
) -> egui::FullOutput {
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(native);
    let mut output = ctx.run_ui(input, |ui| scale.apply(ui.ctx(), settings, None));
    output.textures_delta.clear();
    output
}

fn resizes(output: &egui::FullOutput) -> Vec<Vec2> {
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .filter_map(|command| match command {
            ViewportCommand::InnerSize(size) => Some(*size),
            _ => None,
        })
        .collect()
}

#[test]
fn manual_zoom_changes_pixels_per_point_without_resizing_the_window() {
    let (_dir, mut settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(false);
    assert_eq!(resizes(&frame(&ctx, &mut scale, &settings, 1.0)), [LAYOUT]);
    scale.change(ZoomAction::In, &mut settings).unwrap();
    assert_eq!(
        resizes(&frame(&ctx, &mut scale, &settings, 1.0)),
        [] as [Vec2; 0]
    );
    assert_eq!(
        resizes(&frame(&ctx, &mut scale, &settings, 1.0)),
        [] as [Vec2; 0]
    );
    assert!((ctx.pixels_per_point() - 1.1).abs() < 0.001);
}

#[test]
fn fitted_window_compensates_for_winit_guess_and_corrects_its_startup_size_once() {
    let (_dir, settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(true);
    assert_eq!(
        resizes(&frame(&ctx, &mut scale, &settings, 2.25)),
        [] as [Vec2; 0]
    );
    let output = frame(&ctx, &mut scale, &settings, 2.25);
    assert_eq!(resizes(&output), [LAYOUT]);
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::MinInnerSize(MIN_WINDOW))
    );
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Maximized(true))
    );
    let next = frame(&ctx, &mut scale, &settings, 2.25);
    assert_eq!(resizes(&next), [] as [Vec2; 0]);
    assert!(
        !next.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Maximized(true))
    );
    assert!((ctx.pixels_per_point() - 1.0).abs() < 0.001);
}

#[test]
fn startup_with_saved_zoom_requests_native_pixels_and_maximizes_after_scale_settles() {
    let (_dir, mut settings) = settings();
    settings
        .set_zoom("Unknown display-1280x800", Zoom::from_percent(150).unwrap())
        .unwrap();
    let ctx = egui::Context::default();
    let mut scale = unscanned(false);
    assert_eq!(
        resizes(&frame(&ctx, &mut scale, &settings, 2.0)),
        [] as [Vec2; 0]
    );
    let output = frame(&ctx, &mut scale, &settings, 2.0);
    let sizes = resizes(&output);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0] * ctx.pixels_per_point() - LAYOUT).length() < 0.01);
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Maximized(true))
    );
    assert_eq!(
        resizes(&frame(&ctx, &mut scale, &settings, 2.0)),
        [] as [Vec2; 0]
    );
    let sizes = resizes(&frame(&ctx, &mut scale, &settings, 1.0));
    assert_eq!(sizes, [] as [Vec2; 0]);
    assert_eq!(ctx.pixels_per_point(), 1.5);
}

#[test]
fn dpi_changes_preserve_a_user_sized_window_after_startup() {
    let (_dir, settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(false);
    frame(&ctx, &mut scale, &settings, 1.0);
    for native in [2.0, 1.0] {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(900.0, 600.0),
            )),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(native);
        let mut output = ctx.run_ui(input, |ui| scale.apply(ui.ctx(), &settings, None));
        output.textures_delta.clear();
        let geometry_commands: Vec<_> = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .filter(|command| {
                matches!(
                    command,
                    ViewportCommand::InnerSize(_)
                        | ViewportCommand::MinInnerSize(_)
                        | ViewportCommand::Maximized(_)
                )
            })
            .collect();
        assert_eq!(geometry_commands, [] as [&ViewportCommand; 0]);
        assert_eq!(ctx.pixels_per_point(), native);
    }
}

#[test]
fn a_settled_display_asks_for_no_more_frames() {
    let (_dir, settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(true);
    let delay =
        |output: &egui::FullOutput| output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    frame(&ctx, &mut scale, &settings, 2.25);
    assert_eq!(resizes(&frame(&ctx, &mut scale, &settings, 2.25)), [LAYOUT]);
    frame(&ctx, &mut scale, &settings, 2.25);
    for _ in 0..3 {
        assert_eq!(
            delay(&frame(&ctx, &mut scale, &settings, 2.25)),
            Duration::MAX
        );
    }
}

fn sighted(
    ctx: &egui::Context,
    scale: &mut Scale,
    settings: &Settings,
    sighting: &Sighting,
    time: f64,
) -> egui::FullOutput {
    let mut input = egui::RawInput {
        time: Some(time),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(1.0);
    let mut output = ctx.run_ui(input, |ui| {
        scale.settle(ui.ctx(), settings, sighting.clone());
    });
    output.textures_delta.clear();
    output
}

fn window(monitor: Option<(&str, Vec2)>) -> Sighting {
    Sighting::Window {
        monitor: monitor.map(|(name, pixels)| Monitor {
            name: Some(name.to_owned()),
            pixels,
        }),
        pixels: vec2(1600.0, 900.0),
    }
}

#[test]
fn a_window_that_never_learns_its_monitor_starts_after_a_second_with_its_own_size() {
    let (_dir, settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(false);
    let delay =
        |output: &egui::FullOutput| output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    for time in [0.0, 0.5, 0.95] {
        let output = sighted(&ctx, &mut scale, &settings, &window(None), time);
        assert!(!scale.ready());
        assert!(delay(&output) <= Duration::from_millis(50));
    }
    sighted(&ctx, &mut scale, &settings, &window(None), 1.0);
    assert!(scale.ready());
    assert_eq!(scale.display_name(), "Unknown display");
}

#[test]
fn a_real_monitor_sizes_the_window_to_its_pixels_and_losing_it_later_changes_nothing() {
    let (_dir, settings) = settings();
    let ctx = egui::Context::default();
    let mut scale = unscanned(false);
    let tv = Some(("HDMI-A-1", vec2(3840.0, 2160.0)));
    let delay =
        |output: &egui::FullOutput| output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    let output = sighted(&ctx, &mut scale, &settings, &window(tv), 0.0);
    assert_eq!(resizes(&output), [vec2(3840.0, 2160.0)]);
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::Maximized(true))
    );
    sighted(&ctx, &mut scale, &settings, &window(tv), 0.1);
    for time in [0.3, 0.4, 5.0] {
        let output = sighted(&ctx, &mut scale, &settings, &window(None), time);
        assert_eq!(delay(&output), Duration::MAX);
        assert!(scale.ready());
        assert_eq!(resizes(&output), [] as [Vec2; 0]);
    }
}
