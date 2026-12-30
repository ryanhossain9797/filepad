use egui::{Context, RawInput};

fn visible_passes(ctx: &Context, discard: bool) -> Vec<(bool, bool)> {
    let mut seen = Vec::new();
    ctx.run_ui(RawInput::default(), |ui| {
        seen.push((super::take(ui.ctx()), super::take(ui.ctx())));
        if discard && seen.len() == 1 {
            ui.ctx().request_discard("test");
        }
    })
    .drop_without_applying_deltas();
    seen
}

fn logic_only(ctx: &Context) -> bool {
    let mut seen = None;
    let _ = ctx.run_logic(&RawInput::default(), |ctx| seen = Some(super::take(ctx)));
    seen.unwrap()
}

#[test]
fn every_visible_pass_and_only_those_carry_the_mark_once() {
    let ctx = Context::default();
    super::watch(&ctx);
    assert_eq!(visible_passes(&ctx, false), [(true, false)]);
    assert_eq!(visible_passes(&ctx, false), [(true, false)]);
    assert_eq!(visible_passes(&ctx, true), [(true, false), (true, false)]);
    assert!(!logic_only(&ctx));
    assert!(!logic_only(&ctx));
    assert_eq!(visible_passes(&ctx, false), [(true, false)]);
}
