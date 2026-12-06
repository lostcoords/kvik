//! The element tree of `kvik:tui`: at each frame the JavaScript gives a tree of `column`, `row`, `text`, `box`,
//! `spacer`, `layers`, `image`, and the elements that draw themselves, and Rust lays it out and draws it in one call.
//! A `paint`, a `list`, an `input`, and a `textarea` draw themselves: Rust calls the JavaScript with each one and its
//! rect, in the order of the tree.

use std::rc::Rc;
use std::sync::Arc;

use kvik_core::engine::{Array, Ctx, Function, IntoJs, Object, Str, Type, Value};
use kvik_term::{Screen, Style, graphemes};

use super::Frames;
use super::style::Patch;
use crate::display::Display;

/// A size on one axis: cells, or a percent of the length of the parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Cells(u16),
    Percent(u16),
}

/// The size of an element: its width and height, else its content, and its share of the cells that are left.
#[derive(Debug, Clone, Copy, Default)]
struct Sizing {
    width: Option<Dimension>,
    height: Option<Dimension>,
    grow: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

/// Where a layer sits on each axis of its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Vertical,
    Horizontal,
}

/// The characters of a border: the corners top left, top right, bottom left, bottom right, then the lines.
type Border = [&'static str; 6];

#[derive(Debug)]
enum Node {
    Text {
        content: String,
        wrap: bool,
        scroll: usize,
        align: Align,
        style: Style,
        sizing: Sizing,
    },
    Stack {
        axis: Axis,
        children: Vec<Node>,
        gap: u16,
        padding: u16,
        sizing: Sizing,
    },
    Frame {
        child: Box<Node>,
        title: Option<String>,
        border: Option<Border>,
        padding: u16,
        style: Style,
        title_style: Style,
        sizing: Sizing,
    },
    Spacer {
        sizing: Sizing,
    },
    /// Children on top of each other: the first fills the area, and each later one takes its own size, sits where
    /// `place` says, and covers what is below it.
    Layers {
        children: Vec<Node>,
        place: Place,
        sizing: Sizing,
    },
    /// An element that the JavaScript draws: a paint element, a list, an input, or a text area. `index` is its place in
    /// the elements of the reader, and `rows` the rows of its content.
    Paint {
        index: usize,
        rows: Rows,
        sizing: Sizing,
    },
    /// An image of the terminal: its id, or `None` after a close, its size in pixels, and the pixels of a cell.
    Picture {
        id: Option<u32>,
        pixels: (u32, u32),
        cell: (u32, u32),
        sizing: Sizing,
    },
}

/// The rows of the content of an element that the JavaScript draws: a count, or the rows of a text that wraps at the
/// width.
#[derive(Debug)]
enum Rows {
    Count(usize),
    Wrap(String),
}

/// The draws of a tree in the order of the tree, so a later layer covers an earlier one. An element of the JavaScript
/// and an image wait until the draw: the JavaScript draws on the grid itself, and an image takes the grid itself.
#[derive(Default)]
struct Recorder {
    ops: Vec<Op>,
}

impl Recorder {
    /// As `Screen::text`.
    fn text(&mut self, column: i32, row: i32, text: &str, style: Style, clip: std::ops::Range<u16>) {
        self.ops.push(Op::Write {
            column,
            row,
            text: text.to_owned(),
            style,
            clip,
        });
    }

    /// As `Screen::fill`.
    fn fill(&mut self, column: u16, row: u16, width: u16, height: u16, style: Style) {
        self.ops.push(Op::Fill(
            Area {
                column,
                row,
                width,
                height,
            },
            style,
        ));
    }

    /// Write `op` on `screen` when it is a text or a fill.
    fn apply(op: Op, screen: &mut Screen) {
        match op {
            Op::Write {
                column,
                row,
                text,
                style,
                clip,
            } => {
                screen.text(column, row, &text, style, clip);
            }
            Op::Fill(area, style) => screen.fill(area.column, area.row, area.width, area.height, style),
            Op::Image(..) | Op::Paint(..) => {}
        }
    }
}

/// A draw on the grid: text from `column` in row `row`, cut to the columns of `clip`; a fill; an image; or the element
/// `index` of the JavaScript in its rect.
enum Op {
    Write {
        column: i32,
        row: i32,
        text: String,
        style: Style,
        clip: std::ops::Range<u16>,
    },
    Fill(Area, Style),
    Image(u32, Area),
    Paint(usize, Area),
}

/// A rect of cells on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Area {
    pub(super) column: u16,
    pub(super) row: u16,
    pub(super) width: u16,
    pub(super) height: u16,
}

/// Reads the element tree of one call.
struct Reader<'js> {
    ctx: Ctx<'js>,
    /// The terminal draws 24-bit color.
    truecolor: bool,
    /// The elements that the JavaScript draws, in the order of the tree.
    painted: Vec<Value<'js>>,
    /// The pixels of a cell: width, then height.
    cell: (u32, u32),
}

impl<'js> Reader<'js> {
    /// The cell style of `style`, with `over` on top.
    fn style(&self, style: &Value<'js>, over: &Value<'js>) -> kvik_core::engine::Result<Style> {
        let mut patch = Patch::default();
        patch.add(self.ctx, style)?;
        patch.add(self.ctx, over)?;
        Ok(patch.style(self.truecolor))
    }

    /// Keep `object`, an element that the JavaScript draws, with `rows` of content.
    fn paint(&mut self, object: Object<'js>, rows: Rows, sizing: Sizing) -> Node {
        self.painted.push(object.into_value());
        Node::Paint {
            index: self.painted.len() - 1,
            rows,
            sizing,
        }
    }

    /// Read the element `value`. Each element that the JavaScript draws goes to `painted`.
    #[expect(clippy::too_many_lines, reason = "the element variants are read together")]
    fn node(&mut self, value: Value<'js>) -> kvik_core::engine::Result<Node> {
        let object: Object<'js> =
            Object::from_value(value).ok_or_else(|| self.ctx.throw_type_error("expected an object"))?;
        let sizing = Sizing {
            width: dimension(object.get("width")?),
            height: dimension(object.get("height")?),
            grow: cells(object.get("grow")?).unwrap_or(0),
        };
        let kind: String = object.get("kind")?;
        let ctx = self.ctx;
        let none = || ctx.undefined();
        Ok(match kind.as_str() {
            "text" => Node::Text {
                content: object.get("content")?,
                wrap: object.get::<Option<bool>>("wrap")?.unwrap_or(true),
                scroll: usize::from(cells(object.get("scroll")?).unwrap_or(0)),
                align: match object.get::<Option<String>>("align")?.as_deref() {
                    Some("center") => Align::Center,
                    Some("right") => Align::Right,
                    _ => Align::Left,
                },
                style: self.style(&object.get("style")?, &none())?,
                sizing,
            },
            "column" | "row" => {
                let children: Array<'js> = object.get("children")?;
                let children = (0..children.len())
                    .map(|index| children.get(index))
                    .collect::<Result<Vec<_>, _>>()?;
                Node::Stack {
                    axis: if kind == "column" {
                        Axis::Vertical
                    } else {
                        Axis::Horizontal
                    },
                    children: children
                        .into_iter()
                        .map(|child| self.node(child))
                        .collect::<kvik_core::engine::Result<_>>()?,
                    gap: cells(object.get("gap")?).unwrap_or(0),
                    padding: cells(object.get("padding")?).unwrap_or(0),
                    sizing,
                }
            }
            "spacer" => Node::Spacer { sizing },
            "layers" => {
                let children: Array<'js> = object.get("children")?;
                let children = (0..children.len())
                    .map(|index| children.get(index))
                    .collect::<Result<Vec<_>, _>>()?;
                Node::Layers {
                    children: children
                        .into_iter()
                        .map(|child| self.node(child))
                        .collect::<kvik_core::engine::Result<_>>()?,
                    place: match object.get::<Option<String>>("align")?.as_deref() {
                        Some("start") => Place::Start,
                        Some("end") => Place::End,
                        _ => Place::Center,
                    },
                    sizing,
                }
            }
            "input" => self.paint(object, Rows::Count(1), sizing),
            "textarea" => {
                let state: Object<'js> = object.get("state")?;
                self.paint(object, Rows::Wrap(state.get("value")?), sizing)
            }
            "list" => {
                let items: Array<'js> = object.get("items")?;
                let length = usize::try_from(items.len()).unwrap_or(usize::MAX);
                self.paint(object, Rows::Count(length), sizing)
            }
            "image" => {
                let image: Object<'js> = object.get("image")?;
                let side =
                    |name: &str| -> kvik_core::engine::Result<u32> { Ok(cells(image.get(name)?).map_or(0, u32::from)) };
                Node::Picture {
                    id: position(image.get("id")?).and_then(|id| u32::try_from(id).ok()),
                    pixels: (side("width")?, side("height")?),
                    cell: self.cell,
                    sizing,
                }
            }
            "paint" => self.paint(object, Rows::Count(0), sizing),
            "box" => {
                let style: Value<'js> = object.get("style")?;
                Node::Frame {
                    child: Box::new(self.node(object.get("child")?)?),
                    title: object.get("title")?,
                    border: if object.get::<Option<bool>>("border")?.unwrap_or(true) {
                        Some(border(object.get::<Option<String>>("borderStyle")?.as_deref()))
                    } else {
                        None
                    },
                    padding: cells(object.get("padding")?).unwrap_or(0),
                    title_style: self.style(&style, &object.get("titleStyle")?)?,
                    style: self.style(&style, &none())?,
                    sizing,
                }
            }
            _ => {
                return Err(self.ctx.throw_type_error(&format!("unknown element kind {kind:?}")));
            }
        })
    }
}

fn border(style: Option<&str>) -> Border {
    match style {
        Some("rounded") => ["╭", "╮", "╰", "╯", "─", "│"],
        Some("double") => ["╔", "╗", "╚", "╝", "═", "║"],
        Some("heavy") => ["┏", "┓", "┗", "┛", "━", "┃"],
        _ => ["┌", "┐", "└", "┘", "─", "│"],
    }
}

fn text_of(value: &Value<'_>) -> Option<String> {
    if value.type_of() == Type::String {
        Str::of(value).ok().map(|text| text.to_string_lossy().into_owned())
    } else {
        None
    }
}

/// A size from a JavaScript number of cells, or a text such as `"50%"`.
fn dimension(value: Option<Value<'_>>) -> Option<Dimension> {
    let value = value?;
    if let Some(number) = value.as_number() {
        return cells(Some(number)).map(Dimension::Cells);
    }
    let text = text_of(&value)?;
    let percent: f64 = text.strip_suffix('%')?.trim().parse().ok()?;
    cells(Some(percent)).map(Dimension::Percent)
}

/// A count of cells from a JavaScript number.
fn cells(value: Option<f64>) -> Option<u16> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is finite, from 0, and cut to u16"
    )]
    value
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.min(f64::from(u16::MAX)) as u16)
}

/// An index from a JavaScript number, such as an item or a UTF-16 offset: `None` below 0, and cut to `usize`.
fn position(value: Option<f64>) -> Option<usize> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is from 0, and the cast saturates"
    )]
    value.filter(|value| *value >= 0.0).map(|value| value as usize)
}

/// The rows of `text` at `width` cells: a line end ends a row, and a row breaks after its last space that fits, else
/// before the grapheme that does not fit.
fn wrap_rows(text: &str, width: u16) -> Vec<&str> {
    let width = usize::from(width.max(1));
    let mut rows = Vec::new();
    let (mut start, mut cells, mut space) = (0, 0, None::<(usize, usize)>);
    let mut offset = 0;
    for (grapheme, grapheme_cells) in graphemes(text) {
        let next = offset + grapheme.len();
        if grapheme == "\n" {
            rows.push(&text[start..offset]);
            (start, cells, space) = (next, 0, None);
        } else {
            if cells + grapheme_cells > width && offset > start {
                if let Some((space_at, space_cells)) = space {
                    rows.push(&text[start..space_at]);
                    start = space_at + 1;
                    cells -= space_cells + 1;
                } else {
                    rows.push(&text[start..offset]);
                    start = offset;
                    cells = 0;
                }
                space = None;
            }
            if grapheme == " " {
                space = Some((offset, cells));
            }
            cells += grapheme_cells;
        }
        offset = next;
    }
    rows.push(&text[start..]);
    rows
}

fn measure(text: &str) -> u16 {
    u16::try_from(graphemes(text).map(|(_, cells)| cells).sum::<usize>()).unwrap_or(u16::MAX)
}

/// `text` cut to `width` cells, with `…` at the end of a cut text.
fn truncate(text: &str, width: u16) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    let mut cut = String::new();
    let mut cells = 0;
    for (grapheme, grapheme_cells) in graphemes(text) {
        if cells + grapheme_cells + 1 > usize::from(width) {
            break;
        }
        cut.push_str(grapheme);
        cells += grapheme_cells;
    }
    if width > 0 {
        cut.push('…');
    }
    cut
}

fn count(length: usize) -> u16 {
    u16::try_from(length).unwrap_or(u16::MAX)
}

impl Node {
    fn sizing(&self) -> Sizing {
        match self {
            Self::Text { sizing, .. }
            | Self::Stack { sizing, .. }
            | Self::Frame { sizing, .. }
            | Self::Spacer { sizing }
            | Self::Layers { sizing, .. }
            | Self::Paint { sizing, .. }
            | Self::Picture { sizing, .. } => *sizing,
        }
    }

    /// The cells of the content on `axis`, when the other axis has `cross` cells.
    fn content(&self, axis: Axis, cross: u16) -> u16 {
        match self {
            Self::Text { content, wrap, .. } => match axis {
                Axis::Vertical if *wrap => count(wrap_rows(content, cross).len()),
                Axis::Vertical => count(content.split('\n').count()),
                Axis::Horizontal => content.split('\n').map(measure).max().unwrap_or(0),
            },
            Self::Stack {
                axis: own,
                children,
                gap,
                padding,
                ..
            } => {
                let inner = cross.saturating_sub(2 * padding);
                let sizes = children
                    .iter()
                    .map(|child| child.size(axis, child.across(axis, inner), 0));
                let content = if *own == axis {
                    let gaps = gap.saturating_mul(count(children.len().saturating_sub(1)));
                    sizes.fold(gaps, u16::saturating_add)
                } else {
                    sizes.max().unwrap_or(0)
                };
                content.saturating_add(2 * padding)
            }
            Self::Frame {
                child, border, padding, ..
            } => {
                let edge = 2 * (u16::from(border.is_some()) + padding);
                let inner = cross.saturating_sub(edge);
                child.size(axis, child.across(axis, inner), 0).saturating_add(edge)
            }
            Self::Spacer { .. } => 0,
            Self::Layers { children, .. } => children
                .iter()
                .map(|child| child.size(axis, child.across(axis, cross), 0))
                .max()
                .unwrap_or(0),
            Self::Paint { rows, .. } => match (axis, rows) {
                (Axis::Horizontal, _) => 0,
                (Axis::Vertical, Rows::Count(rows)) => count(*rows),
                (Axis::Vertical, Rows::Wrap(text)) => {
                    count(super::wrap(text, Some(usize::from(cross.max(1))), 0).len() / 3)
                }
            },
            Self::Picture {
                pixels: (width, height),
                cell: (cell_width, cell_height),
                ..
            } => {
                if *width == 0 || *height == 0 {
                    return 0;
                }
                let (along, across, other) = match axis {
                    Axis::Vertical => (cell_width * height, width * cell_height, u32::from(cross)),
                    Axis::Horizontal => (cell_height * width, height * cell_width, u32::from(cross)),
                };
                count(usize::try_from((other * along).div_ceil(across).max(1)).unwrap_or(usize::MAX))
            }
        }
    }

    /// The cells on `axis`: the width or the height, else the content. A percent is of `length`, the cells of the
    /// parent on `axis`.
    fn size(&self, axis: Axis, cross: u16, length: u16) -> u16 {
        let sizing = self.sizing();
        let fixed = if axis == Axis::Vertical {
            sizing.height
        } else {
            sizing.width
        };
        match fixed {
            Some(Dimension::Cells(cells)) => cells,
            Some(Dimension::Percent(percent)) => count(usize::from(length) * usize::from(percent) / 100),
            None => self.content(axis, cross),
        }
    }

    /// The cells on the axis across `axis`: the width or the height on that axis, cut to `cross`, else `cross`, as a
    /// child with no size fills its parent on that axis.
    fn across(&self, axis: Axis, cross: u16) -> u16 {
        let sizing = self.sizing();
        let fixed = if axis == Axis::Vertical {
            sizing.width
        } else {
            sizing.height
        };
        match fixed {
            Some(Dimension::Cells(cells)) => cells.min(cross),
            Some(Dimension::Percent(percent)) => count(usize::from(cross) * usize::from(percent) / 100),
            None => cross,
        }
    }

    /// The rect of a later layer in `area`: its width, else the width of `area`; its height, else the rows of its content
    /// when it has a width, else the height of `area`; placed by `place`.
    fn layer(&self, area: Area, place: Place) -> Area {
        let sizing = self.sizing();
        let width = self.across(Axis::Vertical, area.width);
        let height = match sizing.height {
            Some(_) => self.across(Axis::Horizontal, area.height),
            None if sizing.width.is_some() => self.content(Axis::Vertical, width).min(area.height),
            None => area.height,
        };
        let offset = |room: u16| match place {
            Place::Start => 0,
            Place::Center => room / 2,
            Place::End => room,
        };
        Area {
            column: area.column + offset(area.width - width),
            row: area.row + offset(area.height - height),
            width,
            height,
        }
    }

    /// Draw the element in `area` on `screen`.
    fn draw(&self, screen: &mut Recorder, area: Area) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        match self {
            Self::Text {
                content,
                wrap,
                scroll,
                align,
                style,
                ..
            } => draw_text(screen, area, content, *wrap, *scroll, *align, *style),
            Self::Stack {
                axis,
                children,
                gap,
                padding,
                ..
            } => draw_stack(screen, area, *axis, children, *gap, *padding),
            Self::Frame {
                child,
                title,
                border,
                padding,
                style,
                title_style,
                ..
            } => {
                draw_frame(screen, area, title.as_deref(), border.as_ref(), *style, *title_style);
                let edge = u16::from(border.is_some()) + padding;
                let (width, height) = (
                    area.width.saturating_sub(2 * edge),
                    area.height.saturating_sub(2 * edge),
                );
                let inner = Area {
                    column: area.column + edge,
                    row: area.row + edge,
                    width: child.across(Axis::Vertical, width),
                    height: child.across(Axis::Horizontal, height),
                };
                child.draw(screen, inner);
            }
            Self::Spacer { .. } => {}
            Self::Layers { children, place, .. } => {
                for (layer, child) in children.iter().enumerate() {
                    let part = if layer == 0 { area } else { child.layer(area, *place) };
                    if layer > 0 {
                        screen.fill(part.column, part.row, part.width, part.height, Style::default());
                    }
                    child.draw(screen, part);
                }
            }
            Self::Paint { index, .. } => screen.ops.push(Op::Paint(*index, area)),
            Self::Picture { id, .. } => {
                if let Some(id) = id {
                    screen.ops.push(Op::Image(*id, area));
                }
            }
        }
    }
}

fn draw_text(screen: &mut Recorder, area: Area, content: &str, wrap: bool, scroll: usize, align: Align, style: Style) {
    let rows: Vec<&str> = if wrap {
        wrap_rows(content, area.width)
    } else {
        content.split('\n').collect()
    };
    let clip = area.column..area.column.saturating_add(area.width);
    for (row, text) in rows.iter().skip(scroll).take(usize::from(area.height)).enumerate() {
        let room = area.width.saturating_sub(measure(text));
        let indent = match align {
            Align::Left => 0,
            Align::Center => room / 2,
            Align::Right => room,
        };
        let row = i32::from(area.row) + i32::from(count(row));
        screen.text(i32::from(area.column + indent), row, text, style, clip.clone());
    }
}

fn draw_stack(screen: &mut Recorder, area: Area, axis: Axis, children: &[Node], gap: u16, padding: u16) {
    let inner = Area {
        column: area.column + padding,
        row: area.row + padding,
        width: area.width.saturating_sub(2 * padding),
        height: area.height.saturating_sub(2 * padding),
    };
    let (length, cross) = match axis {
        Axis::Vertical => (inner.height, inner.width),
        Axis::Horizontal => (inner.width, inner.height),
    };
    let gaps = gap.saturating_mul(count(children.len().saturating_sub(1)));
    let mut sizes: Vec<u16> = children
        .iter()
        .map(|child| {
            if child.sizing().grow > 0 {
                0
            } else {
                child.size(axis, child.across(axis, cross), length)
            }
        })
        .collect();
    let used = sizes.iter().fold(gaps, |sum, size| sum.saturating_add(*size));
    let weights: u32 = children.iter().map(|child| u32::from(child.sizing().grow)).sum();
    if weights > 0 && used < length {
        let left = u32::from(length - used);
        let mut rest = left;
        for (size, child) in sizes.iter_mut().zip(children) {
            let grow = u32::from(child.sizing().grow);
            if grow > 0 {
                let share = left * grow / weights;
                *size = u16::try_from(share).unwrap_or(u16::MAX);
                rest -= share;
            }
        }
        if let Some((size, _)) = sizes
            .iter_mut()
            .zip(children)
            .find(|(_, child)| child.sizing().grow > 0)
        {
            *size += u16::try_from(rest).unwrap_or(0);
        }
    }
    let (mut at, end) = match axis {
        Axis::Vertical => (inner.row, inner.row.saturating_add(inner.height)),
        Axis::Horizontal => (inner.column, inner.column.saturating_add(inner.width)),
    };
    for (child, size) in children.iter().zip(sizes) {
        let size = size.min(end.saturating_sub(at));
        let across = child.across(axis, cross);
        let part = match axis {
            Axis::Vertical => Area {
                row: at,
                height: size,
                width: across,
                ..inner
            },
            Axis::Horizontal => Area {
                column: at,
                width: size,
                height: across,
                ..inner
            },
        };
        child.draw(screen, part);
        at = at.saturating_add(size).saturating_add(gap);
        if at >= end {
            break;
        }
    }
}

/// Draw the fill, the border, and the title of a box.
fn draw_frame(
    screen: &mut Recorder,
    area: Area,
    title: Option<&str>,
    border: Option<&Border>,
    style: Style,
    title_style: Style,
) {
    let clip = area.column..area.column.saturating_add(area.width);
    if style != Style::default() {
        screen.fill(area.column, area.row, area.width, area.height, style);
    }
    if let Some([top_left, top_right, bottom_left, bottom_right, line, side]) = border
        && area.width >= 2
        && area.height >= 2
    {
        let across = line.repeat(usize::from(area.width - 2));
        let (top, bottom) = (i32::from(area.row), i32::from(area.row + area.height - 1));
        let column = i32::from(area.column);
        screen.text(
            column,
            top,
            &format!("{top_left}{across}{top_right}"),
            style,
            clip.clone(),
        );
        screen.text(
            column,
            bottom,
            &format!("{bottom_left}{across}{bottom_right}"),
            style,
            clip.clone(),
        );
        for row in area.row + 1..area.row + area.height - 1 {
            screen.text(column, i32::from(row), side, style, clip.clone());
            screen.text(
                i32::from(area.column + area.width - 1),
                i32::from(row),
                side,
                style,
                clip.clone(),
            );
        }
    }
    if let Some(title) = title {
        let edge = u16::from(border.is_some());
        let text = truncate(title, area.width.saturating_sub(2 * edge));
        screen.text(
            i32::from(area.column + edge),
            i32::from(area.row),
            &text,
            title_style,
            clip,
        );
    }
}

/// Read the element `tree`, then lay it out in `area` of the grid of `display` and draw it. Calls `paint` with each
/// element that the JavaScript draws and its rect, in the order of the tree, so a later layer covers it.
fn draw<'js>(
    ctx: Ctx<'js>,
    display: &Arc<Display>,
    tree: Value<'js>,
    area: Area,
    paint: &Function<'js>,
) -> kvik_core::engine::Result<()> {
    let cell = display.frame().cell_pixels.map_or((1, 2), |pixels| {
        (u32::from(pixels.width.max(1)), u32::from(pixels.height.max(1)))
    });
    let mut reader = Reader {
        ctx,
        truecolor: display.truecolor,
        painted: Vec::new(),
        cell,
    };
    let tree = reader.node(tree)?;
    let mut recorder = Recorder::default();
    tree.draw(&mut recorder, area);
    let mut ops = recorder.ops.into_iter().peekable();
    while ops.peek().is_some() {
        {
            let mut frame = display.frame();
            while let Some(op) = ops.next_if(|op| matches!(op, Op::Write { .. } | Op::Fill(..))) {
                Recorder::apply(op, &mut frame.screen);
            }
        }
        match ops.next() {
            Some(Op::Image(id, part)) => {
                let (column, row) = (f64::from(part.column), f64::from(part.row));
                let clip = [
                    column,
                    row,
                    f64::from(part.column + part.width),
                    f64::from(part.row + part.height),
                ];
                if let Some(image) =
                    super::image::Area::of(column, row, f64::from(part.width), f64::from(part.height), &clip)
                {
                    super::image::draw(display, id, &image);
                }
            }
            Some(Op::Paint(index, part)) => {
                let element = reader.painted.get(index).cloned().unwrap_or_else(|| ctx.undefined());
                let rect = [part.column, part.row, part.width, part.height].map(|side| u32::from(side).into_js(ctx));
                let [column, row, width, height] = rect;
                paint.call(&[element, column?, row?, width?, height?])?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Add `termDrawTree` to `object`, the export object of the native module.
pub(super) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termDrawTree",
        Function::new(ctx, "termDrawTree", 6, move |ctx, args| {
            let display = held.display(ctx)?;
            let area = Area {
                column: super::cell(args.get(1)?).unwrap_or(0),
                row: super::cell(args.get(2)?).unwrap_or(0),
                width: super::cell(args.get(3)?).unwrap_or(0),
                height: super::cell(args.get(4)?).unwrap_or(0),
            };
            draw(ctx, &display, args.get(0)?, area, &args.get(5)?)?;
            Ok(ctx.undefined())
        })?,
    )
}

#[cfg(test)]
mod tests {
    use kvik_term::Size;

    use super::*;

    fn text(content: &str, sizing: Sizing) -> Node {
        Node::Text {
            content: content.to_owned(),
            wrap: true,
            scroll: 0,
            align: Align::Left,
            style: Style::default(),
            sizing,
        }
    }

    fn stack(axis: Axis, children: Vec<Node>, gap: u16) -> Node {
        Node::Stack {
            axis,
            children,
            gap,
            padding: 0,
            sizing: Sizing::default(),
        }
    }

    fn grow(grow: u16) -> Sizing {
        Sizing {
            grow,
            ..Sizing::default()
        }
    }

    /// The rows of the screen after `tree` draws on a screen of `columns` × `rows` cells, and the rects of the
    /// `canvases` elements that the JavaScript draws.
    fn drawn(tree: &Node, columns: u16, rows: u16, canvases: usize) -> (Vec<String>, Vec<Area>) {
        let mut screen = Screen::new(Size { columns, rows });
        let area = Area {
            column: 0,
            row: 0,
            width: columns,
            height: rows,
        };
        let mut recorder = Recorder::default();
        tree.draw(&mut recorder, area);
        let mut areas = vec![Area::default(); canvases];
        for op in recorder.ops {
            if let Op::Paint(index, part) = op {
                areas[index] = part;
            } else {
                Recorder::apply(op, &mut screen);
            }
        }
        let lines = (0..rows)
            .map(|row| {
                (0..columns)
                    .filter_map(|column| {
                        screen
                            .cell(column, row)
                            .map(|(text, ..)| if text.is_empty() { " " } else { text })
                    })
                    .collect::<String>()
            })
            .collect();
        (lines, areas)
    }

    #[test]
    fn a_column_gives_its_content_rows_first_and_the_rest_to_grow_by_weight() {
        let tree = stack(
            Axis::Vertical,
            vec![
                text("head", Sizing::default()),
                Node::Paint {
                    index: 0,
                    rows: Rows::Count(0),
                    sizing: grow(1),
                },
                Node::Paint {
                    index: 1,
                    rows: Rows::Count(0),
                    sizing: grow(2),
                },
                text("foot", Sizing::default()),
            ],
            0,
        );

        let (lines, areas) = drawn(&tree, 6, 8, 2);

        assert_eq!(lines[0], "head  ");
        assert_eq!(lines[7], "foot  ");
        assert_eq!((areas[0].row, areas[0].height), (1, 2));
        assert_eq!((areas[1].row, areas[1].height), (3, 4));
    }

    #[test]
    fn a_row_takes_cells_and_percents_and_keeps_its_gap() {
        let fixed = Sizing {
            width: Some(Dimension::Cells(3)),
            ..Sizing::default()
        };
        let half = Sizing {
            width: Some(Dimension::Percent(50)),
            ..Sizing::default()
        };
        let tree = stack(
            Axis::Horizontal,
            vec![
                Node::Paint {
                    index: 0,
                    rows: Rows::Count(0),
                    sizing: fixed,
                },
                Node::Paint {
                    index: 1,
                    rows: Rows::Count(0),
                    sizing: half,
                },
                Node::Spacer { sizing: grow(1) },
                Node::Paint {
                    index: 2,
                    rows: Rows::Count(0),
                    sizing: grow(1),
                },
            ],
            1,
        );

        let (_, areas) = drawn(&tree, 20, 2, 3);

        let columns: Vec<_> = areas.iter().map(|area| (area.column, area.width)).collect();
        assert_eq!(columns, [(0, 3), (4, 10), (18, 2)]);
    }

    #[test]
    fn a_box_draws_its_border_and_title_around_its_wrapped_text() {
        let tree = Node::Frame {
            child: Box::new(text("one two three four", Sizing::default())),
            title: Some("A long title".to_owned()),
            border: Some(border(Some("rounded"))),
            padding: 0,
            style: Style::default(),
            title_style: Style::default(),
            sizing: Sizing::default(),
        };

        let (lines, _) = drawn(&tree, 12, 4, 0);

        assert_eq!(lines, ["╭A long ti…╮", "│one two   │", "│three four│", "╰──────────╯"]);
    }

    #[test]
    fn children_past_the_end_get_no_cells() {
        let fixed = |height| Sizing {
            height: Some(Dimension::Cells(height)),
            ..Sizing::default()
        };
        let tree = stack(
            Axis::Vertical,
            vec![
                Node::Paint {
                    index: 0,
                    rows: Rows::Count(0),
                    sizing: fixed(3),
                },
                Node::Paint {
                    index: 1,
                    rows: Rows::Count(0),
                    sizing: fixed(3),
                },
                Node::Paint {
                    index: 2,
                    rows: Rows::Count(0),
                    sizing: fixed(3),
                },
            ],
            0,
        );

        let (_, areas) = drawn(&tree, 4, 5, 3);

        let rows: Vec<_> = areas.iter().map(|area| (area.row, area.height)).collect();
        assert_eq!(rows, [(0, 3), (3, 2), (0, 0)]);
    }

    #[test]
    fn an_image_takes_the_rows_of_its_aspect_at_its_width() {
        let width = Sizing {
            width: Some(Dimension::Cells(10)),
            ..Sizing::default()
        };
        let picture = |id| Node::Picture {
            id,
            pixels: (100, 50),
            cell: (10, 20),
            sizing: Sizing::default(),
        };
        let tree = stack(
            Axis::Horizontal,
            vec![stack(Axis::Vertical, vec![picture(Some(7)), picture(None)], 0)],
            0,
        );
        let tree = match tree {
            Node::Stack {
                axis,
                mut children,
                gap,
                padding,
                ..
            } => {
                if let Some(Node::Stack { sizing, .. }) = children.first_mut() {
                    *sizing = width;
                }
                Node::Stack {
                    axis,
                    children,
                    gap,
                    padding,
                    sizing: Sizing::default(),
                }
            }
            other => other,
        };
        let mut screen = Screen::new(Size { columns: 20, rows: 10 });
        let mut recorder = Recorder::default();

        tree.draw(
            &mut recorder,
            Area {
                column: 0,
                row: 0,
                width: 20,
                height: 10,
            },
        );

        let mut images = Vec::new();
        for op in recorder.ops {
            if let Op::Image(id, area) = op {
                images.push((id, area));
            } else {
                Recorder::apply(op, &mut screen);
            }
        }
        assert_eq!(
            images,
            [(
                7,
                Area {
                    column: 0,
                    row: 0,
                    width: 10,
                    height: 3
                }
            )]
        );
    }

    #[test]
    fn a_child_with_a_width_keeps_it_in_a_column_and_a_child_without_one_fills_it() {
        let sized = |width| Sizing {
            width: Some(width),
            height: Some(Dimension::Cells(1)),
            ..Sizing::default()
        };
        let tree = stack(
            Axis::Vertical,
            vec![
                Node::Paint {
                    index: 0,
                    rows: Rows::Count(0),
                    sizing: sized(Dimension::Cells(4)),
                },
                Node::Paint {
                    index: 1,
                    rows: Rows::Count(0),
                    sizing: sized(Dimension::Percent(50)),
                },
                Node::Paint {
                    index: 2,
                    rows: Rows::Count(0),
                    sizing: grow(1),
                },
            ],
            0,
        );

        let (_, areas) = drawn(&tree, 20, 3, 3);

        let widths: Vec<_> = areas.iter().map(|area| area.width).collect();
        assert_eq!(widths, [4, 10, 20]);
    }

    #[test]
    fn a_box_gives_its_child_the_size_of_the_child_and_its_own_size_from_it() {
        let child = Node::Paint {
            index: 0,
            rows: Rows::Count(0),
            sizing: Sizing {
                width: Some(Dimension::Cells(4)),
                height: Some(Dimension::Cells(2)),
                grow: 0,
            },
        };
        let frame = Node::Frame {
            child: Box::new(child),
            title: None,
            border: Some(border(None)),
            padding: 0,
            style: Style::default(),
            title_style: Style::default(),
            sizing: Sizing::default(),
        };
        let tree = stack(Axis::Vertical, vec![frame], 0);

        let (lines, areas) = drawn(&tree, 10, 6, 1);

        assert_eq!(
            areas[0],
            Area {
                column: 1,
                row: 1,
                width: 4,
                height: 2
            }
        );
        assert_eq!(lines[3], "└────────┘", "the box takes the rows of its child: {lines:?}");
    }

    #[test]
    fn a_later_layer_takes_its_size_sits_in_the_center_and_covers_what_is_below() {
        let base = stack(
            Axis::Vertical,
            (0..5).map(|_| text("xxxxxxxxxx", Sizing::default())).collect(),
            0,
        );
        let dialog = Node::Frame {
            child: Box::new(text("hi", Sizing::default())),
            title: None,
            border: Some(border(None)),
            padding: 0,
            style: Style::default(),
            title_style: Style::default(),
            sizing: Sizing {
                width: Some(Dimension::Cells(6)),
                ..Sizing::default()
            },
        };
        let tree = Node::Layers {
            children: vec![base, dialog],
            place: Place::Center,
            sizing: Sizing::default(),
        };

        let (lines, _) = drawn(&tree, 10, 5, 0);

        assert_eq!(
            lines,
            ["xxxxxxxxxx", "xx┌────┐xx", "xx│hi  │xx", "xx└────┘xx", "xxxxxxxxxx"]
        );
    }
}
