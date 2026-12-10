use super::{Layout, columns};

#[test]
fn actions_and_contents_never_share_a_row() {
    for cols in 1..=12 {
        for actions in [0, 1, 4, 5] {
            for contents in [0, 1, 2, 20] {
                let layout = Layout::new(cols, actions, actions + contents);
                let mut all = Vec::new();
                for row in 0..layout.rows() {
                    let items = layout.items(row);
                    assert!(items.len() <= cols);
                    assert!(
                        !items.clone().any(|i| i < actions) || !items.clone().any(|i| i >= actions)
                    );
                    for index in items.clone() {
                        assert_eq!(layout.row(index), row);
                        assert_eq!(layout.column(index), index - items.start);
                    }
                    all.extend(items);
                }
                assert_eq!(all, (0..actions + contents).collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn vertical_navigation_crosses_sections_and_clamps_short_rows() {
    let layout = Layout::new(7, 5, 15);
    assert_eq!(layout.vertical(0, true), 5);
    assert_eq!(layout.vertical(5, false), 0);
    assert_eq!(layout.vertical(11, false), 4);
    assert_eq!(layout.vertical(11, true), 14);
    assert_eq!(layout.vertical(0, false), 0);
    assert_eq!(layout.vertical(14, true), 14);
    let narrow = Layout::new(3, 5, 9);
    assert_eq!(narrow.vertical(2, true), 4);
    assert_eq!(narrow.vertical(4, true), 6);
    assert_eq!(narrow.vertical(5, false), 3);
}

#[test]
fn tiles_stretch_to_fill_the_row_exactly() {
    for width in [300.0, 640.0, 996.0, 1234.5, 1636.0] {
        let (cols, tile) = columns(width, 128.0, 12.0);
        assert!(tile >= 128.0, "{width}");
        assert!(tile < 128.0 + 140.0 / cols as f32 + 0.01, "{width}");
        let used = tile * cols as f32 + 12.0 * (cols - 1) as f32;
        assert!((used - width).abs() < 0.01, "{width}: {used}");
    }
}

#[test]
fn a_space_narrower_than_one_tile_still_shows_one() {
    assert_eq!(columns(90.0, 128.0, 12.0), (1, 128.0));
}
