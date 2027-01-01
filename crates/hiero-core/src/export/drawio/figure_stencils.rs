//! The draw.io stencils made from figures' geometry: the small firewalls on zones' edges, a
//! container's ship, and a gateway.

use std::sync::LazyLock;

use super::{fmt_num, pack_stencil};
use crate::figures::firewall::{LOW, UPRIGHT, Wall};
use crate::figures::{container_stack, gateway as figure};
use crate::geometry::round2;

/// A figure's stencils: with black details, and with white.
type Stencils = LazyLock<[String; 2]>;

static LOW_STENCILS: Stencils = LazyLock::new(|| stencils(LOW, "ArchHiero low firewall"));
static UPRIGHT_STENCILS: Stencils =
    LazyLock::new(|| stencils(UPRIGHT, "ArchHiero vertical low firewall"));

/// The stencil of the firewall on a zone's top or bottom edge, its mortar black or `white`.
pub(super) fn low_firewall(white: bool) -> &'static str {
    &LOW_STENCILS[usize::from(white)]
}

/// The stencil of the firewall on a zone's left or right edge, its mortar black or `white`.
pub(super) fn upright_firewall(white: bool) -> &'static str {
    &UPRIGHT_STENCILS[usize::from(white)]
}

/// A container's ship, at the top of a server's 120 × 100 area, with room for its name below.
pub(super) fn container() -> &'static str {
    static STENCIL: LazyLock<String> = LazyLock::new(|| {
        // The figure is 54 wide, centred in the area.
        let squares: String = container_stack::squares()
            .map(|s| {
                format!(
                    r#"<rect x="{}" y="{}" w="{}" h="{}"/><fillstroke/>"#,
                    fmt_num(s.x + 33.0),
                    fmt_num(s.y),
                    fmt_num(s.width),
                    fmt_num(s.height)
                )
            })
            .collect();
        // Its hull's outline, as `container_stack::HULL`.
        pack_stencil(&format!(
            concat!(
                r#"<shape name="ArchHiero container" w="120" h="100" aspect="variable" strokewidth="inherit">"#,
                "<connections/><background><path>",
                r#"<move x="34" y="29.5"/><line x="68" y="29.5"/><line x="68" y="9.5"/>"#,
                r#"<line x="74" y="9.5"/><line x="74" y="29.5"/><line x="86" y="29.5"/>"#,
                r#"<quad x1="85.5" y1="39" x2="79" y2="39"/><line x="39" y="39"/>"#,
                r#"<quad x1="34.5" y1="39" x2="34" y2="29.5"/><close/>"#,
                "</path></background><foreground><fillstroke/>{}</foreground></shape>"
            ),
            squares
        ))
    });
    &STENCIL
}

/// A gateway's box, at the top of its 120 × 100 area, its ports black or `white`.
pub(super) fn gateway(white: bool) -> &'static str {
    static STENCILS: Stencils = LazyLock::new(|| {
        // The figure is 58 wide, centred in the area.
        let ports: String = figure::ports()
            .map(|corners| {
                let [first, rest @ ..] =
                    corners.map(|c| format!(r#"x="{}" y="{}""#, fmt_num(c.x + 31.0), fmt_num(c.y)));
                let lines: String = rest.iter().map(|c| format!("<line {c}/>")).collect();
                format!("<path><move {first}/>{lines}<close/></path><fillstroke/>")
            })
            .collect();
        ["#000000", "#ffffff"].map(|detail| {
            pack_stencil(&format!(
                concat!(
                    r#"<shape name="ArchHiero gateway" w="120" h="100" aspect="variable" strokewidth="inherit">"#,
                    r#"<connections/><background><roundrect x="32" y="1" w="56" h="38" arcsize="7.89"/></background>"#,
                    r#"<foreground><fillstroke/><strokewidth width="{}"/>"#,
                    r#"<fillcolor color="{detail}"/><strokecolor color="{detail}"/>{}</foreground></shape>"#
                ),
                fmt_num(figure::DETAIL_WIDTH),
                ports,
                detail = detail
            ))
        })
    });
    &STENCILS[usize::from(white)]
}

fn stencils(wall: Wall, name: &str) -> [String; 2] {
    let (size, body) = (wall.size(), wall.body());
    let n = |v: f64| fmt_num(round2(v));
    let lines: String = wall
        .mortar()
        .iter()
        .map(|s| {
            format!(
                r#"<move x="{}" y="{}"/><line x="{}" y="{}"/>"#,
                n(s.from.x),
                n(s.from.y),
                n(s.to.x),
                n(s.to.y)
            )
        })
        .collect();
    ["#000000", "#ffffff"].map(|mortar| {
        pack_stencil(&format!(
            concat!(
                r#"<shape name="{}" w="{}" h="{}" aspect="variable" strokewidth="inherit">"#,
                "<connections/>",
                r#"<background><rect x="{}" y="{}" w="{}" h="{}"/></background>"#,
                r#"<foreground><fillstroke/><strokewidth width="{}"/><strokecolor color="{}"/>"#,
                "<path>{}</path><stroke/></foreground></shape>"
            ),
            name,
            n(size.width),
            n(size.height),
            n(body.x),
            n(body.y),
            n(body.width),
            n(body.height),
            n(wall.mortar_width),
            mortar,
            lines
        ))
    })
}
