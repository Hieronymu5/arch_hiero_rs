use super::*;
use crate::drawio::to_drawio;
use hiero_core::crows_foot::Cardinality;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::model::NoColors;
use hiero_core::text::EstimateText;
use serde_json::{Value, json};

static ESTIMATE: EstimateText = EstimateText;

fn engine(connections: Value) -> Engine<Erd> {
    Engine::<Erd>::new(
        serde_json::from_value(json!([
            { "id": "address", "kind": "table", "label": "address", "x": 80, "y": 400,
              "attributes": [{ "name": "id", "type": "int", "primaryKey": true },
                             { "name": "city", "type": "varchar(80)" }] },
            { "id": "order", "kind": "table", "label": "order", "x": 480, "y": 120, "width": 260 },
            { "id": "sold", "kind": "view", "label": "best_sellers", "x": 900, "y": 120 },
        ]))
        .unwrap(),
        serde_json::from_value(connections).unwrap(),
        NoColors {},
    )
    .with_measure(&ESTIMATE)
}

fn drawn(e: &Engine<Erd>, id: &str) -> DrawnArrow {
    drawn_arrows(e, e.layout())
        .into_iter()
        .find(|a| a.id.as_str() == id)
        .unwrap()
}

#[test]
fn relationships_between_the_same_tables_keep_off_each_other() {
    let e = engine(json!([
        { "id": "billed", "sourceId": "address", "targetId": "order", "routing": "elbow" },
        { "id": "shipped", "sourceId": "address", "targetId": "order", "routing": "elbow" },
        // The other way round, it still takes its turn.
        { "id": "last", "sourceId": "order", "targetId": "address", "routing": "elbow" },
    ]));
    let mut bends: Vec<(f64, f64)> = ["billed", "shipped", "last"]
        .iter()
        .map(|id| {
            let line = drawn(&e, id).bend.geometry;
            assert!(line.vertices.is_empty(), "its bend isn't one to drag");
            // The level piece between two upright ones, or the upright one between two level.
            let (a, b) = (line.elbow_bends[0], line.elbow_bends[1]);
            if (a.x - b.x).abs() < 0.5 {
                (a.x, 0.0)
            } else {
                (a.y, 1.0)
            }
        })
        .collect();
    assert!(bends.iter().all(|b| b.1 == bends[0].1));
    bends.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        (bends[1].0 - bends[0].0 - BEND_GAP).abs() < 0.1,
        "{bends:?}"
    );
    assert!(
        (bends[2].0 - bends[1].0 - BEND_GAP).abs() < 0.1,
        "{bends:?}"
    );
}

#[test]
fn a_table_relates_to_itself_in_a_loop_round_a_corner() {
    let own = |id: &str| json!({ "id": id, "sourceId": "order", "targetId": "order" });
    let e = engine(json!([own("a"), own("b"), own("c"), own("d"), own("e")]));
    let table = e.laid(&"order".into()).unwrap().rect;
    let first = drawn(&e, "a").bend.geometry;
    assert_eq!(first.from, Point::new(table.right() - 30.0, table.y));
    assert_eq!(first.to, Point::new(table.right(), table.y + 14.0));
    assert!(first.path.contains(&format!("{}", table.right() + 30.0)));
    assert_eq!(first.routing, Routing::Elbow);
    // The fifth is round the first's corner again, further out.
    assert_eq!(
        drawn(&e, "e").bend.geometry.bounds.right(),
        table.right() + 44.0
    );
    assert_eq!(drawn(&e, "c").bend.geometry.to.x, table.x);
}

#[test]
fn every_cardinality_is_exported() {
    let connections: Vec<Value> = Cardinality::ALL
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({ "id": format!("c{i}"), "sourceId": "address", "targetId": "order",
                    "targetCardinality": c })
        })
        .collect();
    let e = engine(Value::Array(connections));
    let drawio = to_drawio(&e, "Shop", None);
    for cardinality in Cardinality::ALL {
        let end = format!("endArrow={};endFill=0;", cardinality.drawio());
        assert!(drawio.contains(&end), "{end}");
    }
    assert!(drawio.contains("endSize=8"));
    assert!(drawio.contains("startArrow=ERmandOne;startFill=0;startSize=8"));
    assert!(drawio.contains("shape=table;"));
    let svg = scene_to_svg("Shop", &scene(&e));
    assert!(!svg.contains("marker-end"), "{svg}");
    // A view's border is dashed, and an optional attribute has a question mark.
    assert!(svg.contains(r##"stroke="#82b366""##) && svg.contains("stroke-dasharray=\"6 4\""));
    assert!(svg.contains(">city?</text>"));
}

#[test]
fn a_curved_loop_keeps_its_corner_in_draw_io() {
    let e = engine(json!([
        { "id": "a", "sourceId": "order", "targetId": "order", "routing": "curved" }
    ]));
    // 30 px out from the table's top right corner, before draw.io's own offset.
    let table = e.laid(&"order".into()).unwrap().rect;
    let (a, corner) = drawn_with_corners(&e, e.layout()).remove(0);
    assert_eq!(
        corner,
        Some(Point::new(table.right() + 30.0, table.y - 30.0))
    );
    assert!(a.bend.geometry.vertices.is_empty());
    assert!(to_drawio(&e, "Shop", None).contains("<Array as=\"points\">"));
}
