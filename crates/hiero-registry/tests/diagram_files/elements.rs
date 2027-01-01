//! Elements, on their own and in each other.

use super::*;

#[test]
fn conceptual_high_level_and_physical_elements_have_perspectives() {
    let element = "/diagram/elements/2";
    assert_eq!(
        refused(conceptual(), set(element, "perspectives", json!([]))),
        "“CRM”: “perspectives” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                element,
                "perspectives",
                json!([{"name": "A"}, {"name": "A"}])
            )
        ),
        "“CRM”: The perspective “A” is there twice."
    );
    assert_eq!(
        refused(
            physical(),
            set(
                "/diagram/elements/3",
                "perspectives",
                json!([{"value": "High"}])
            )
        ),
        "“Web” perspective 1: Enter the perspective’s name."
    );
    // Their badges can have a colour and a dashed border.
    let styled = conceptual();
    let mut styled = styled;
    at(&mut styled, element).insert(
        "perspectives".into(),
        json!([{"name": "Security", "color": "green", "dashed": true}]),
    );
    diagram_from_file(&styled).unwrap_or_else(|e| panic!("{e}"));
    // A deployed component diagram's elements have none.
    assert!(
        refused(
            deployed(),
            set(
                "/diagram/elements/1",
                "perspectives",
                json!([{"name": "Cost"}])
            )
        )
        .contains("“perspectives” isn’t a field")
    );
    // An agent gives a high level block perspectives, checked as a file's are.
    let t = ops(DiagramTypeId::HighLevelConceptual);
    let diagram = new_diagram(DiagramTypeId::HighLevelConceptual, "Landscape", None);
    let add = |perspectives: Value| -> Vec<EditOp> {
        serde_json::from_value(json!([
            {"op": "add_element", "kind": "block", "label": "CRM",
             "props": {"perspectives": perspectives}}
        ]))
        .unwrap()
    };
    let outcome = t
        .apply(&diagram, &add(json!([{"name": "Owner", "value": "Sales"}])))
        .unwrap();
    assert_eq!(
        outcome.content.elements[0].props["perspectives"],
        json!([{"name": "Owner", "value": "Sales"}])
    );
    assert!(t.apply(&diagram, &add(json!([{"name": " "}]))).is_err());
}

#[test]
fn elements_on_their_own() {
    let c = conceptual;
    let bot = "/diagram/elements/0";
    assert_eq!(
        refused(c(), |f| at(f, D)["elements"][0] = json!(3)),
        "An element must be an object."
    );
    assert_eq!(
        refused(c(), set(bot, "kind", json!("spaceship"))),
        "“Bot”: “kind” must be one of: actor, domain, application, component, process, job, \
         entity, section, file."
    );
    assert_eq!(
        refused(c(), set(bot, "label", json!(""))),
        "The element a1: Enter a name."
    );
    assert_eq!(refused(c(), remove(bot, "x")), "“Bot”: “x” is missing.");
    assert_eq!(
        refused(c(), set(bot, "y", json!("1"))),
        "“Bot”: “y” must be a number."
    );
    assert_eq!(
        refused(c(), set(bot, "width", json!(0))),
        "“Bot”: “width” must be greater than 0."
    );
    assert_eq!(
        refused(c(), set(bot, "parentId", json!(""))),
        "“Bot”: “parentId” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(bot, "description", json!("Hi"))),
        "“Bot”: “description” isn’t a field an Actor has."
    );
    assert_eq!(
        refused(c(), set(bot, "cloudHosted", json!(true))),
        "“Bot”: “cloudHosted” isn’t a field an Actor has."
    );
    assert_eq!(
        refused(c(), set(bot, "agent", json!(false))),
        "“Bot”: “agent” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(bot, "agent", json!("yes"))),
        "“Bot”: “agent” must be true."
    );
    let db = "/diagram/elements/3";
    assert_eq!(
        refused(c(), set(db, "componentType", json!("default"))),
        "“DB”: “componentType” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(c(), set(db, "componentType", json!("cache"))),
        "“DB”: “componentType” must be one of: database, storage."
    );
    assert_eq!(
        refused(
            c(),
            set("/diagram/elements/2", "description", json!("x".repeat(501)))
        ),
        "“CRM”: Description must be 500 characters or fewer."
    );
    // An element's description may be empty.
    for empty in ["", "  "] {
        let mut file = c();
        set("/diagram/elements/2", "description", json!(empty))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(c(), set("/diagram/elements/2", "description", json!(null))),
        "“CRM”: “description” must be text."
    );

    let p = physical;
    let web = "/diagram/elements/3";
    assert_eq!(
        refused(p(), set(web, "serverType", json!("physical"))),
        "“Web”: “serverType” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!(1))),
        "“Web”: “instanceCount” must be left out when it’s empty or the default."
    );
    for count in [json!(0), json!(2.5), json!(10_000)] {
        assert_eq!(
            refused(p(), set(web, "instanceCount", count)),
            "“Web”: Enter a whole number from 1 to 9999."
        );
    }
    // A minimum or a range is text, in one spelling.
    for range in ["50+", "50-100"] {
        let mut file = p();
        set(web, "instanceCount", json!(range))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!("3"))),
        "“Web”: “instanceCount” must be a number."
    );
    assert_eq!(
        refused(p(), set(web, "instanceCount", json!("50 - 100"))),
        "“Web”: “instanceCount” must be written as 50-100."
    );
    for bad in ["lots", "100-50", "0+", "50-10000"] {
        assert_eq!(
            refused(p(), set(web, "instanceCount", json!(bad))),
            "“Web”: Enter a whole number from 1 to 9999, or a range such as 50+ or 50-100.",
            "{bad}"
        );
    }
    assert_eq!(
        refused(p(), set("/diagram/elements/2", "zoneColor", json!("blue"))),
        "“DMZ”: “zoneColor” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(p(), set("/diagram/elements/5", "instanceCount", json!(2))),
        "“Staff”: “instanceCount” isn’t a field a User has."
    );

    let d = deployed;
    let portal = "/diagram/elements/1";
    for range in ["50+", "50-100"] {
        let mut file = d();
        set(portal, "instanceCount", json!(range))(&mut file);
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(d(), set(portal, "instanceCount", json!("100-50"))),
        "“Portal”: Enter a whole number from 1 to 9999, or a range such as 50+ or 50-100."
    );
    assert_eq!(
        refused(d(), set(portal, "description", json!("a\n".repeat(20)))),
        "“Portal”: Use 20 lines or fewer."
    );
    assert_eq!(
        refused(d(), set(portal, "protocols", json!([]))),
        "“Portal”: “protocols” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(d(), set(portal, "protocols", json!(["", "JWT"]))),
        "“Portal”: “protocols” must be a list of text."
    );
    assert_eq!(
        refused(
            d(),
            set(portal, "protocols", json!(["a", "b", "c", "d", "e", "f"]))
        ),
        "“Portal”: Enter up to 5, separated by commas."
    );
    assert_eq!(
        refused(
            d(),
            set(portal, "protocols", json!(["x".repeat(50), "y".repeat(49)]))
        ),
        "“Portal”: Protocols must be 100 characters or fewer."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["nope"]))),
        "“Portal”: “nope” isn’t a known technology."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["aws", "aws"]))),
        "“Portal”: “aws” is listed twice."
    );
    assert_eq!(
        refused(d(), set(portal, "techStack", json!(["angular", "aws"]))),
        "“Portal”: “aws” must come before “angular”."
    );
    assert_eq!(
        refused(d(), set(portal, "dependency", json!("core"))),
        "“Portal”: “dependency” must be one of: internal, external."
    );
    assert_eq!(
        refused(
            d(),
            set(
                "/diagram/elements/0",
                "characteristics",
                json!(["x".repeat(201)])
            )
        ),
        "“Web”: Characteristics must be 200 characters or fewer."
    );
    assert_eq!(
        refused(
            d(),
            set("/diagram/elements/0", "protocols", json!(["HTTPS"]))
        ),
        "“Web”: “protocols” isn’t a field a Layer has."
    );
}

#[test]
fn elements_together() {
    let c = conceptual;
    assert_eq!(
        refused(c(), set("/diagram/elements/1", "id", json!("a1"))),
        "The id a1 is used twice."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/2", "parentId", json!("zz"))),
        "“CRM”: The parent zz isn’t in the diagram."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/1", "parentId", json!("p1"))),
        "“Sales”: It can’t be inside itself."
    );
    assert_eq!(
        refused(c(), set("/diagram/elements/5", "parentId", json!("d1"))),
        "“Order”: A Domain can’t hold an Entity."
    );
}

#[test]
fn a_component_holds_a_database_or_storage_but_not_another_component() {
    let with_inside = |inner: Value| {
        let mut f = conceptual();
        let elements = f
            .pointer_mut("/diagram/elements")
            .and_then(Value::as_array_mut)
            .unwrap();
        elements
            .push(json!({ "id": "k", "kind": "component", "label": "Billing", "x": 600, "y": 40 }));
        let mut inside = json!({
            "id": "i", "kind": "component", "label": "Inner", "x": 620, "y": 100, "parentId": "k"
        });
        inside
            .as_object_mut()
            .unwrap()
            .extend(inner.as_object().unwrap().clone());
        elements.push(inside);
        f
    };
    for kind in ["database", "storage"] {
        let file = with_inside(json!({ "componentType": kind }));
        diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(
        refused(with_inside(json!({})), |_| {}),
        "“Inner”: A component can hold another component only as a database or storage."
    );
}

#[test]
fn a_font_size_is_left_out_at_its_kinds_default() {
    let crm = "/diagram/elements/2";
    let sales = "/diagram/elements/1";
    let read = |f: Value| diagram_from_file(&f).unwrap_or_else(|e| panic!("{e}"));
    // A box's usual size is 16, and a domain's 20.
    assert_eq!(
        refused(conceptual(), set(crm, "fontSize", json!(16))),
        "“CRM”: “fontSize” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(conceptual(), set(sales, "fontSize", json!(20))),
        "“Sales”: “fontSize” must be left out when it’s empty or the default."
    );
    read({
        let mut f = conceptual();
        set(crm, "fontSize", json!(20))(&mut f);
        set(sales, "fontSize", json!(16))(&mut f);
        f
    });
    for size in [json!(7), json!(49), json!(15.5), json!("16")] {
        assert_eq!(
            refused(conceptual(), set(crm, "fontSize", size)),
            "“CRM”: Font size must be a whole number from 8 to 48."
        );
    }
    // A Conceptual - High Level block's is 14, and a group's 16.
    let high_level = |block: Option<u32>, group: Option<u32>| {
        let mut g = json!({"id": "g", "kind": "group", "label": "Business", "x": 0, "y": 0,
                           "width": 400, "height": 240});
        let mut b = json!({"id": "b", "kind": "block", "label": "CRM", "parentId": "g",
                           "x": 20, "y": 60});
        if let Some(size) = group {
            g["fontSize"] = json!(size);
        }
        if let Some(size) = block {
            b["fontSize"] = json!(size);
        }
        file(json!({
            "id": "22222222-2222-4222-8222-222222222222",
            "name": "Landscape",
            "type": "high-level-conceptual",
            "elements": [g, b],
            "connections": [],
            "createdAt": "2026-10-01T09:00:00.000Z",
            "updatedAt": "2026-10-01T09:00:00.000Z"
        }))
    };
    assert_eq!(
        refused(high_level(Some(14), None), |_| {}),
        "“CRM”: “fontSize” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(high_level(None, Some(16)), |_| {}),
        "“Business”: “fontSize” must be left out when it’s empty or the default."
    );
    read(high_level(Some(16), Some(14)));
}

#[test]
fn an_entity_has_attributes_and_its_diagram_shows_them() {
    let with = |f: Value| -> Value {
        let mut f = f;
        set(
            "/diagram/elements/5",
            "attributes",
            json!([{"name": "id", "type": "uuid", "required": true}, {"name": "note"}]),
        )(&mut f);
        set(D, "showEntityAttributes", json!(true))(&mut f);
        f
    };
    // Kept as it is, and written back the same.
    let file = with(conceptual());
    let diagram = diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        diagram.fields.get("showEntityAttributes"),
        Some(&json!(true))
    );
    assert_eq!(
        diagram.content.elements[5].props.get("attributes"),
        Some(&json!([{"name": "id", "type": "uuid", "required": true}, {"name": "note"}]))
    );
    assert_eq!(
        refused(
            conceptual(),
            set("/diagram/elements/2", "attributes", json!([{"name": "id"}]))
        ),
        "“CRM”: “attributes” isn’t a field an Application has."
    );
    assert_eq!(
        refused(
            conceptual(),
            set("/diagram/elements/5", "attributes", json!([]))
        ),
        "“Order”: “attributes” must be left out when it’s empty or the default."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                "/diagram/elements/5",
                "attributes",
                json!([{"type": "uuid"}])
            )
        ),
        "“Order” attribute 1: Enter the attribute’s name."
    );
    assert_eq!(
        refused(
            conceptual(),
            set(
                "/diagram/elements/5",
                "attributes",
                json!([{"name": "x".repeat(81)}])
            )
        ),
        "“Order” attribute 1: An attribute’s name must be 80 characters or fewer."
    );
    assert_eq!(
        refused(conceptual(), set(D, "showEntityAttributes", json!(false))),
        "The diagram: “showEntityAttributes” must be true, or left out when it's false."
    );
}

#[test]
fn a_physical_diagram_has_icons() {
    const ZONE: &str = "/diagram/elements/2";
    const ICON: &str = "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=";
    let mut file = physical();
    set(ZONE, "icon", json!(ICON))(&mut file);
    set(ZONE, "namePosition", json!("bottom"))(&mut file);
    let diagram = diagram_from_file(&file).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        diagram.content.elements[2].props.get("icon"),
        Some(&json!(ICON))
    );
    for bad in [json!("aws:amazon-ec2"), json!(3)] {
        assert!(
            refused(physical(), set(ZONE, "icon", bad)).contains("as a Base64 data URI"),
            "an icon is an image"
        );
    }
    // What has no icon can't be given one.
    assert!(
        refused(
            conceptual(),
            set("/diagram/elements/0", "icon", json!(ICON))
        )
        .contains("icon")
    );
    assert_eq!(
        refused(physical(), set(ZONE, "fontSize", json!(14))),
        "“DMZ”: “fontSize” must be left out when it’s empty or the default."
    );
}

#[test]
fn a_file_from_when_there_were_icon_packs_is_read_without_them() {
    const ZONE: &str = "/diagram/elements/2";
    let plain = diagram_from_file(&physical()).unwrap();
    let mut file = physical();
    set(D, "iconPacks", json!(["aws"]))(&mut file);
    set(ZONE, "iconId", json!("aws-grp:region"))(&mut file);
    assert_eq!(diagram_from_file(&file).unwrap(), plain);
    // Nor does a diagram kept since then put them in a file.
    let mut kept = plain.clone();
    kept.fields.insert("iconPacks".into(), json!(["aws"]));
    let props = &mut kept.content.elements[2].props;
    props.insert("iconId".into(), json!("aws-grp:region"));
    assert_eq!(
        hiero_core::file::diagram_to_json(&kept),
        hiero_core::file::diagram_to_json(&plain)
    );
    assert!(refused(conceptual(), set(D, "iconPacks", json!(["aws"]))).contains("iconPacks"));
    // What isn't a diagram at all is refused as ever.
    for not_one in [json!([]), json!({ "diagram": 3 }), json!("text")] {
        assert!(diagram_from_file(&not_one).is_err());
    }
}
