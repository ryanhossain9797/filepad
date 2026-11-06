use super::*;

fn space(width: u32, height: u32) -> Space {
    Space::new(width, height, vec2(1000.0, 500.0), 1.0)
}

#[test]
fn fit_shows_the_whole_image_and_never_enlarges_a_small_one() {
    let viewport = Viewport::default();
    assert_eq!(viewport.fit_scale(&space(4000, 1000)), 0.25);
    assert_eq!(viewport.fit_scale(&space(1000, 2000)), 0.25);
    assert_eq!(viewport.fit_scale(&space(200, 100)), 1.0);
    let hidpi = Space::new(200, 100, vec2(1000.0, 500.0), 2.0);
    assert_eq!(viewport.fit_scale(&hidpi), 0.5);
}

#[test]
fn zoom_is_clamped_and_zooming_out_past_fit_returns_to_fit() {
    let space = space(4000, 2000);
    let mut viewport = Viewport::default();
    viewport.set_scale(100.0, &space);
    assert_eq!(viewport.scale(&space), MAX_ZOOM);
    viewport.zoom_by(0.0001, Vec2::ZERO, &space);
    assert!(!viewport.zoomed());
    assert_eq!(viewport.scale(&space), 0.25);
    viewport.zoom_by(ZOOM_STEP, Vec2::ZERO, &space);
    assert!(viewport.zoomed());
    assert_eq!(viewport.scale(&space), 0.25 * ZOOM_STEP);
}

#[test]
fn a_small_image_at_fit_cant_be_zoomed_below_its_own_size() {
    let space = space(200, 100);
    let mut viewport = Viewport::default();
    viewport.zoom_by(1.0 / ZOOM_STEP, Vec2::ZERO, &space);
    assert!(!viewport.zoomed());
    assert_eq!(viewport.scale(&space), 1.0);
}

#[test]
fn pan_stays_inside_the_content_and_does_nothing_at_fit() {
    let space = space(4000, 2000);
    let mut viewport = Viewport::default();
    viewport.pan_by(vec2(50.0, 50.0), &space);
    assert_eq!(viewport.pan(), Vec2::ZERO);
    viewport.actual_size(&space);
    viewport.pan_by(vec2(10_000.0, -10_000.0), &space);
    assert_eq!(viewport.pan(), vec2(1500.0, -750.0));
    let shown = viewport.rect(Rect::from_min_size(pos2(0.0, 0.0), space.view), &space);
    assert_eq!(shown.left(), 0.0);
    assert_eq!(shown.bottom(), 500.0);
}

#[test]
fn zooming_around_a_point_keeps_it_still() {
    let space = space(4000, 2000);
    let view = Rect::from_min_size(pos2(0.0, 0.0), space.view);
    let mut viewport = Viewport::default();
    viewport.actual_size(&space);
    let around = vec2(200.0, 100.0);
    let image_point =
        |v: &Viewport| (view.center() + around - v.rect(view, &space).min) / v.scale(&space);
    let before = image_point(&viewport);
    viewport.zoom_by(2.0, around, &space);
    let after = image_point(&viewport);
    assert!((before - after).length() < 0.01, "{before:?} {after:?}");
}

#[test]
fn rotation_swaps_the_sides_and_resets_to_fit() {
    let space = space(1000, 2000);
    let mut viewport = Viewport::default();
    viewport.actual_size(&space);
    viewport.rotate();
    assert!(!viewport.zoomed());
    assert_eq!(viewport.turns(), 1);
    assert_eq!(viewport.fit_scale(&space), 0.5);
    let view = Rect::from_min_size(pos2(0.0, 0.0), space.view);
    assert_eq!(viewport.rect(view, &space).size(), vec2(1000.0, 500.0));
    for _ in 0..3 {
        viewport.rotate();
    }
    assert_eq!(viewport.turns(), 0);
}

#[test]
fn a_larger_view_pulls_the_pan_back_inside_the_content() {
    let wide = space(4000, 2000);
    let mut viewport = Viewport::default();
    viewport.actual_size(&wide);
    viewport.pan_by(vec2(0.0, 10_000.0), &wide);
    assert_eq!(viewport.pan(), vec2(0.0, 750.0));
    let taller = Space::new(4000, 2000, vec2(1000.0, 1800.0), 1.0);
    viewport.fit_view(&taller);
    assert_eq!(viewport.pan(), vec2(0.0, 100.0));
}
