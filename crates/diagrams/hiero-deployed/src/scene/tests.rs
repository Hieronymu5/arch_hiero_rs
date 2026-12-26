use super::*;
use crate::model::DeployedKind;
use hiero_core::count::InstanceCount;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::model::NoColors;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

#[test]
fn the_legend_names_the_colours_and_each_logo_shown_once() {
    let mut e = Engine::<DeployedComponent>::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE);
    let tech = |e: &mut Engine<DeployedComponent>, ids: &[&str]| {
        e.add_at_free_position(DeployedKind::Component);
        let id = e.selected_id().unwrap().clone();
        let ids: Vec<String> = ids.iter().map(|&i| i.into()).collect();
        e.replace(&id, |mut c| {
            c.props.tech_stack = Some(ids);
            c
        });
    };
    tech(&mut e, &["postgresql", "aws"]);
    tech(&mut e, &["aws", "linux"]);
    // Each once, in the order the catalogue offers them.
    let labels: Vec<&str> = logos_shown(e.layout()).iter().map(|i| i.label).collect();
    assert_eq!(labels.len(), 3);
    assert_eq!(labels[0], "AWS");
    let stamp = Stamp {
        generated: "4 Nov 2026".into(),
        version: "Version 3".into(),
    };
    let placed = legend_beside(&e, stamp);
    assert_eq!(placed.gap, LAYER_GAP);
    assert_eq!(placed.border_width, e.line_weight().width());
    let legend = &placed.legend;
    assert_eq!(
        legend
            .swatches
            .iter()
            .map(|s| (s.label.as_str(), s.border()))
            .collect::<Vec<_>>(),
        [
            ("Core Component", "#82b366".to_owned()),
            ("Internal Dependency", "#d6b656".to_owned()),
            ("External Dependency", "#b85450".to_owned()),
        ]
    );
    assert_eq!(legend.icons.len(), 3);
    // Only the logos that fit are named: a component shows as many as its bottom bar holds.
    let mut crowded = Engine::<DeployedComponent>::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE);
    let all: Vec<&str> = tech_stack::TECH_STACK.iter().map(|t| t.id).collect();
    tech(&mut crowded, &all);
    let fits = logos_shown(crowded.layout()).len();
    assert!(fits > 0 && fits < all.len());
    // The SVG draws it beside the layers, with its heading and each logo.
    let mut scene = scene(&e);
    let right = scene.bounds.right();
    placed.add_to(&mut scene);
    let svg = scene_to_svg("Deploy", &scene);
    assert!(svg.contains(">Technology Stack</text>"));
    assert!(svg.contains(">Core Component</text>"));
    assert!(svg.contains(">AWS</text>"));
    assert!(scene.bounds.right() > right + LAYER_GAP + 300.0);
}

#[test]
fn draws_layers_components_bars_and_logos() {
    let mut e = Engine::<DeployedComponent>::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE);
    e.add_at_free_position(DeployedKind::Component);
    let id = e.selected_id().unwrap().clone();
    e.replace(&id, |mut c| {
        c.props.protocols = Some(vec!["HTTPS".into(), "JWT".into()]);
        c.props.tech_stack = Some(vec!["aws".into()]);
        c.props.instance_count = Some(InstanceCount::AtLeast(50));
        c.description = Some("Serves pages".into());
        c
    });
    let svg = scene_to_svg("Deploy", &scene(&e));
    assert!(svg.contains(r##"fill="#e6e6e6" stroke="#b3b3b3" stroke-width="1""##));
    assert!(svg.contains(r##"fill="#d5e8d4" stroke="#82b366" stroke-width="1""##));
    assert!(svg.contains(">HTTPS</text>"));
    assert!(svg.contains(r#"href="data:image/png;base64,"#));
    assert!(svg.contains(">Serves pages</text>"));
    assert!(svg.contains(">50+</text>"));
    // The layer, 10 taller for the row moved down under the protocol bar.
    assert!(svg.contains(r#"viewBox="0 0 900 300""#));
    e.set_line_weight(LineWeight::Thick);
    let svg = scene_to_svg("Deploy", &scene(&e));
    assert!(svg.contains(r##"fill="#d5e8d4" stroke="#82b366" stroke-width="2""##));
    // The protocol bar has the component's border, as thick, and so does its separator.
    assert!(svg.contains(r##"fill="#f5f5f5" stroke="#82b366" stroke-width="2""##));
    // The component, its two dividers, the bar and its separator, the logo box, and the
    // instance oval.
    assert_eq!(
        svg.matches(r##"stroke="#82b366" stroke-width="2""##)
            .count(),
        7,
        "{svg}"
    );
}

#[test]
fn characteristics_bars_look_like_their_layer() {
    let mut e = Engine::<DeployedComponent>::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE);
    e.add_at_free_position(DeployedKind::Layer);
    let id = e.selected_id().unwrap().clone();
    e.replace(&id, |mut l| {
        l.props.characteristics = Some(vec!["DNS".into(), "VPN".into()]);
        l
    });
    // The layer's border, the bar's, and the separator between its two labels: all in the
    // layer's border colour and width.
    let border = |width: &str| format!(r##"stroke="#b3b3b3" stroke-width="{width}""##);
    let svg = scene_to_svg("Deploy", &scene(&e));
    assert_eq!(svg.matches(&border("1")).count(), 3, "{svg}");
    e.set_line_weight(LineWeight::Thick);
    let svg = scene_to_svg("Deploy", &scene(&e));
    assert_eq!(svg.matches(&border("2")).count(), 3, "{svg}");
}
