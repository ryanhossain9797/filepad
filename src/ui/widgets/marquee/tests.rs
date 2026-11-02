use super::*;

#[test]
fn text_that_fits_never_moves() {
    assert_eq!(offset(0.0, 0.0), 0.0);
    assert_eq!(offset(30.0, 0.0), 0.0);
    assert_eq!(wake(3.0, 0.0), Duration::ZERO);
}

#[test]
fn holds_then_scrolls_then_holds_at_the_end() {
    let span = 200.0;
    let scroll = span / SPEED;
    assert_eq!(offset(0.0, span), 0.0);
    assert_eq!(offset(PAUSE * 0.5, span), 0.0);
    assert_eq!(offset(PAUSE + 1.0, span), SPEED);
    assert_eq!(offset(PAUSE + scroll, span), span);
    assert_eq!(offset(PAUSE + scroll + PAUSE * 0.5, span), span);
}

#[test]
fn loops_back_round_to_the_start() {
    let span = 200.0;
    assert_eq!(offset(cycle(span) + 0.5, span), 0.0);
    assert_eq!(offset(2.0 * cycle(span) + PAUSE + 2.0, span), 2.0 * SPEED);
}

#[test]
fn wakes_at_the_end_of_a_hold_and_every_frame_while_scrolling() {
    let span = 200.0;
    assert_eq!(wake(0.0, span), Duration::from_secs_f32(PAUSE));
    assert_eq!(wake(PAUSE + 0.5, span), Duration::from_secs_f32(FRAME));
    assert!(wake(PAUSE + 0.5, span) < Duration::from_secs_f32(PAUSE));
}

#[test]
fn distance_is_only_what_does_not_fit() {
    assert_eq!(distance(100.0, 200.0), 0.0);
    assert_eq!(distance(250.0, 200.0), 50.0);
}

fn heights(text: &str) -> (f32, f32) {
    let ctx = egui::Context::default();
    let mut marquee = 0.0;
    let mut label = 0.0;
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(400.0, 200.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            marquee = ui
                .add(Marquee::new(
                    text,
                    FontId::proportional(22.0),
                    Color32::WHITE,
                    Color32::BLACK,
                ))
                .rect
                .height();
            label = ui.label(egui::RichText::new(text).size(22.0)).rect.height();
        });
    });
    output.textures_delta.clear();
    (marquee, label)
}

#[test]
fn one_line_whatever_the_text() {
    let long = "a-folder-name-long-enough-that-it-would-wrap-onto-several-lines. ".repeat(4);
    let (short, _) = heights("short");
    let (wide, _) = heights(&long);
    assert_eq!(short, wide);
    assert!(short > 0.0);
}

#[test]
fn allocates_what_a_label_of_the_same_font_does() {
    let (marquee, label) = heights("short");
    assert_eq!(marquee, label);
}

#[test]
fn one_slot_keeps_one_start_time_and_restarts_when_its_text_changes() {
    let ctx = egui::Context::default();
    let long = "a name long enough to scroll well past the width of this narrow marquee";
    let frame = |text: &str, time: f64| {
        let raw = egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(120.0, 40.0),
            )),
            ..Default::default()
        };
        let mut id = egui::Id::NULL;
        let mut output = ctx.run_ui(raw, |ui| {
            id = ui
                .add(
                    Marquee::new(
                        text,
                        FontId::proportional(14.0),
                        Color32::WHITE,
                        Color32::BLACK,
                    )
                    .salt("t"),
                )
                .id;
        });
        output.textures_delta.clear();
        ctx.data(|d| d.get_temp::<(u64, f32)>(id.with(("marquee", Some("t")))))
            .map(|(_, started)| started)
    };
    assert_eq!(frame(long, 1.0), Some(1.0));
    assert_eq!(frame(long, 5.0), Some(1.0));
    assert_eq!(frame(&format!("{long} 2"), 6.0), Some(6.0));
    assert_eq!(frame(long, 7.0), Some(7.0));
}
