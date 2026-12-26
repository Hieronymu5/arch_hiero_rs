use serde::{Deserialize, Serialize};

use super::*;
use crate::geometry::Size;
use crate::model::{KindInfo, NoColors, NoProps};
use crate::text::EstimateText;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Group,
    Item,
}

struct Test;

static PALETTE: [KindInfo<Kind>; 2] = [
    KindInfo {
        can_contain: &[Kind::Item],
        size: Some(Size::new(400.0, 200.0)),
        ..KindInfo::new(Kind::Group, "Group")
    },
    KindInfo {
        connects_to: &[Kind::Item],
        layer: 1,
        ..KindInfo::new(Kind::Item, "Item")
    },
];

impl DiagramType for Test {
    const ID: DiagramTypeId = DiagramTypeId::Conceptual;
    type Kind = Kind;
    type Props = NoProps;
    type Arrow = NoProps;
    type Colors = NoColors;
    fn palette() -> &'static [KindInfo<Kind>] {
        &PALETTE
    }
}

static ESTIMATE: EstimateText = EstimateText;

fn engine() -> Engine<Test> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        })
}

fn id(s: &str) -> ElementId {
    ElementId::from(s)
}

/// A group at (40, 40) holding two items with an arrow between them: id1 is the group,
/// id2 and id3 the items, and id4 the arrow.
fn group_of_two() -> Engine<Test> {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    e.palette_drop(Kind::Item, Point::new(140.0, 120.0));
    e.palette_drop(Kind::Item, Point::new(340.0, 120.0));
    e.add_connection(&id("id2"), &id("id3"));
    e
}

fn rect(e: &Engine<Test>, s: &str) -> Rect {
    e.laid(&id(s)).expect("the element exists").rect
}

#[test]
fn copies_paste_beside_the_original_with_what_they_hold() {
    let mut e = group_of_two();
    e.select(&id("id1"));
    let clip = e.copy_selection().expect("something is selected");
    assert_eq!(e.announcement, "Group copied.");
    assert_eq!(clip.elements.len(), 3);
    assert_eq!(clip.connections.len(), 1);

    e.paste(&clip);
    // The copy is a grid step down and right, with its items inside and their arrow.
    assert_eq!(e.selection, vec![id("id5")]);
    let original = rect(&e, "id1");
    let copy = rect(&e, "id5");
    assert_eq!((copy.x, copy.y), (original.x + GRID, original.y + GRID));
    let inside: Vec<&ElementId> = e
        .elements()
        .iter()
        .filter(|el| el.parent_id == Some(id("id5")))
        .map(|el| &el.id)
        .collect();
    assert_eq!(inside, vec![&id("id6"), &id("id7")]);
    assert_eq!(e.connections().len(), 2);
    let arrow = &e.connections()[1];
    assert_eq!(
        (&arrow.source_id, &arrow.target_id),
        (&id("id6"), &id("id7"))
    );
    assert!(e.announcement.starts_with("Group, ") && e.announcement.ends_with(" pasted."));

    // Pasting again goes one more step along.
    e.paste(&clip);
    let third = rect(&e, &e.selection[0].0.clone());
    assert_eq!(
        (third.x, third.y),
        (original.x + GRID * 2.0, original.y + GRID * 2.0)
    );
}

#[test]
fn copies_and_cuts_keep_the_diagram_an_element_opens() {
    let mut e = group_of_two();
    e.replace(&id("id2"), |mut el| {
        el.sub_diagram_id = Some("detail".into());
        el
    });
    let opens = |e: &Engine<Test>| -> Vec<ElementId> {
        e.elements()
            .iter()
            .filter(|el| el.sub_diagram_id == Some("detail".into()))
            .map(|el| el.id.clone())
            .collect()
    };
    e.select(&id("id2"));
    let copy = e.copy_selection().unwrap();
    e.paste(&copy);
    let copied = e.selection[0].clone();
    assert_eq!(
        opens(&e),
        [id("id2"), copied.clone()],
        "the copy opens it too"
    );

    e.select(&id("id2"));
    let cut = e.cut_selection().unwrap();
    e.paste(&cut);
    let moved = e.selection[0].clone();
    assert_eq!(opens(&e), [copied, moved], "the cut one still opens it");
}

#[test]
fn cut_elements_paste_back_where_they_were() {
    let mut e = group_of_two();
    let before = rect(&e, "id2");
    e.select(&id("id2"));
    let clip = e.cut_selection().expect("something is selected");
    assert_eq!(e.announcement, "Item cut.");
    assert!(e.element(&id("id2")).is_none());
    // Its arrow goes with it, but isn't on the clipboard: the other end wasn't copied.
    assert!(e.connections().is_empty());
    assert!(clip.connections.is_empty());

    e.paste(&clip);
    let pasted = e.selection[0].clone();
    assert_eq!(rect(&e, pasted.as_str()), before);
    assert_eq!(e.element(&pasted).unwrap().parent_id, Some(id("id1")));
}

#[test]
fn cutting_a_container_takes_what_it_holds() {
    let mut e = group_of_two();
    e.select(&id("id1"));
    e.cut_selection();
    assert!(e.elements().is_empty());
    assert!(e.connections().is_empty());
    assert!(e.selection.is_empty());
}

#[test]
fn pasting_with_a_container_selected_puts_them_in_it() {
    let mut e = group_of_two();
    e.palette_drop(Kind::Group, Point::new(840.0, 540.0));
    let target = e.selection[0].clone();
    e.select(&id("id2"));
    let clip = e.copy_selection().unwrap();
    e.select(&target);
    e.paste(&clip);
    let pasted = e.selection[0].clone();
    assert_eq!(e.element(&pasted).unwrap().parent_id, Some(target.clone()));
    assert!(rect(&e, target.as_str()).contains_rect(&rect(&e, pasted.as_str())));
}

#[test]
fn nothing_selected_copies_nothing() {
    let mut e = group_of_two();
    e.clear_selection();
    assert!(e.copy_selection().is_none());
    assert!(e.cut_selection().is_none());
    assert_eq!(e.elements().len(), 3);
}

#[test]
fn clipboard_text_reads_back_and_is_checked() {
    let mut e = group_of_two();
    e.select(&id("id1"));
    let text = e.copy_selection().unwrap().to_text();
    let read = Clip::<Test>::from_text(&text).expect("the text reads back");
    assert_eq!(read.elements.len(), 3);
    assert_eq!(read.connections.len(), 1);

    let refused = |text: &str| Clip::<Test>::from_text(text).err().unwrap();
    assert_eq!(
        refused("Hello"),
        "The clipboard doesn’t hold diagram elements."
    );
    assert_eq!(
        refused(&text.replace("\"conceptual\"", "\"physical\"")),
        "The elements were copied from a physical diagram, so they can only be pasted into one."
    );
    assert_eq!(
        refused(&text.replace("\"version\": 1", "\"version\": 2")),
        "The elements were copied from a newer version of ArchHiero. Update it and try again."
    );
    // The elements are checked as a file's are.
    assert_eq!(
        refused(&text.replace("\"kind\": \"item\"", "\"kind\": \"thing\"")),
        "“Item”: “kind” must be one of: group, item."
    );
}
