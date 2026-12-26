use super::*;

fn stamp() -> Stamp {
    Stamp {
        generated: "4 Nov 2026".into(),
        version: "Version 3".into(),
    }
}

fn plain(swatches: usize) -> Legend {
    Legend {
        lines: Vec::new(),
        swatches: (0..swatches)
            .map(|i| Swatch::new(format!("S{i}"), "#dae8fc"))
            .collect(),
        swatch_columns: 2,
        icons: Vec::new(),
        icons_title: None,
        width: LEGEND_WIDTH,
        stamp: stamp(),
    }
}

#[test]
fn it_goes_beside_the_drawing_lined_up_with_its_bottom() {
    let legend = plain(2);
    let h = legend.height();
    let drawing = Rect::new(20.0, 40.0, 500.0, 400.0);
    assert_eq!(legend.beside(drawing, 40.0), Point::new(560.0, 440.0 - h));
    // Taller than the drawing, it starts level with the drawing's top.
    let short = Rect::new(20.0, 40.0, 500.0, 20.0);
    assert_eq!(legend.beside(short, 20.0), Point::new(540.0, 40.0));
}

#[test]
fn icons_go_under_their_heading_after_the_swatches_one_to_a_row() {
    let mut legend = plain(3);
    legend.swatch_columns = 1;
    legend.width = 320.0;
    let without = legend.height();
    legend.icons = vec![
        LegendIcon {
            label: "Rust".into(),
            png: &[],
        };
        3
    ];
    legend.icons_title = Some("Technology Stack".into());
    // Two rows of icons and the heading.
    assert_eq!(
        legend.height(),
        without + 2.0 * LEGEND_ROW + SECTION_GAP + SECTION_TITLE
    );
    let layout = legend.layout(Point::new(0.0, 0.0));
    // One swatch to a row, and two icons, in columns half the extra width wider.
    assert_eq!(layout.swatches[1].x, layout.swatches[0].x);
    assert_eq!(layout.column, LEGEND_COLUMN + 30.0);
    assert_eq!(layout.icons[1].x - layout.icons[0].x, LEGEND_COLUMN + 30.0);
    assert!(layout.icons_title.unwrap().y > layout.swatches[2].y);
    assert_eq!(
        legend.description(),
        "Legend: S0, S1, S2. Technology Stack: Rust, Rust, Rust. Generated 4 Nov 2026, Version 3."
    );
}

#[test]
fn its_border_is_as_wide_as_the_lines_and_the_scene_holds_it() {
    let placed = LegendBeside {
        legend: plain(2),
        gap: 40.0,
        line_color: "#000000".into(),
        border_width: 3.0,
    };
    let mut scene = Scene {
        nodes: Vec::new(),
        bounds: Rect::new(0.0, 0.0, 400.0, 300.0),
        text_color: TEXT.into(),
        marker_color: TEXT.into(),
        background: BACKGROUND.into(),
    };
    placed.add_to(&mut scene);
    let border = scene.nodes.iter().find_map(|n| match n {
        Node::Rect { paint, .. } if paint.stroke.as_deref() == Some(LEGEND_BORDER) => {
            paint.stroke_width
        }
        _ => None,
    });
    assert_eq!(border, Some(3.0));
    assert_eq!(scene.bounds.right(), 400.0 + 40.0 + LEGEND_WIDTH + 1.5);
    assert_eq!(scene.bounds.bottom(), 301.5);
}

#[test]
fn on_the_canvas_each_icon_sits_on_a_white_chip_that_stays_white() {
    let mut legend = plain(2);
    legend.icons = vec![LegendIcon {
        label: "Java".into(),
        png: &[],
    }];
    let beside = LegendBeside {
        legend,
        gap: 20.0,
        line_color: "#000000".into(),
        border_width: 1.0,
    };
    let empty = || Scene {
        nodes: Vec::new(),
        bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
        text_color: "#000000".into(),
        marker_color: "#000000".into(),
        background: "#ffffff".into(),
    };
    let (mut export, mut canvas) = (empty(), empty());
    beside.add_to(&mut export);
    beside.add_to_canvas(&mut canvas);
    // The export has no chip; the canvas has one just under the icon.
    assert_eq!(canvas.nodes.len(), export.nodes.len() + 1);
    let at = canvas
        .nodes
        .iter()
        .position(|n| matches!(n, Node::Image { .. }))
        .unwrap();
    let Node::Rect { paint, .. } = &canvas.nodes[at - 1] else {
        panic!("no chip under the icon");
    };
    assert_eq!(paint.tone, Some(Tone::Light));
    assert_eq!(
        crate::dark::map([255, 255, 255], Tone::Light),
        [255, 255, 255]
    );
}
