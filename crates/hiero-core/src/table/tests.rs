use super::*;
use crate::look::{Look, LookElement, Shape};
use crate::scene::placed_texts;

fn attribute(name: &str, data_type: &str, keys: &str) -> EntityAttribute {
    EntityAttribute {
        data_type: Some(data_type.to_owned()).filter(|t| !t.is_empty()),
        required: keys.contains('R'),
        primary_key: keys.contains('P'),
        foreign_key: keys.contains('F'),
        ..EntityAttribute::named(name)
    }
}

fn customer(width: f64) -> LookElement {
    let attributes = vec![
        attribute("id", "int", "P"),
        attribute("email", "varchar(255)", "R"),
        attribute("referred_by", "int", "F"),
    ];
    let size = size("customer", &attributes, &EstimateText);
    LookElement {
        id: "c<1".into(),
        parent_id: None,
        label: "customer".into(),
        description: None,
        look: Look {
            attributes,
            fill: Some("#dae8fc".into()),
            border_color: Some("#6c8ebf".into()),
            ..Look::new(Shape::Table)
        },
        rect: Rect::new(100.0, 200.0, width.max(size.width), size.height),
    }
}

#[test]
fn a_table_is_as_tall_as_its_rows_and_never_without_one() {
    let rows = |n: usize| vec![attribute("a", "", ""); n];
    let height = |n| size("t", &rows(n), &EstimateText).height;
    assert_eq!([height(0), height(1), height(3)], [60.0, 60.0, 100.0]);
    assert_eq!(size("t", &[], &EstimateText).width, 120.0);
    assert_eq!(customer(0.0).rect.width % 20.0, 0.0);
}

#[test]
fn types_line_up_halfway_or_after_a_long_name() {
    let table = customer(400.0);
    let x = |width| type_column_x(&table.look.attributes, width, &EstimateText);
    assert_eq!(x(400.0), 200.0);
    // As narrow as it goes, the names push them right of the middle.
    let least = size("customer", &table.look.attributes, &EstimateText).width;
    assert!(x(least) > least / 2.0);
}

#[test]
fn it_draws_each_rows_keys_name_and_type_dimming_optional_ones() {
    let table = customer(0.0);
    let nodes = draw(
        &table.view(),
        &table.look.attributes,
        &EstimateText,
        "#000",
        LineWeight::Medium,
    );
    let texts: Vec<String> = placed_texts(&nodes).into_iter().map(|t| t.text).collect();
    assert_eq!(
        texts,
        [
            "customer",
            "PK",
            "id",
            "int",
            "email",
            "varchar(255)",
            "FK",
            "referred_by?",
            "int"
        ]
    );
    let Node::Group { children, .. } = &nodes[0] else {
        panic!("a group");
    };
    let faint: Vec<String> = children
        .iter()
        .filter_map(|n| match n {
            Node::Group {
                paint, children, ..
            } if paint.opacity == Some(0.7) => Some(placed_texts(children)),
            _ => None,
        })
        .flatten()
        .map(|t| t.text)
        .collect();
    assert_eq!(faint, ["FK", "referred_by?", "int"]);
}

#[test]
fn it_exports_as_draw_ios_own_table() {
    let table = customer(0.0);
    let cells = drawio_cells(
        &table.view(),
        &table.look.attributes,
        (10.0, 20.0),
        "1",
        Style::new(),
    );
    // The table, and three rows of a row and its three cells.
    assert_eq!(cells.len(), 1 + 3 * 4);
    assert!(cells[0].contains("shape=table;startSize=34;"));
    assert!(cells[1].contains(r#"id="c&lt;1-row-0""#) && cells[1].contains(r#"parent="c&lt;1""#));
    assert!(cells[2].contains(r#"value="PK""#) && cells[2].contains("strokeColor=#6c8ebf"));
    // A primary key's name is bold and underlined, an optional one's plain and dimmed.
    assert!(cells[3].contains("fontStyle=5"));
    assert!(cells[11].contains(r#"value="referred_by?""#));
    assert!(cells[11].contains("textOpacity=70") && cells[11].contains("fontStyle=0"));
}
