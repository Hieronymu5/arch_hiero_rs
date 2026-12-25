use super::*;

#[test]
fn a_fade_leaves_out_what_is_drawn_over_it_in_cells_that_dont_overlap() {
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
        egui::Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    };
    let outer = r(0.0, 0.0, 100.0, 60.0);
    assert_eq!(uncovered(outer, &[]), vec![outer]);
    // Two components side by side in an application, and one reaching out of it.
    let holes = [
        r(10.0, 20.0, 40.0, 50.0),
        r(60.0, 20.0, 90.0, 50.0),
        r(80.0, -10.0, 120.0, 5.0),
    ];
    let cells = uncovered(outer, &holes);
    let area: f32 = cells.iter().map(egui::Rect::area).sum();
    let covered = 2.0 * 30.0 * 30.0 + 20.0 * 5.0;
    assert!((area - (outer.area() - covered)).abs() < 0.01, "{area}");
    for (i, a) in cells.iter().enumerate() {
        assert!(holes.iter().all(|h| !h.intersects(a.shrink(0.01))));
        for b in &cells[i + 1..] {
            assert!(!a.shrink(0.01).intersects(*b), "{a:?} {b:?}");
        }
    }
}

#[test]
fn the_grid_cycles_through_dots_lines_and_none_reading_a_hidden_grid_as_none() {
    let ctx = egui::Context::default();
    assert_eq!(grid_mode(&ctx), GridMode::Dots);
    // A grid hidden before it had modes.
    ctx.data_mut(|d| d.insert_persisted(grid_shown_id(), false));
    assert_eq!(grid_mode(&ctx), GridMode::None);
    set_grid_mode(&ctx, GridMode::None.next());
    assert_eq!(grid_mode(&ctx), GridMode::Dots);
    set_grid_mode(&ctx, GridMode::Dots.next());
    assert_eq!(grid_mode(&ctx), GridMode::Lines);
    assert_eq!(GridMode::Lines.next(), GridMode::None);
}

#[test]
fn the_panels_dock_and_lock_and_are_kept() {
    let ctx = egui::Context::default();
    assert_eq!(panels(&ctx), Panels::default());
    assert_eq!(panels(&ctx).label(), "Tabbed (auto-switch)");
    let locked = Panels {
        docked: false,
        locked: true,
    };
    set_panels(&ctx, locked);
    assert_eq!(panels(&ctx), locked);
    assert_eq!(locked.label(), "Tabbed (locked)");
    let docked = Panels {
        docked: true,
        ..locked
    };
    set_panels(&ctx, docked);
    assert_eq!(panels(&ctx), docked);
    assert_eq!(docked.label(), "Docked right");
}

#[test]
fn the_three_layouts_once_kept_become_docked_or_locked() {
    for (key, expected) in [
        (
            "docked",
            Panels {
                docked: true,
                locked: false,
            },
        ),
        (
            "tabbed-manual",
            Panels {
                docked: false,
                locked: true,
            },
        ),
        ("tabbed-auto", Panels::default()),
    ] {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_persisted(legacy_panel_mode_id(), key.to_owned()));
        assert_eq!(panels(&ctx), expected, "{key}");
    }
}

#[test]
fn the_wheel_scrolls_sideways_with_shift() {
    let viewport = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
    let options = egui::InputOptions::default();
    let scroll = |unit, shift| wheel_scroll(unit, Vec2::new(0.0, -2.0), shift, &options, viewport);
    assert_eq!(
        scroll(egui::MouseWheelUnit::Point, false),
        Vec2::new(0.0, -2.0)
    );
    assert_eq!(
        scroll(egui::MouseWheelUnit::Point, true),
        Vec2::new(-2.0, 0.0)
    );
    assert_eq!(
        scroll(egui::MouseWheelUnit::Line, false),
        Vec2::new(0.0, -2.0 * options.line_scroll_speed)
    );
}

#[test]
fn zoom_keys_step_by_ten_percent() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(near(zoom_by_keys(0.5, 1), 0.6));
    assert!(near(zoom_by_keys(0.5, -1), 0.4));
    assert!(near(zoom_by_keys(0.35, 1), 0.4));
    assert!(near(zoom_by_keys(0.35, -1), 0.3));
    assert!(near(zoom_by_keys(1.0, 1), 1.1));
    assert!(near(zoom_by_keys(2.0, 1), ZOOM_MAX));
    assert!(near(zoom_by_keys(0.1, -1), ZOOM_MIN));
}
