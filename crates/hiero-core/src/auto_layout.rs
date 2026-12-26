//! A layered layout, for diagrams that come without positions, such as a Structurizr workspace
//! written in its DSL, or that are to be tidied. Elements are put in ranks, so arrows run one
//! way, from rank to rank, either down, up, right, or left, after Sugiyama et al.:
//!
//! 1. Ranks: each element a rank after what points to it, then moved, where that's allowed, to
//!    shorten its arrows, so arrows skip as few ranks as they can. Two elements that the same
//!    thing points to, one pointing to the other, go side by side, their arrow running sideways.
//! 2. Bends: an arrow that skips ranks gets a hidden bend in each rank it crosses, which takes up
//!    room like a thin element, so the rank keeps a gap for it.
//! 3. Order: each rank ordered by where what it's joined to is, sweeping down and up the ranks,
//!    then neighbours swapped wherever that uncrosses arrows, keeping the order with the fewest
//!    crossings.
//! 4. Positions: each element pulled across its rank towards what it's joined to, and a long
//!    arrow's bends most of all, so arrows run as straight as they can and a long one keeps a
//!    straight lane, with elements kept apart.
//!
//! Elements in a container, such as a C4 boundary, are laid out inside it first, and the
//! container, then sized to fit them, is laid out among its own siblings as one element. Arrows
//! that leave a container count, among its siblings, as the container's, pulling it into line
//! with what they join inside it, and inside it they pull what they join towards where the
//! other end was the time before: the whole layout is worked out a few times. It's also tried
//! with each group's members in a few different orders, which are the same each time, and the
//! tidiest is kept: the one whose arrows, drawn straight, cross each other and run through
//! elements least. Everything is on the grid.
//!
//! [`tidiest_layout`] lays a diagram out both down and across the page, keeping the tidier, and
//! [`untidiness_of`] scores any layout, so one laid out by hand can be kept where it's as tidy.
//! This follows the prototype's `c4-auto-layout.ts`, so both lay a diagram out alike.

use std::collections::{HashMap, HashSet};

use crate::geometry::{GRID, Point, Rect};
use crate::layout::MIN_CONTAINER_SIZE;

/// Which way arrows run, from rank to rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutDirection {
    TopBottom,
    BottomTop,
    LeftRight,
    RightLeft,
}

impl LayoutDirection {
    /// As Structurizr names it, such as "TopBottom".
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "TopBottom" => Self::TopBottom,
            "BottomTop" => Self::BottomTop,
            "LeftRight" => Self::LeftRight,
            "RightLeft" => Self::RightLeft,
            _ => return None,
        })
    }

    fn horizontal(self) -> bool {
        matches!(self, Self::LeftRight | Self::RightLeft)
    }

    fn reversed(self) -> bool {
        matches!(self, Self::BottomTop | Self::RightLeft)
    }
}

/// An element to place, of a fixed size unless it holds others.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutNode {
    pub id: String,
    pub width: f64,
    pub height: f64,
    /// The container it's in, which must be one of the nodes.
    pub parent_id: Option<String>,
    /// For a container: the height of its header, above what it holds.
    pub header: f64,
    /// For a container: the gap it keeps round what it holds.
    pub padding: f64,
    /// For a container: the space it keeps below what it holds, such as for its name.
    pub footer: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutEdge {
    pub source_id: String,
    pub target_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOptions {
    pub direction: LayoutDirection,
    /// The gap between ranks, in pixels.
    pub rank_separation: f64,
    /// The gap between elements in the same rank, in pixels.
    pub node_separation: f64,
    /// Where the drawing's top-left corner goes.
    pub origin: Point,
}

/// The gaps the layout keeps, at least, for the text on arrows, and where drawings start: two
/// grid steps in from the canvas's corner.
pub const RANK_SEPARATION: f64 = 120.0;
pub const NODE_SEPARATION: f64 = 60.0;
pub const ORIGIN: Point = Point::new(GRID * 2.0, GRID * 2.0);

/// How many times the whole layout is worked out. Each time after the first, what's inside a
/// container is arranged knowing where what its arrows join outside it was the time before.
const PASSES: usize = 4;
/// How many times the layout is tried, the first time in the order the elements were given,
/// and after that in a different order each time, keeping the tidiest.
const ATTEMPTS: u32 = 8;
/// How many times ranks are tightened, at most.
const RANK_SWEEPS: usize = 30;
/// How many times the order within ranks is improved, down and then up.
const ORDER_SWEEPS: usize = 24;
/// How many times positions across ranks are improved, alternately down and up.
const PLACEMENT_SWEEPS: usize = 80;
/// How much untidier a drawing counts for each time it's taller than it's wide, beyond square.
const TALLNESS: f64 = 4.0;
/// The directions a whole diagram is tried in, the first preferred where they're as tidy.
pub const DIRECTIONS: [LayoutDirection; 2] =
    [LayoutDirection::TopBottom, LayoutDirection::LeftRight];

/// How hard a piece of an arrow pulls its ends into line.
const PULL_ELEMENTS: f64 = 1.0;
const PULL_END: f64 = 2.0;
const PULL_BENDS: f64 = 8.0;
const PULL_OUTSIDE: f64 = 1.0;

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn up_to_grid(v: f64) -> f64 {
    (v / GRID).ceil() * GRID
}

fn snap_point(p: Point) -> Point {
    Point::new(js_round(p.x / GRID) * GRID, js_round(p.y / GRID) * GRID)
}

/// A piece of an arrow, from an element or bend in one rank to one in the next.
#[derive(Debug, Clone)]
struct Link {
    upper: String,
    lower: String,
    weight: f64,
    upper_offset: f64,
    lower_offset: f64,
}

struct Layers {
    ranks: Vec<Vec<String>>,
    links: Vec<Link>,
    bends: HashSet<String>,
    /// Elements joined by a sideways arrow, each way, in the order they were paired.
    partner: Vec<(String, String)>,
}

impl Layers {
    fn partner_of(&self, id: &str) -> Option<&str> {
        self.partner
            .iter()
            .find(|(a, _)| a == id)
            .map(|(_, b)| b.as_str())
    }
}

/// Where something outside a group, joined to one of its members, is.
#[derive(Debug, Clone)]
struct Anchor {
    member: String,
    across: Option<f64>,
    along: f64,
    offset: f64,
}

struct Context<'a> {
    by_id: &'a HashMap<String, &'a LayoutNode>,
    children_of: &'a [(Option<String>, Vec<String>)],
    edges: &'a [LayoutEdge],
    options: LayoutOptions,
    relative: HashMap<String, Rect>,
    previous: Option<&'a HashMap<String, Rect>>,
}

fn children<'a>(
    children_of: &'a [(Option<String>, Vec<String>)],
    parent: Option<&str>,
) -> &'a [String] {
    children_of
        .iter()
        .find(|(p, _)| p.as_deref() == parent)
        .map_or(&[], |(_, ids)| ids.as_slice())
}

fn children_by_parent(
    nodes: &[&LayoutNode],
    by_id: &HashMap<String, &LayoutNode>,
) -> Vec<(Option<String>, Vec<String>)> {
    let mut out: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for node in nodes {
        let parent = node.parent_id.clone().filter(|p| by_id.contains_key(p));
        match out.iter_mut().find(|(p, _)| *p == parent) {
            Some((_, ids)) => ids.push(node.id.clone()),
            None => out.push((parent, vec![node.id.clone()])),
        }
    }
    out
}

/// Where each of `nodes` goes, by id. A container is given the size that holds what's in it,
/// but no smaller than its own nor than `MIN_CONTAINER_SIZE`.
pub fn layered_layout(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    options: LayoutOptions,
) -> HashMap<String, Rect> {
    let by_id: HashMap<String, &LayoutNode> = nodes.iter().map(|n| (n.id.clone(), n)).collect();
    let all: Vec<&LayoutNode> = nodes.iter().collect();
    let children_of = children_by_parent(&all, &by_id);
    let gridded = LayoutOptions {
        origin: snap_point(options.origin),
        rank_separation: up_to_grid(options.rank_separation),
        node_separation: up_to_grid(options.node_separation),
        ..options
    };
    let mut best: Option<(HashMap<String, Rect>, f64)> = None;
    for attempt in 0..ATTEMPTS {
        if best.as_ref().is_some_and(|(_, score)| *score == 0.0) {
            break;
        }
        // The first time in the order given; after that, each group's members shuffled.
        let mut random = Seeded::new(attempt);
        let order: Vec<(Option<String>, Vec<String>)> = if attempt == 0 {
            children_of.clone()
        } else {
            children_of
                .iter()
                .map(|(parent, ids)| (parent.clone(), shuffled(ids, &mut random)))
                .collect()
        };
        let top: Vec<String> = children(&order, None).to_vec();
        let mut previous: Option<HashMap<String, Rect>> = None;
        for _ in 0..PASSES {
            let mut context = Context {
                by_id: &by_id,
                children_of: &order,
                edges,
                options: gridded,
                relative: HashMap::new(),
                previous: previous.as_ref(),
            };
            lay_out_group(None, &top, &mut context);
            // The absolute positions: each group's members offset by where its container is.
            let mut placed = HashMap::new();
            place(&top, gridded.origin, &context, &order, &mut placed);
            let score = untidiness(&placed, &by_id, &order, edges);
            if best.as_ref().is_none_or(|(_, s)| score < *s) {
                best = Some((placed.clone(), score));
            }
            if score == 0.0 || edges.is_empty() {
                break;
            }
            previous = Some(placed);
        }
        if edges.is_empty() {
            break;
        }
    }
    best.map(|(placed, _)| placed).unwrap_or_default()
}

fn place(
    ids: &[String],
    offset: Point,
    context: &Context<'_>,
    order: &[(Option<String>, Vec<String>)],
    placed: &mut HashMap<String, Rect>,
) {
    for id in ids {
        let rect = context.relative[id];
        let at = Rect::new(
            offset.x + rect.x,
            offset.y + rect.y,
            rect.width,
            rect.height,
        );
        placed.insert(id.clone(), at);
        let node = context.by_id[id];
        let inner = children(order, Some(id));
        if !inner.is_empty() {
            place(
                inner,
                Point::new(at.x + node.padding, at.y + node.header),
                context,
                order,
                placed,
            );
        }
    }
}

/// How untidy `placed`, where each of `nodes` is, is, lower being tidier: how many of `edges`,
/// drawn straight between their elements' middles, cross, twice how many elements they run
/// through, other than those they join or that hold them, twice how many pairs of elements
/// overlap, and more the taller the drawing is than it's wide.
pub fn untidiness_of(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    placed: &HashMap<String, Rect>,
) -> f64 {
    let kept: Vec<&LayoutNode> = nodes
        .iter()
        .filter(|n| placed.contains_key(&n.id))
        .collect();
    let by_id: HashMap<String, &LayoutNode> = kept.iter().map(|n| (n.id.clone(), *n)).collect();
    let children_of = children_by_parent(&kept, &by_id);
    let leaves: Vec<Rect> = kept
        .iter()
        .filter(|n| children(&children_of, Some(&n.id)).is_empty())
        .map(|n| placed[&n.id])
        .collect();
    let mut overlapping = 0.0;
    for (i, a) in leaves.iter().enumerate() {
        for b in &leaves[i + 1..] {
            if a.overlaps(b) {
                overlapping += 1.0;
            }
        }
    }
    let rects: Vec<Rect> = kept.iter().map(|n| placed[&n.id]).collect();
    let width = rects
        .iter()
        .map(Rect::right)
        .fold(f64::NEG_INFINITY, f64::max)
        - rects.iter().map(|r| r.x).fold(f64::INFINITY, f64::min);
    let height = rects
        .iter()
        .map(Rect::bottom)
        .fold(f64::NEG_INFINITY, f64::max)
        - rects.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
    let tallness = if width > 0.0 {
        (height / width - 1.0).max(0.0)
    } else {
        0.0
    };
    untidiness(placed, &by_id, &children_of, edges) + overlapping * 2.0 + tallness * TALLNESS
}

/// `nodes` laid out by [`layered_layout`] in each of `directions`, keeping whichever is tidier
/// by [`untidiness_of`], the first where they're as tidy, with how untidy that is.
pub fn tidiest_layout(
    nodes: &[LayoutNode],
    edges: &[LayoutEdge],
    spacing: LayoutOptions,
    directions: &[LayoutDirection],
) -> (HashMap<String, Rect>, f64) {
    let mut best: Option<(HashMap<String, Rect>, f64)> = None;
    for direction in directions {
        let placed = layered_layout(
            nodes,
            edges,
            LayoutOptions {
                direction: *direction,
                ..spacing
            },
        );
        let score = untidiness_of(nodes, edges, &placed);
        if best.as_ref().is_none_or(|(_, s)| score < *s) {
            best = Some((placed, score));
        }
    }
    best.unwrap_or_default()
}

/// An edge between two members, and the elements, in or the same as them, that it joins.
struct Joined {
    source: String,
    target: String,
    from: String,
    to: String,
}

/// An edge between a member, or something in it, and something outside the group.
struct Leaving {
    member: String,
    inside: String,
    outside: String,
    coming_in: bool,
}

#[derive(Debug, Clone, Copy)]
struct Size2 {
    width: f64,
    height: f64,
}

/// Lays out `members`, siblings in `container` or at the top, after laying out what each of
/// them holds. Adds each one's position, from the group's top left, and size to `relative`, and
/// returns the size of the whole group.
fn lay_out_group(container: Option<&str>, members: &[String], context: &mut Context<'_>) -> Size2 {
    let options = context.options;
    let mut sizes: HashMap<String, Size2> = HashMap::new();
    for id in members {
        let node = context.by_id[id];
        let inner_ids = children(context.children_of, Some(id)).to_vec();
        if inner_ids.is_empty() {
            sizes.insert(
                id.clone(),
                Size2 {
                    width: up_to_grid(node.width),
                    height: up_to_grid(node.height),
                },
            );
            continue;
        }
        let inner = lay_out_group(Some(id), &inner_ids, context);
        sizes.insert(
            id.clone(),
            Size2 {
                width: up_to_grid(
                    node.width
                        .max(MIN_CONTAINER_SIZE.width)
                        .max(inner.width + node.padding * 2.0),
                ),
                height: up_to_grid(
                    node.height
                        .max(MIN_CONTAINER_SIZE.height)
                        .max(node.header + inner.height + node.padding + node.footer),
                ),
            },
        );
    }
    let horizontal = options.direction.horizontal();
    let reversed = options.direction.reversed();
    let along = |s: Size2| if horizontal { s.width } else { s.height };
    let across = |s: Size2| if horizontal { s.height } else { s.width };
    let across_start = |p: Point| if horizontal { p.y } else { p.x };
    let along_start = |p: Point| if horizontal { p.x } else { p.y };
    let rect_size = |r: &Rect| Size2 {
        width: r.width,
        height: r.height,
    };

    // Where `endpoint`, in `member` or `member` itself, is across, from the member's middle.
    let by_id = context.by_id;
    let offset_in = |relative: &HashMap<String, Rect>, member: &str, endpoint: &str| -> f64 {
        if endpoint == member {
            return 0.0;
        }
        let mut at = across(rect_size(&relative[endpoint])) / 2.0;
        let mut id = endpoint.to_owned();
        while id != member {
            let parent = by_id[&id].parent_id.clone().unwrap_or_default();
            let rect = relative[&id];
            let parent_node = by_id[&parent];
            at += across_start(Point::new(rect.x, rect.y))
                + if horizontal {
                    parent_node.header
                } else {
                    parent_node.padding
                };
            id = parent;
        }
        at - across(sizes[member]) / 2.0
    };

    let (inner, outer) = group_edges(members, by_id, context.edges);
    let mut offsets: HashMap<(String, String), Vec<f64>> = HashMap::new();
    for e in &inner {
        let a = offset_in(&context.relative, &e.source, &e.from);
        let b = offset_in(&context.relative, &e.target, &e.to);
        offsets
            .entry((e.source.clone(), e.target.clone()))
            .or_default()
            .push(a);
        offsets
            .entry((e.target.clone(), e.source.clone()))
            .or_default()
            .push(b);
    }
    let offset_of = |member: &str, other: &str| -> f64 {
        offsets
            .get(&(member.to_owned(), other.to_owned()))
            .map_or(0.0, |all| all.iter().sum::<f64>() / all.len() as f64)
    };

    // Where what members join outside the group was, from the group's start, the time before.
    let frame = frame_of(container, members, context);
    let anchors: Vec<Anchor> = outer
        .iter()
        .map(|l| {
            let offset = offset_in(&context.relative, &l.member, &l.inside);
            let at = context.previous.and_then(|p| p.get(&l.outside));
            match (frame, at) {
                (Some(frame), Some(at)) => {
                    let middle = at.center();
                    let fraction = ((along_start(middle) - frame.along) / frame.length.max(1.0))
                        .clamp(0.0, 1.0);
                    Anchor {
                        member: l.member.clone(),
                        across: Some(across_start(middle) - frame.across),
                        along: if reversed { 1.0 - fraction } else { fraction },
                        offset,
                    }
                }
                _ => Anchor {
                    member: l.member.clone(),
                    across: None,
                    along: if l.coming_in { 0.0 } else { 1.0 },
                    offset,
                },
            }
        })
        .collect();

    let mut pairs: Vec<(String, String)> = Vec::new();
    for e in &inner {
        let pair = (e.source.clone(), e.target.clone());
        if !pairs.contains(&pair) {
            pairs.push(pair);
        }
    }
    let ranked = rank_members(members, &pairs, &anchors);
    let mut layers = with_bends(&ranked.ranks, &ranked.edges, &offset_of);
    for (source, target) in &ranked.flat {
        layers.partner.push((source.clone(), target.clone()));
        layers.partner.push((target.clone(), source.clone()));
    }
    let breadth_of = |layers: &Layers, id: &str| {
        if layers.bends.contains(id) {
            0.0
        } else {
            across(sizes[id])
        }
    };
    // Elements side by side, joined by a sideways arrow, keep the room between ranks, for its text.
    let separation = |layers: &Layers, a: &str, b: &str| {
        if layers.partner_of(a) == Some(b) {
            options.node_separation.max(options.rank_separation)
        } else {
            options.node_separation
        }
    };
    order_layers(&mut layers, members, &anchors, frame.map(|f| f.breadth));
    let centres = place_across(&layers, &breadth_of, &separation, &anchors);

    // Each element's start across its rank, on the grid and still apart.
    let mut element_ranks: Vec<Vec<String>> = layers
        .ranks
        .iter()
        .map(|rank| {
            rank.iter()
                .filter(|id| !layers.bends.contains(*id))
                .cloned()
                .collect()
        })
        .collect();
    let mut starts: Vec<(String, f64)> = Vec::new();
    for rank in &element_ranks {
        let mut next = f64::NEG_INFINITY;
        for (i, id) in rank.iter().enumerate() {
            let wanted = centres[id] - breadth_of(&layers, id) / 2.0;
            let min = if i > 0 {
                next + separation(&layers, &rank[i - 1], id)
            } else {
                next
            };
            let start = min.max(js_round(wanted / GRID) * GRID);
            starts.push((id.clone(), start));
            next = start + breadth_of(&layers, id);
        }
    }
    // Moved so the group starts at its start.
    let first = starts.iter().map(|(_, s)| *s).fold(f64::INFINITY, f64::min);
    let breadth = starts
        .iter()
        .map(|(id, s)| s - first + breadth_of(&layers, id))
        .fold(0.0, f64::max);
    let start_of: HashMap<&str, f64> = starts.iter().map(|(id, s)| (id.as_str(), *s)).collect();

    if reversed {
        element_ranks.reverse();
    }
    let rank_depth: Vec<f64> = element_ranks
        .iter()
        .map(|rank| rank.iter().map(|id| along(sizes[id])).fold(0.0, f64::max))
        .collect();
    let mut depth = 0.0;
    let count = element_ranks.len();
    for (r, rank) in element_ranks.iter().enumerate() {
        // Each element centred along its rank.
        for id in rank {
            let size = sizes[id];
            let offset = up_to_grid((rank_depth[r] - along(size)) / 2.0);
            let at = start_of[id.as_str()] - first;
            let rect = if horizontal {
                Rect::new(depth + offset, at, size.width, size.height)
            } else {
                Rect::new(at, depth + offset, size.width, size.height)
            };
            context.relative.insert(id.clone(), rect);
        }
        depth += rank_depth[r]
            + if r + 1 < count {
                options.rank_separation
            } else {
                0.0
            };
    }
    if horizontal {
        Size2 {
            width: depth,
            height: breadth,
        }
    } else {
        Size2 {
            width: breadth,
            height: depth,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    across: f64,
    along: f64,
    breadth: f64,
    length: f64,
}

/// Where the group of `members` in `container` started, across and along, and how broad and
/// long it was, the time before, if there was one.
fn frame_of(container: Option<&str>, members: &[String], context: &Context<'_>) -> Option<Frame> {
    let previous = context.previous?;
    let horizontal = context.options.direction.horizontal();
    let start = match container {
        Some(c) => {
            let rect = previous.get(c)?;
            let node = context.by_id[c];
            Point::new(rect.x + node.padding, rect.y + node.header)
        }
        None => context.options.origin,
    };
    let rects: Vec<&Rect> = members.iter().filter_map(|id| previous.get(id)).collect();
    let right = rects
        .iter()
        .map(|r| r.right())
        .fold(f64::NEG_INFINITY, f64::max)
        - start.x;
    let bottom = rects
        .iter()
        .map(|r| r.bottom())
        .fold(f64::NEG_INFINITY, f64::max)
        - start.y;
    Some(if horizontal {
        Frame {
            across: start.y,
            along: start.x,
            breadth: bottom,
            length: right,
        }
    } else {
        Frame {
            across: start.x,
            along: start.y,
            breadth: right,
            length: bottom,
        }
    })
}

/// The edges between `members`: one from or to something inside a member counts as that
/// member's, and one within a member doesn't count. Edges leaving the group are given apart.
fn group_edges(
    members: &[String],
    by_id: &HashMap<String, &LayoutNode>,
    edges: &[LayoutEdge],
) -> (Vec<Joined>, Vec<Leaving>) {
    let member_set: HashSet<&str> = members.iter().map(String::as_str).collect();
    let member_of = |id: &str| -> Option<String> {
        let mut seen = HashSet::new();
        let mut at = Some(id.to_owned());
        while let Some(current) = at {
            if !seen.insert(current.clone()) {
                return None;
            }
            if member_set.contains(current.as_str()) {
                return Some(current);
            }
            at = by_id.get(&current).and_then(|n| n.parent_id.clone());
        }
        None
    };
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for e in edges {
        if !by_id.contains_key(&e.source_id) || !by_id.contains_key(&e.target_id) {
            continue;
        }
        let source = member_of(&e.source_id);
        let target = member_of(&e.target_id);
        match (source, target) {
            (Some(source), Some(target)) => {
                if source != target {
                    inner.push(Joined {
                        source,
                        target,
                        from: e.source_id.clone(),
                        to: e.target_id.clone(),
                    });
                }
            }
            (Some(source), None) if !is_within(&e.target_id, &source, by_id) => {
                outer.push(Leaving {
                    member: source,
                    inside: e.source_id.clone(),
                    outside: e.target_id.clone(),
                    coming_in: false,
                });
            }
            (None, Some(target)) if !is_within(&e.source_id, &target, by_id) => {
                outer.push(Leaving {
                    member: target,
                    inside: e.target_id.clone(),
                    outside: e.source_id.clone(),
                    coming_in: true,
                });
            }
            _ => {}
        }
    }
    (inner, outer)
}

/// Whether `container` holds `id`, however deep, or is it.
fn is_within(container: &str, id: &str, by_id: &HashMap<String, &LayoutNode>) -> bool {
    let mut seen = HashSet::new();
    let mut at = Some(id.to_owned());
    while let Some(current) = at {
        if current == container {
            return true;
        }
        if !seen.insert(current.clone()) {
            return false;
        }
        at = by_id.get(&current).and_then(|n| n.parent_id.clone());
    }
    false
}

mod layers;
use layers::{Seeded, order_layers, place_across, rank_members, shuffled, untidiness, with_bends};

#[cfg(test)]
mod tests;
