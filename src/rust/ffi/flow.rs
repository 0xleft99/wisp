//! Bounded per-formatting-context layout. Borrowed input never outlives the call.
use std::{slice, str};
use taffy::{prelude::*, style::GridTemplateTracks};

#[repr(C)]
pub struct Property {
    name: *const u8,
    name_len: usize,
    value: *const u8,
    value_len: usize,
}
#[repr(C)]
pub struct Node {
    parent: usize,
    display: u32,
    properties: *const Property,
    properties_len: usize,
    words: *const f32,
    words_len: usize,
    space: f32,
    line_height: f32,
    natural_width: f32,
    natural_height: f32,
}
#[repr(C)]
#[derive(Default, Copy, Clone, Debug)]
pub struct BoxRect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

type Tracks = GridTemplateTracks<String, GridTemplateComponent<String>>;
fn tracks(s: &str) -> Option<Tracks> {
    if s.len() > 4096 {
        return None;
    }
    let parsed = s.parse::<Tracks>().ok()?;
    let mut total = 0usize;
    for track in &parsed.tracks {
        total += match track {
            GridTemplateComponent::Single(_) => 1,
            GridTemplateComponent::Repeat(rep) => match rep.count {
                RepetitionCount::Count(n) if n > 0 => n as usize * rep.tracks.len(),
                _ => return None,
            },
        };
        if total > 256 {
            return None;
        }
    }
    Some(parsed)
}
fn placement(s: &str) -> Option<GridPlacement> {
    // Bound implicit grid growth and reject zero line indices.
    for word in s.split_ascii_whitespace() {
        if word != "span" && word != "auto" {
            let n = word.parse::<i32>().ok()?;
            if n == 0 || !(-256..=256).contains(&n) {
                return None;
            }
        }
    }
    s.parse().ok()
}
fn place(s: &str) -> Option<Line<GridPlacement>> {
    let (a, b) = s.split_once('/').unwrap_or((s, "auto"));
    Some(Line {
        start: placement(a.trim())?,
        end: placement(b.trim())?,
    })
}
fn edges<T: Copy + str::FromStr>(value: &str) -> Option<Rect<T>> {
    let mut p = value.split_ascii_whitespace();
    let top = p.next()?.parse().ok()?;
    let right = match p.next() {
        Some(v) => v.parse().ok()?,
        None => top,
    };
    let bottom = match p.next() {
        Some(v) => v.parse().ok()?,
        None => top,
    };
    let left = match p.next() {
        Some(v) => v.parse().ok()?,
        None => right,
    };
    if p.next().is_some() {
        return None;
    }
    Some(Rect {
        top,
        right,
        bottom,
        left,
    })
}
fn factor(s: &str) -> Option<f32> {
    s.parse()
        .ok()
        .filter(|v: &f32| v.is_finite() && (0.0..=100000.0).contains(v))
}
fn flex(style: &mut Style, s: &str) {
    let words: Vec<_> = s.split_ascii_whitespace().collect();
    let (grow, shrink, basis) = match words.as_slice() {
        ["none"] => (0., 0., auto()),
        ["initial"] => (0., 1., auto()),
        ["auto"] => (1., 1., auto()),
        [a] if factor(a).is_some() => (factor(a).unwrap(), 1., percent(0.)),
        [a] => (1., 1., a.parse().unwrap_or_else(|_| auto())),
        [a, b] if factor(b).is_some() => (factor(a).unwrap_or(1.), factor(b).unwrap(), percent(0.)),
        [a, b] => (
            factor(a).unwrap_or(1.),
            1.,
            b.parse().unwrap_or_else(|_| auto()),
        ),
        [a, b, c] => (
            factor(a).unwrap_or(1.),
            factor(b).unwrap_or(1.),
            c.parse().unwrap_or_else(|_| auto()),
        ),
        _ => return,
    };
    style.flex_grow = grow;
    style.flex_shrink = shrink;
    style.flex_basis = basis;
}
#[derive(Default)]
struct Measure<'a> {
    words: &'a [f32],
    space: f32,
    line: f32,
    nowrap: bool,
    split: bool,
    natural: Size<f32>,
}
impl Measure<'_> {
    fn size(&self, known: Size<Option<f32>>, available: Size<AvailableSpace>) -> Size<f32> {
        let max = if self.nowrap {
            f32::INFINITY
        } else {
            known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                AvailableSpace::MinContent => {
                    if self.split {
                        1.0
                    } else {
                        self.words.iter().copied().fold(0.0, f32::max)
                    }
                }
                AvailableSpace::MaxContent => f32::INFINITY,
            })
        };
        let mut x = 0f32;
        let mut widest = 0f32;
        let mut rows = if self.words.is_empty() { 0. } else { 1. };
        for &word in self.words {
            if word < 0.0 || x > 0.0 && x + self.space + word > max {
                widest = widest.max(x);
                x = 0.0;
                rows += 1.;
                if word < 0.0 {
                    continue;
                }
            }
            if x > 0.0 {
                x += self.space
            }
            x += word;
            if self.split && max >= 1. && x > max {
                let wrapped = (x / max).ceil() - 1.;
                rows += wrapped;
                x -= max * wrapped;
                widest = widest.max(max);
            }
        }
        Size {
            width: known.width.unwrap_or(widest.max(x).max(self.natural.width)),
            height: known
                .height
                .unwrap_or((rows * self.line).max(self.natural.height)),
        }
    }
}

fn property(s: &mut Style, m: &mut Measure<'_>, key: &str, v: &str) {
    macro_rules! read {
        ($dest:expr) => {
            if let Ok(value) = v.parse() {
                $dest = value;
            }
        };
    }
    match key {
        "width" => read!(s.size.width),
        "height" => read!(s.size.height),
        "min-width" => read!(s.min_size.width),
        "min-height" => read!(s.min_size.height),
        "max-width" => read!(s.max_size.width),
        "max-height" => read!(s.max_size.height),
        "flex-direction" => {
            s.flex_direction = match v {
                "column" => FlexDirection::Column,
                "column-reverse" => FlexDirection::ColumnReverse,
                "row-reverse" => FlexDirection::RowReverse,
                _ => FlexDirection::Row,
            }
        }
        "flex-wrap" => read!(s.flex_wrap),
        "flex" => flex(s, v),
        "flex-grow" => {
            if let Some(n) = factor(v) {
                s.flex_grow = n
            }
        }
        "flex-shrink" => {
            if let Some(n) = factor(v) {
                s.flex_shrink = n
            }
        }
        "flex-basis" => read!(s.flex_basis),
        "align-items" => read!(s.align_items),
        "align-self" => s.align_self = v.parse().ok(),
        "align-content" => read!(s.align_content),
        "justify-content" => read!(s.justify_content),
        "justify-self" => s.justify_self = v.parse().ok(),
        "justify-items" => read!(s.justify_items),
        "gap" => {
            let (row, col) = v.split_once(' ').unwrap_or((v, v));
            if let (Ok(height), Ok(width)) = (row.parse(), col.trim().parse()) {
                s.gap = Size { width, height };
            }
        }
        "row-gap" => read!(s.gap.height),
        "column-gap" => read!(s.gap.width),
        "grid-template-columns" => {
            if let Some(t) = tracks(v) {
                s.grid_template_columns = t.tracks;
                s.grid_template_column_names = t.line_names;
            }
        }
        "grid-template-rows" => {
            if let Some(t) = tracks(v) {
                s.grid_template_rows = t.tracks;
                s.grid_template_row_names = t.line_names;
            }
        }
        "grid-auto-flow" => read!(s.grid_auto_flow),
        "grid-column" => {
            if let Some(line) = place(v) {
                s.grid_column = line
            }
        }
        "grid-row" => {
            if let Some(line) = place(v) {
                s.grid_row = line
            }
        }
        "grid-column-start" => {
            if let Some(p) = placement(v) {
                s.grid_column.start = p
            }
        }
        "grid-column-end" => {
            if let Some(p) = placement(v) {
                s.grid_column.end = p
            }
        }
        "grid-row-start" => {
            if let Some(p) = placement(v) {
                s.grid_row.start = p
            }
        }
        "grid-row-end" => {
            if let Some(p) = placement(v) {
                s.grid_row.end = p
            }
        }
        "margin" => {
            if let Some(r) = edges(v) {
                s.margin = r
            }
        }
        "padding" => {
            if let Some(r) = edges(v) {
                s.padding = r
            }
        }
        "margin-left" => read!(s.margin.left),
        "margin-right" => read!(s.margin.right),
        "margin-top" => read!(s.margin.top),
        "margin-bottom" => read!(s.margin.bottom),
        "border-left-width" => read!(s.border.left),
        "border-right-width" => read!(s.border.right),
        "border-top-width" => read!(s.border.top),
        "border-bottom-width" => read!(s.border.bottom),
        "padding-left" => read!(s.padding.left),
        "padding-right" => read!(s.padding.right),
        "padding-top" => read!(s.padding.top),
        "padding-bottom" => read!(s.padding.bottom),
        "box-sizing" => {
            s.box_sizing = if v == "border-box" {
                BoxSizing::BorderBox
            } else {
                BoxSizing::ContentBox
            }
        }
        "white-space" => m.nowrap = matches!(v, "nowrap" | "pre"),
        "word-break" | "overflow-wrap" => {
            m.split = matches!(v, "anywhere" | "break-all" | "break-word")
        }
        "line-height" => {
            if let Some(n) = factor(v.trim_end_matches("px")) {
                m.line = if v.ends_with("px") {
                    n
                } else {
                    n * m.line / 1.2
                }
            }
        }
        "position" => {
            if v == "absolute" {
                s.position = Position::Absolute
            }
        }
        "top" => read!(s.inset.top),
        "left" => read!(s.inset.left),
        "right" => read!(s.inset.right),
        "bottom" => read!(s.inset.bottom),
        _ => {}
    }
}
unsafe fn compute(nodes: &[Node], out: &mut [BoxRect], width: f32, height: f32) -> Option<()> {
    let mut tree: TaffyTree<Measure<'_>> = TaffyTree::with_capacity(nodes.len());
    tree.disable_rounding();
    let mut ids = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        if n.properties_len > 80 || n.words_len > 65536 || (i > 0 && n.parent >= i) {
            return None;
        }
        let mut s = Style {
            display: match n.display {
                1 => Display::Flex,
                2 => Display::Grid,
                _ => Display::Block,
            },
            box_sizing: BoxSizing::ContentBox,
            ..Default::default()
        };
        let mut m = Measure {
            words: if n.words_len == 0 {
                &[]
            } else {
                slice::from_raw_parts(n.words, n.words_len)
            },
            space: n.space,
            line: n.line_height,
            natural: Size {
                width: n.natural_width,
                height: n.natural_height,
            },
            ..Default::default()
        };
        let props = if n.properties_len == 0 {
            &[]
        } else {
            slice::from_raw_parts(n.properties, n.properties_len)
        };
        let mut positioned = false;
        for p in props {
            if p.value_len > 4096 {
                continue;
            }
            let key = str::from_utf8(slice::from_raw_parts(p.name, p.name_len)).ok()?;
            let value = str::from_utf8(slice::from_raw_parts(p.value, p.value_len))
                .ok()?
                .trim();
            if key == "position" && value != "static" {
                positioned = true;
            }
            property(&mut s, &mut m, key, value)
        }
        if !positioned {
            s.inset = Rect::auto();
        }
        let id = tree.new_leaf_with_context(s, m).ok()?;
        if i > 0 {
            tree.add_child(ids[n.parent], id).ok()?;
        }
        ids.push(id);
    }
    tree.compute_layout_with_measure(
        ids[0],
        Size {
            width: length(width),
            height: length(height),
        },
        |inputs, _, context, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.,
                |known, space| {
                    context
                        .as_ref()
                        .map_or(Size::ZERO, |m| m.size(known, space))
                },
            )
        },
    )
    .ok()?;
    for (i, id) in ids.into_iter().enumerate() {
        let rect = tree.layout(id).ok()?;
        let parent = if i == 0 {
            BoxRect::default()
        } else {
            out[nodes[i].parent]
        };
        out[i] = BoxRect {
            x: parent.x + rect.location.x,
            y: parent.y + rect.location.y,
            width: rect.size.width,
            height: rect.size.height,
        };
        if ![out[i].x, out[i].y, out[i].width, out[i].height]
            .iter()
            .all(|x| x.is_finite())
        {
            return None;
        }
    }
    Some(())
}

/// The Zig owner supplies disjoint spans of count nodes and output rectangles.
#[no_mangle]
pub unsafe extern "C" fn lp_flow_layout(
    input: *const Node,
    count: usize,
    width: f32,
    height: f32,
    out: *mut BoxRect,
) -> bool {
    if input.is_null()
        || out.is_null()
        || !(1..=8192).contains(&count)
        || !width.is_finite()
        || !height.is_finite()
    {
        return false;
    }
    compute(
        slice::from_raw_parts(input, count),
        slice::from_raw_parts_mut(out, count),
        width,
        height,
    )
    .is_some()
}
