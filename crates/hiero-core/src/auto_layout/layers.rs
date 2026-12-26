//! Layer assignment, crossing reduction, and cross-axis placement.

use super::{
    Anchor, GRID, HashMap, HashSet, Layers, LayoutEdge, LayoutNode, Link, ORDER_SWEEPS,
    PLACEMENT_SWEEPS, PULL_BENDS, PULL_ELEMENTS, PULL_END, PULL_OUTSIDE, Point, RANK_SWEEPS, Rect,
    children, is_within, js_round,
};

pub(super) struct Ranked {
    pub(super) ranks: Vec<Vec<String>>,
    pub(super) edges: Vec<(String, String)>,
    pub(super) flat: Vec<(String, String)>,
}

/// `members` in ranks, with `edges` turned round where that breaks loops, so each runs from an
/// earlier rank to a later one, or sideways within one. Members joined to nothing fill the
/// ranks with fewest elements. An arrow between two members that something else points to both
/// of, or that both point to the same thing, may run sideways, joining them side by side.
pub(super) fn rank_members(
    members: &[String],
    edges: &[(String, String)],
    anchors: &[Anchor],
) -> Ranked {
    let mut oriented: Vec<(String, String)> = Vec::new();
    for e in acyclic(members, edges) {
        if !oriented.contains(&e) {
            oriented.push(e);
        }
    }
    let joins: HashSet<(String, String)> = oriented.iter().cloned().collect();
    let has = |a: &str, b: &str| joins.contains(&(a.to_owned(), b.to_owned()));
    let shared = |(b, c): &(String, String), points_to: bool| {
        members.iter().any(|x| {
            x != b
                && x != c
                && if points_to {
                    has(x, b) && has(x, c)
                } else {
                    has(b, x) && has(c, x)
                }
        })
    };
    // Those between what the same thing points to first, so what uses both stays above them.
    let candidates: Vec<(String, String)> = oriented
        .iter()
        .filter(|e| shared(e, true))
        .chain(
            oriented
                .iter()
                .filter(|e| !shared(e, true) && shared(e, false)),
        )
        .cloned()
        .collect();
    let touched: HashSet<&str> = oriented
        .iter()
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let mut outside: HashMap<String, Vec<f64>> = HashMap::new();
    for a in anchors {
        outside.entry(a.member.clone()).or_default().push(a.along);
    }
    let loose: Vec<String> = members
        .iter()
        .filter(|id| !touched.contains(id.as_str()) && !outside.contains_key(*id))
        .cloned()
        .collect();
    let joined: Vec<String> = members
        .iter()
        .filter(|id| !loose.contains(id))
        .cloned()
        .collect();

    let mut sideways: HashSet<(String, String)> = HashSet::new();
    let mut paired: HashSet<String> = HashSet::new();
    let rank_without = |sideways: &HashSet<(String, String)>| {
        let kept: Vec<(String, String)> = oriented
            .iter()
            .filter(|e| !sideways.contains(*e))
            .cloned()
            .collect();
        rank_by(members, &joined, &kept, &outside)
    };
    let mut rank = rank_without(&sideways);
    for (b, c) in &candidates {
        if paired.contains(b) || paired.contains(c) {
            continue;
        }
        sideways.insert((b.clone(), c.clone()));
        let tried = rank_without(&sideways);
        if tried[b] == tried[c] {
            paired.insert(b.clone());
            paired.insert(c.clone());
            rank = tried;
        } else {
            sideways.remove(&(b.clone(), c.clone()));
        }
    }
    // Those that later ones moved apart run as usual after all.
    loop {
        let mut changed = false;
        for (b, c) in &candidates {
            let key = (b.clone(), c.clone());
            if sideways.contains(&key) && rank[b] != rank[c] {
                sideways.remove(&key);
                changed = true;
            }
        }
        if !changed {
            break;
        }
        rank = rank_without(&sideways);
    }
    let flat: Vec<(String, String)> = candidates
        .iter()
        .filter(|e| sideways.contains(*e))
        .cloned()
        .collect();

    let mut used: Vec<i64> = Vec::new();
    for id in &joined {
        if !used.contains(&rank[id]) {
            used.push(rank[id]);
        }
    }
    used.sort_unstable();
    let mut ranks: Vec<Vec<String>> = used.iter().map(|_| Vec::new()).collect();
    for id in &joined {
        let at = used.iter().position(|r| *r == rank[id]).unwrap_or(0);
        ranks[at].push(id.clone());
    }
    let per_rank = ((members.len() as f64).sqrt().ceil() as usize).max(4);
    for id in loose {
        let roomy = ranks
            .iter_mut()
            .filter(|r| r.len() < per_rank)
            .reduce(|fewest, r| if r.len() < fewest.len() { r } else { fewest });
        match roomy {
            Some(r) => r.push(id),
            None => ranks.push(vec![id]),
        }
    }
    let edges = oriented
        .iter()
        .filter(|e| !sideways.contains(*e))
        .cloned()
        .collect();
    Ranked { ranks, edges, flat }
}

/// Each of `joined`'s rank, a rank after the furthest of `members` that points to it by
/// `edges`, then moved, between what points to it and what it points to, to where its arrows,
/// and those to what's `outside` the group, are shortest.
fn rank_by(
    members: &[String],
    joined: &[String],
    edges: &[(String, String)],
    outside: &HashMap<String, Vec<f64>>,
) -> HashMap<String, i64> {
    let mut outgoing: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    let mut incoming: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    for (source, target) in edges {
        if let Some(o) = outgoing.get_mut(source.as_str()) {
            o.push(target.as_str());
        }
        if let Some(i) = incoming.get_mut(target.as_str()) {
            i.push(source.as_str());
        }
    }
    let mut rank: HashMap<String, i64> = members.iter().map(|id| (id.clone(), 0)).collect();
    for id in topological_order(members, &outgoing) {
        let from = rank[id.as_str()];
        for target in &outgoing[id.as_str()] {
            let r = rank.get_mut(*target).expect("a member");
            *r = (*r).max(from + 1);
        }
    }
    for _ in 0..RANK_SWEEPS {
        let last = joined.iter().map(|id| rank[id]).max().unwrap_or(0).max(0);
        let mut moved = false;
        for id in joined {
            let above: Vec<i64> = incoming[id.as_str()].iter().map(|o| rank[*o]).collect();
            let below: Vec<i64> = outgoing[id.as_str()].iter().map(|o| rank[*o]).collect();
            let lowest = above.iter().max().map_or(0, |m| m + 1);
            let highest = below.iter().min().map_or(last, |m| m - 1);
            let mut wanted: Vec<i64> = above
                .iter()
                .map(|r| r + 1)
                .chain(below.iter().map(|r| r - 1))
                .chain(
                    outside
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|f| js_round(f * last as f64) as i64),
                )
                .collect();
            if wanted.is_empty() {
                continue;
            }
            wanted.sort_unstable();
            // Any rank between the two middle ones is as short; the nearest is kept.
            let current = rank[id];
            let (low, high) = (wanted[(wanted.len() - 1) / 2], wanted[wanted.len() / 2]);
            let best = current.max(low).min(high).max(lowest).min(highest);
            if best != current {
                rank.insert(id.clone(), best);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    rank
}

/// `ranks` with a bend in each rank that an edge skips, and the edges as links between
/// neighbouring ranks. Bends start at the end of their rank, until the ranks are ordered.
pub(super) fn with_bends(
    ranks: &[Vec<String>],
    edges: &[(String, String)],
    offset_of: &dyn Fn(&str, &str) -> f64,
) -> Layers {
    let rank_of: HashMap<&str, usize> = ranks
        .iter()
        .enumerate()
        .flat_map(|(r, rank)| rank.iter().map(move |id| (id.as_str(), r)))
        .collect();
    let mut layers = Layers {
        ranks: ranks.to_vec(),
        links: Vec::new(),
        bends: HashSet::new(),
        partner: Vec::new(),
    };
    for (index, (source, target)) in edges.iter().enumerate() {
        let (from, to) = (rank_of[source.as_str()], rank_of[target.as_str()]);
        let mut upper = source.clone();
        for r in from + 1..to {
            let bend = format!("\u{0}bend:{index}:{r}");
            layers.bends.insert(bend.clone());
            layers.ranks[r].push(bend.clone());
            let first = upper == *source;
            layers.links.push(Link {
                upper: upper.clone(),
                lower: bend.clone(),
                weight: if first { PULL_END } else { PULL_BENDS },
                upper_offset: if first {
                    offset_of(source, target)
                } else {
                    0.0
                },
                lower_offset: 0.0,
            });
            upper = bend;
        }
        let first = upper == *source;
        layers.links.push(Link {
            upper,
            lower: target.clone(),
            weight: if first { PULL_ELEMENTS } else { PULL_END },
            upper_offset: if first {
                offset_of(source, target)
            } else {
                0.0
            },
            lower_offset: offset_of(target, source),
        });
    }
    layers
}

/// Orders each rank of `layers` so links cross as little as they can, keeping the order with
/// the fewest crossings, and on a tie the earliest. Elements joined by a sideways arrow move
/// together and stay side by side.
pub(super) fn order_layers(
    layers: &mut Layers,
    members: &[String],
    anchors: &[Anchor],
    breadth: Option<f64>,
) {
    let index: HashMap<&str, usize> = members
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let index_of = |id: &str| index.get(id).copied().unwrap_or(usize::MAX);
    let partner: HashMap<String, String> = layers.partner.iter().cloned().collect();
    let pair_index =
        |id: &str| index_of(id).min(index_of(partner.get(id).map_or(id, String::as_str)));
    let mut above: HashMap<String, Vec<String>> = HashMap::new();
    let mut below: HashMap<String, Vec<String>> = HashMap::new();
    for link in &layers.links {
        below
            .entry(link.upper.clone())
            .or_default()
            .push(link.lower.clone());
        above
            .entry(link.lower.clone())
            .or_default()
            .push(link.upper.clone());
    }
    // Where what's outside is, from 0 at the group's start to 1 at its end.
    let mut outside: HashMap<String, Vec<f64>> = HashMap::new();
    for a in anchors {
        if let (Some(across), Some(breadth)) = (a.across, breadth.filter(|b| *b != 0.0)) {
            outside
                .entry(a.member.clone())
                .or_default()
                .push(across / breadth);
        }
    }
    let ranks = &mut layers.ranks;
    let mut place: HashMap<String, usize> = HashMap::new();
    let remember = |place: &mut HashMap<String, usize>, rank: &[String]| {
        for (i, id) in rank.iter().enumerate() {
            place.insert(id.clone(), i);
        }
    };
    for rank in ranks.iter_mut() {
        rank.sort_by(|a, b| {
            pair_index(a)
                .cmp(&pair_index(b))
                .then(index_of(a).cmp(&index_of(b)))
        });
        remember(&mut place, rank);
    }

    let sort_by =
        |ranks: &mut Vec<Vec<String>>, place: &mut HashMap<String, usize>, r: usize, up: bool| {
            let neighbours = if up { &above } else { &below };
            let size = ranks[r].len() as f64;
            let other = if up {
                r.checked_sub(1).and_then(|o| ranks.get(o))
            } else {
                ranks.get(r + 1)
            }
            .map_or(1.0, |o| o.len() as f64);
            let mut key: HashMap<String, f64> = ranks[r]
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    let at: Vec<f64> = neighbours
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|o| (place[o] as f64 + 0.5) / other)
                        .chain(outside.get(id).into_iter().flatten().copied())
                        .collect();
                    let value = if at.is_empty() {
                        (i as f64 + 0.5) / size
                    } else {
                        at.iter().sum::<f64>() / at.len() as f64
                    };
                    (id.clone(), value)
                })
                .collect();
            // Partners move as one, where the two of them would go.
            let own = key.clone();
            for (id, other) in &partner {
                if let (Some(a), Some(b)) = (own.get(id), own.get(other)) {
                    key.insert(id.clone(), f64::midpoint(*a, *b));
                }
            }
            ranks[r].sort_by(|a, b| {
                key[a]
                    .total_cmp(&key[b])
                    .then(pair_index(a).cmp(&pair_index(b)))
                    .then(index_of(a).cmp(&index_of(b)))
            });
            remember(place, &ranks[r]);
        };

    // How many pairs of links cross between `u`'s and `v`'s, with `u` before `v`.
    let crossings_of = |place: &HashMap<String, usize>, u: &str, v: &str| {
        let mut count = 0usize;
        for neighbours in [&above, &below] {
            for a in neighbours.get(u).into_iter().flatten() {
                for b in neighbours.get(v).into_iter().flatten() {
                    if place[a] > place[b] {
                        count += 1;
                    }
                }
            }
        }
        for a in outside.get(u).into_iter().flatten() {
            for b in outside.get(v).into_iter().flatten() {
                if a > b {
                    count += 1;
                }
            }
        }
        count
    };
    let transpose = |ranks: &mut Vec<Vec<String>>, place: &mut HashMap<String, usize>| {
        let mut improved = true;
        let mut pass = 0;
        while improved && pass < ranks.len() * 4 {
            improved = false;
            for rank in ranks.iter_mut() {
                for i in 0..rank.len().saturating_sub(1) {
                    // Partners swap with each other, but nothing comes between them.
                    let (u, v) = (rank[i].clone(), rank[i + 1].clone());
                    if (partner.contains_key(&u) || partner.contains_key(&v))
                        && partner.get(&u) != Some(&v)
                    {
                        continue;
                    }
                    if crossings_of(place, &v, &u) < crossings_of(place, &u, &v) {
                        rank.swap(i, i + 1);
                        remember(place, rank);
                        improved = true;
                    }
                }
            }
            pass += 1;
        }
    };
    let crossings = |ranks: &Vec<Vec<String>>, place: &HashMap<String, usize>| {
        let mut count = 0;
        for rank in ranks {
            for i in 0..rank.len() {
                for j in i + 1..rank.len() {
                    count += crossings_of(place, &rank[i], &rank[j]);
                }
            }
        }
        count
    };

    transpose(ranks, &mut place);
    let mut best = ranks.clone();
    let mut fewest = crossings(ranks, &place);
    let mut sweep = 0;
    while sweep < ORDER_SWEEPS && fewest > 0 {
        if sweep % 2 == 0 {
            for r in 1..ranks.len() {
                sort_by(ranks, &mut place, r, true);
            }
        } else {
            for r in (0..ranks.len().saturating_sub(1)).rev() {
                sort_by(ranks, &mut place, r, false);
            }
        }
        if sweep == 0 && !ranks.is_empty() {
            // The first rank, which only an upward sweep sorts, by what's outside.
            sort_by(ranks, &mut place, 0, false);
        }
        transpose(ranks, &mut place);
        let count = crossings(ranks, &place);
        if count < fewest {
            fewest = count;
            best = ranks.clone();
        }
        sweep += 1;
    }
    *ranks = best;
}

/// What pulls an element or bend across its rank.
struct Pull {
    id: Option<String>,
    at: f64,
    shift: f64,
    weight: f64,
}

/// Where the middle of each element and bend in `layers` goes across its rank, from the group's
/// start: as near the weighted average of what it's linked to as its rank's order and the gaps
/// in it allow.
pub(super) fn place_across(
    layers: &Layers,
    breadth_of: &dyn Fn(&Layers, &str) -> f64,
    separation_of: &dyn Fn(&Layers, &str, &str) -> f64,
    anchors: &[Anchor],
) -> HashMap<String, f64> {
    let mut pulls: HashMap<String, Vec<Pull>> = HashMap::new();
    for l in &layers.links {
        pulls.entry(l.upper.clone()).or_default().push(Pull {
            id: Some(l.lower.clone()),
            at: 0.0,
            shift: l.lower_offset - l.upper_offset,
            weight: l.weight,
        });
        pulls.entry(l.lower.clone()).or_default().push(Pull {
            id: Some(l.upper.clone()),
            at: 0.0,
            shift: l.upper_offset - l.lower_offset,
            weight: l.weight,
        });
    }
    for a in anchors {
        if let Some(across) = a.across {
            pulls.entry(a.member.clone()).or_default().push(Pull {
                id: None,
                at: across,
                shift: -a.offset,
                weight: PULL_OUTSIDE,
            });
        }
    }
    for (id, other) in &layers.partner {
        pulls.entry(id.clone()).or_default().push(Pull {
            id: Some(other.clone()),
            at: 0.0,
            shift: 0.0,
            weight: PULL_ELEMENTS,
        });
    }
    let gap = |a: &str, b: &str| {
        let kinds = usize::from(layers.bends.contains(a)) + usize::from(layers.bends.contains(b));
        let separation = separation_of(layers, a, b);
        let space = match kinds {
            2 => GRID,
            1 => separation / 2.0,
            _ => separation,
        };
        f64::midpoint(breadth_of(layers, a), breadth_of(layers, b)) + space
    };
    let mut centre: HashMap<String, f64> = HashMap::new();
    for rank in &layers.ranks {
        let mut at = 0.0;
        for (i, id) in rank.iter().enumerate() {
            at += if i > 0 {
                gap(&rank[i - 1], id)
            } else {
                breadth_of(layers, id) / 2.0
            };
            centre.insert(id.clone(), at);
        }
    }
    let count = layers.ranks.len();
    for sweep in 0..PLACEMENT_SWEEPS {
        for step in 0..count {
            let r = if sweep % 2 == 0 {
                step
            } else {
                count - 1 - step
            };
            let rank = &layers.ranks[r];
            let wanted: Vec<(f64, f64)> = rank
                .iter()
                .map(|id| {
                    let by = pulls.get(id).map_or(&[][..], Vec::as_slice);
                    let weight: f64 = by.iter().map(|p| p.weight).sum();
                    if weight == 0.0 {
                        return (centre[id], 0.01);
                    }
                    let total: f64 = by
                        .iter()
                        .map(|p| {
                            let base = p.id.as_ref().map_or(p.at, |o| centre[o]);
                            (base + p.shift) * p.weight
                        })
                        .sum();
                    (total / weight, weight)
                })
                .collect();
            let gaps: Vec<f64> = rank.windows(2).map(|w| gap(&w[0], &w[1])).collect();
            for (id, at) in rank.iter().zip(packed(&wanted, &gaps)) {
                centre.insert(id.clone(), at);
            }
        }
    }
    centre
}

/// Positions in order, each at least its gap after the one before, as near as they can be to
/// where they're wanted, the nearest by weight: a weighted isotonic regression, by pooling
/// adjacent violators.
pub(super) fn packed(wanted: &[(f64, f64)], gaps: &[f64]) -> Vec<f64> {
    let mut offsets = vec![0.0; wanted.len()];
    for i in 1..wanted.len() {
        offsets[i] = offsets[i - 1] + gaps[i - 1];
    }
    // Each block: where it's wanted, its weight, and how many it holds.
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (i, (at, weight)) in wanted.iter().enumerate() {
        blocks.push((at - offsets[i], *weight, 1));
        while blocks.len() > 1 && blocks[blocks.len() - 2].0 > blocks[blocks.len() - 1].0 {
            let last = blocks.pop().expect("two blocks");
            let before = blocks.last_mut().expect("one block");
            let weight = before.1 + last.1;
            *before = (
                (before.0 * before.1 + last.0 * last.1) / weight,
                weight,
                before.2 + last.2,
            );
        }
    }
    blocks
        .iter()
        .flat_map(|(at, _, count)| std::iter::repeat_n(*at, *count))
        .zip(offsets)
        .map(|(at, offset)| at + offset)
        .collect()
}

/// How untidy a layout is: how many arrows, drawn straight between their elements' middles,
/// cross, and twice how many elements they run through, other than those they join or that hold
/// them.
pub(super) fn untidiness(
    placed: &HashMap<String, Rect>,
    by_id: &HashMap<String, &LayoutNode>,
    children_of: &[(Option<String>, Vec<String>)],
    edges: &[LayoutEdge],
) -> f64 {
    let lines: Vec<(&str, &str, Point, Point)> = edges
        .iter()
        .filter_map(|e| {
            let (a, b) = (placed.get(&e.source_id)?, placed.get(&e.target_id)?);
            (!is_within(&e.source_id, &e.target_id, by_id)
                && !is_within(&e.target_id, &e.source_id, by_id))
            .then(|| {
                (
                    e.source_id.as_str(),
                    e.target_id.as_str(),
                    a.center(),
                    b.center(),
                )
            })
        })
        .collect();
    let mut score = 0.0;
    for (i, line) in lines.iter().enumerate() {
        for other in &lines[i + 1..] {
            if segments_cross(line.2, line.3, other.2, other.3) {
                score += 1.0;
            }
        }
    }
    let mut leaves: Vec<&String> = by_id
        .keys()
        .filter(|id| children(children_of, Some(id)).is_empty())
        .collect();
    leaves.sort();
    for (source, target, from, to) in &lines {
        for id in &leaves {
            if id.as_str() != *source
                && id.as_str() != *target
                && let Some(rect) = placed.get(*id)
                && crosses_rect(*from, *to, rect)
            {
                score += 2.0;
            }
        }
    }
    score
}

/// Whether two segments cross away from their ends.
pub(super) fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let denominator = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if denominator == 0.0 {
        return false;
    }
    let t = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / denominator;
    let u = ((c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)) / denominator;
    t > 0.02 && t < 0.98 && u > 0.02 && u < 0.98
}

/// Whether a segment runs through a rectangle, by the Liang–Barsky clip.
pub(super) fn crosses_rect(a: Point, b: Point, rect: &Rect) -> bool {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    for (p, q) in [
        (-dx, a.x - rect.x),
        (dx, rect.right() - a.x),
        (-dy, a.y - rect.y),
        (dy, rect.bottom() - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else if p < 0.0 {
            low = low.max(q / p);
        } else {
            high = high.min(q / p);
        }
    }
    high - low > 0.001
}

/// Numbers from 0 up to 1 that seem random but are the same for the same seed: xorshift32,
/// as the prototype's.
pub(super) struct Seeded(u32);

impl Seeded {
    pub(super) fn new(seed: u32) -> Self {
        let state = seed.wrapping_mul(2_654_435_761);
        Self(if state == 0 { 1 } else { state })
    }

    fn next(&mut self) -> f64 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        f64::from(s) / 4_294_967_296.0
    }
}

/// `items` in an order `random` picks.
pub(super) fn shuffled(items: &[String], random: &mut Seeded) -> Vec<String> {
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = (random.next() * (i + 1) as f64).floor() as usize;
        out.swap(i, j);
    }
    out
}

/// `edges` without loops: each edge that would close one, found by a depth-first search, is
/// turned round. The search starts from members nothing points to, then goes through the rest
/// in the members' order. Edges from an element to itself are left out.
pub(super) fn acyclic(members: &[String], edges: &[(String, String)]) -> Vec<(String, String)> {
    let mut outgoing: HashMap<&str, Vec<&str>> =
        members.iter().map(|id| (id.as_str(), Vec::new())).collect();
    for (source, target) in edges {
        if source != target
            && let Some(o) = outgoing.get_mut(source.as_str())
        {
            o.push(target.as_str());
        }
    }
    #[derive(PartialEq)]
    enum State {
        Visiting,
        Done,
    }
    fn visit<'a>(
        id: &'a str,
        outgoing: &HashMap<&'a str, Vec<&'a str>>,
        state: &mut HashMap<&'a str, State>,
        result: &mut Vec<(String, String)>,
    ) {
        state.insert(id, State::Visiting);
        for target in &outgoing[id] {
            if state.get(target) == Some(&State::Visiting) {
                result.push(((*target).to_owned(), id.to_owned()));
            } else {
                result.push((id.to_owned(), (*target).to_owned()));
                if !state.contains_key(target) {
                    visit(target, outgoing, state, result);
                }
            }
        }
        state.insert(id, State::Done);
    }
    let pointed_to: HashSet<&str> = edges
        .iter()
        .filter(|(s, t)| s != t)
        .map(|(_, t)| t.as_str())
        .collect();
    let mut state: HashMap<&str, State> = HashMap::new();
    let mut result = Vec::new();
    for id in members
        .iter()
        .filter(|m| !pointed_to.contains(m.as_str()))
        .chain(members)
    {
        if !state.contains_key(id.as_str()) {
            visit(id, &outgoing, &mut state, &mut result);
        }
    }
    result
}

/// `members` so each comes after every one that points to it, given there are no loops.
pub(super) fn topological_order<'a>(
    members: &'a [String],
    outgoing: &HashMap<&str, Vec<&str>>,
) -> Vec<&'a String> {
    let mut incoming: HashMap<&str, usize> = members.iter().map(|id| (id.as_str(), 0)).collect();
    for targets in outgoing.values() {
        for target in targets {
            if let Some(n) = incoming.get_mut(*target) {
                *n += 1;
            }
        }
    }
    let mut ready: std::collections::VecDeque<&String> = members
        .iter()
        .filter(|id| incoming[id.as_str()] == 0)
        .collect();
    let mut order = Vec::new();
    while let Some(id) = ready.pop_front() {
        order.push(id);
        for target in &outgoing[id.as_str()] {
            let n = incoming.get_mut(*target).expect("a member");
            *n -= 1;
            if *n == 0
                && let Some(member) = members.iter().find(|m| m.as_str() == *target)
            {
                ready.push_back(member);
            }
        }
    }
    order
}
