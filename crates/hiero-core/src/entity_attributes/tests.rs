use super::*;
use crate::file_check::Fields;
use crate::text::EstimateText as FixedWidth;
use serde_json::json;

fn attribute(name: &str, data_type: Option<&str>, required: bool) -> EntityAttribute {
    EntityAttribute {
        name: name.into(),
        data_type: data_type.map(Into::into),
        required,
        ..EntityAttribute::default()
    }
}

fn check(element: &Value) -> Result<(), String> {
    check_attributes(&Fields::new("“Order”", element.as_object().unwrap()), false)
}

#[test]
fn only_a_tables_attributes_can_be_keys() {
    let element = json!({"attributes": [{"name": "id", "primaryKey": true, "foreignKey": true}]});
    let fields = Fields::new("“Order”", element.as_object().unwrap());
    assert_eq!(check_attributes(&fields, true), Ok(()));
    assert_eq!(
        check_attributes(&fields, false).unwrap_err(),
        "“Order” attribute 1: “foreignKey” isn’t a field an attribute has."
    );
    let off = json!({"attributes": [{"name": "id", "primaryKey": "yes"}]});
    assert_eq!(
        check_attributes(&Fields::new("“Order”", off.as_object().unwrap()), true).unwrap_err(),
        "“Order” attribute 1: “primaryKey” must be true."
    );
}

#[test]
fn a_primary_key_is_required_without_saying_so() {
    let key = EntityAttribute {
        required: true,
        primary_key: true,
        ..EntityAttribute::named("id")
    };
    let kept = tidy(vec![key]);
    assert!(kept[0].is_required() && !kept[0].required);
    assert_eq!(
        serde_json::to_value(&kept).unwrap(),
        json!([{"name": "id", "primaryKey": true}])
    );
    let nameless = EntityAttribute {
        foreign_key: true,
        ..EntityAttribute::default()
    };
    assert_eq!(
        problem(&[nameless]).as_deref(),
        Some("Enter a name for every attribute.")
    );
}

#[test]
fn an_optional_name_has_a_question_mark() {
    assert_eq!(attribute("id", Some("uuid"), true).shown_name(), "id");
    assert_eq!(attribute("tags", None, false).shown_name(), "tags?");
}

/// Each character 6 px wide, as in the prototype's test.
struct SixWide;

impl MeasureText for SixWide {
    fn width(&self, text: &str, _size: f64, _weight: Weight) -> f64 {
        text.chars().count() as f64 * 6.0
    }
}

#[test]
fn types_line_up_halfway_across_unless_text_needs_the_room() {
    let at = |rows: &[EntityAttribute], width| columns(rows, width, 12.0, PADDING_X, &SixWide);
    let short = [
        attribute("id", Some("uuid"), true),
        attribute("notes", Some("string"), false),
    ];
    assert_eq!(at(&short, 160.0).type_x, 80.0);
    // A long name pushes them right: 10 + 19 × 6 + 12. With room for the type too.
    let long_name = [attribute("customerReferenceId", Some("uuid"), true)];
    assert_eq!(at(&long_name, 180.0).type_x, 136.0);
    // A long type pulls them left: 140 - 10 - 12 × 6.
    let long_type = [attribute("id", Some("varchar(255)"), true)];
    assert_eq!(at(&long_type, 140.0).type_x, 58.0);
    // With no types, there's no gap to keep.
    let untyped = at(&[attribute("email", None, false)], 140.0);
    assert!(!untyped.has_types);
    assert_eq!(untyped.min_width, 6.0 * 6.0 + 20.0);
    // Too long for the box, both keep some room.
    let both = [attribute(&"n".repeat(70), Some(&"t".repeat(70)), true)];
    assert_eq!(at(&both, 400.0).type_x, 200.0);
}

#[test]
fn its_json_names_the_type_and_leaves_out_optional() {
    assert_eq!(
        serde_json::to_value(attribute("id", Some("uuid"), true)).unwrap(),
        json!({"name": "id", "type": "uuid", "required": true})
    );
    assert_eq!(
        serde_json::to_value(attribute("note", None, false)).unwrap(),
        json!({"name": "note"})
    );
}

#[test]
fn tidying_trims_and_drops_nameless_rows() {
    let kept = tidy(vec![
        attribute("  id ", Some(" uuid "), true),
        attribute("   ", Some("string"), false),
        attribute("note", Some("  "), false),
    ]);
    assert_eq!(
        kept,
        vec![
            attribute("id", Some("uuid"), true),
            attribute("note", None, false)
        ]
    );
}

#[test]
fn a_row_with_a_type_or_required_needs_a_name() {
    assert_eq!(
        problem(&[attribute(" ", Some("uuid"), false)]).as_deref(),
        Some("Enter a name for every attribute.")
    );
    assert_eq!(
        problem(&[attribute("", None, true)]).as_deref(),
        Some("Enter a name for every attribute.")
    );
    assert_eq!(problem(&[attribute("", None, false)]), None);
    assert_eq!(
        problem(&[attribute(&"n".repeat(81), None, false)]),
        Some(name_too_long())
    );
    assert_eq!(
        problem(&[attribute("id", Some(&"t".repeat(81)), false)]),
        Some(type_too_long())
    );
}

#[test]
fn a_file_checks_each_attribute_as_the_prototype_does() {
    assert_eq!(
        check(&json!({"attributes": [{"name": "id", "type": "uuid", "required": true}]})),
        Ok(())
    );
    assert_eq!(
        check(&json!({"attributes": []})).unwrap_err(),
        "“Order”: “attributes” must be left out when it’s empty or the default."
    );
    assert_eq!(
        check(&json!({"attributes": "id"})).unwrap_err(),
        "“Order”: “attributes” must be a list."
    );
    assert_eq!(
        check(&json!({"attributes": [{"name": " "}]})).unwrap_err(),
        "“Order” attribute 1: Enter the attribute’s name."
    );
    assert_eq!(
        check(&json!({"attributes": [{"name": "id", "required": false}]})).unwrap_err(),
        "“Order” attribute 1: “required” must be left out when it’s empty or the default."
    );
    assert_eq!(
        check(&json!({"attributes": [{"name": "id", "nullable": true}]})).unwrap_err(),
        "“Order” attribute 1: “nullable” isn’t a field an attribute has."
    );
}

#[test]
fn an_entity_grows_to_fit_its_rows_on_the_grid() {
    let rows = [
        attribute("id", Some("uuid"), true),
        attribute("customer", Some("Customer"), true),
        attribute("note", Some("string"), false),
    ];
    let text = EntityText {
        label: "Order",
        description: None,
        name_size: 16.0,
        description_size: 13.0,
        attributes: &rows,
    };
    let size = size_for(&text, Size::new(160.0, 80.0), None, &FixedWidth);
    // Rows of 12 on lines of 17: a 24px name, padding, and three rows.
    assert_eq!(font_size(16.0), 12.0);
    assert_eq!(row_height(12.0), 17.0);
    assert_eq!(size, Size::new(160.0, 120.0));
    assert_eq!(size.width % 20.0, 0.0);
}

#[test]
fn a_long_row_widens_it_only_so_far() {
    let rows = [attribute(&"x".repeat(70), Some(&"y".repeat(70)), true)];
    let text = EntityText {
        label: "Order",
        description: None,
        name_size: 16.0,
        description_size: 13.0,
        attributes: &rows,
    };
    assert_eq!(
        size_for(&text, Size::new(160.0, 80.0), None, &FixedWidth).width,
        MAX_AUTO_WIDTH
    );
}
