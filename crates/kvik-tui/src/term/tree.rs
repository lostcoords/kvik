//! A spike of an element tree: the JavaScript gives a tree of `column`, `row`, `text`, and `box` at each frame, and Rust
//! lays it out and draws it in one call. It measures the cost of the shape before the API settles.

use kvik_term::{Screen, Style, graphemes};
use rquickjs::{Ctx, Object, Value};

use super::style_of;

/// The size of an element on one axis: fixed cells, a share of the cells that are left, or its content.
#[derive(Debug, Clone, Copy, Default)]
struct Sizing {
    width: Option<u16>,
    height: Option<u16>,
    grow: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Vertical,
    Horizontal,
}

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
        child: Option<Box<Node>>,
        title: Option<String>,
        corners: [&'static str; 6],
        padding: u16,
        style: Style,
        title_style: Style,
        sizing: Sizing,
    },
}

/// A rect of cells on the screen.
#[derive(Debug, Clone, Copy)]
struct Area {
    column: u16,
    row: u16,
    width: u16,
    height: u16,
}

/// Read the element `value` of the JavaScript.
fn node<'js>(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Node> {
    let object: Object<'js> = Object::from_value(value)?;
    let sizing = Sizing {
        width: cells(object.get("width")?),
        height: cells(object.get("height")?),
        grow: cells(object.get("grow")?).unwrap_or(0),
    };
    let kind: String = object.get("kind")?;
    Ok(match kind.as_str() {
        "text" => Node::Text {
            content: object.get("content")?,
            wrap: object.get::<_, Option<bool>>("wrap")?.unwrap_or(true),
            scroll: usize::from(cells(object.get("scroll")?).unwrap_or(0)),
            align: match object.get::<_, Option<String>>("align")?.as_deref() {
                Some("center") => Align::Center,
                Some("right") => Align::Right,
                _ => Align::Left,
            },
            style: style_of(ctx, object.get("style")?)?,
            sizing,
        },
        "column" | "row" => {
            let children: Vec<Value<'js>> = object.get("children")?;
            Node::Stack {
                axis: if kind == "column" {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                children: children
                    .into_iter()
                    .map(|child| node(ctx, child))
                    .collect::<rquickjs::Result<_>>()?,
                gap: cells(object.get("gap")?).unwrap_or(0),
                padding: cells(object.get("padding")?).unwrap_or(0),
                sizing,
            }
        }
        _ => Node::Frame {
            child: match object.get::<_, Option<Value<'js>>>("child")? {
                Some(child) => Some(Box::new(node(ctx, child)?)),
                None => None,
            },
            title: object.get("title")?,
            corners: match object.get::<_, Option<String>>("borderStyle")?.as_deref() {
                Some("rounded") => ["╭", "╮", "╰", "╯", "─", "│"],
                Some("double") => ["╔", "╗", "╚", "╝", "═", "║"],
                Some("heavy") => ["┏", "┓", "┗", "┛", "━", "┃"],
                _ => ["┌", "┐", "└", "┘", "─", "│"],
            },
            padding: cells(object.get("padding")?).unwrap_or(0),
            style: style_of(ctx, object.get("style")?)?,
            title_style: style_of(ctx, object.get("titleStyle")?)?,
            sizing,
        },
    })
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

impl Node {
    fn sizing(&self) -> Sizing {
        match self {
            Self::Text { sizing, .. } | Self::Stack { sizing, .. } | Self::Frame { sizing, .. } => *sizing,
        }
    }

    /// The cells of the content on `axis`, when the other axis has `cross` cells.
    fn content(&self, axis: Axis, cross: u16) -> u16 {
        match self {
            Self::Text { content, wrap, .. } => match axis {
                Axis::Vertical if *wrap => u16::try_from(wrap_rows(content, cross).len()).unwrap_or(u16::MAX),
                Axis::Vertical => u16::try_from(content.split('\n').count()).unwrap_or(u16::MAX),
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
                let sizes = children.iter().map(|child| child.size(axis, inner));
                let content = if *own == axis {
                    let gaps = gap.saturating_mul(u16::try_from(children.len().saturating_sub(1)).unwrap_or(0));
                    sizes.fold(gaps, u16::saturating_add)
                } else {
                    sizes.max().unwrap_or(0)
                };
                content.saturating_add(2 * padding)
            }
            Self::Frame { child, padding, .. } => {
                let edge = 2 * (1 + padding);
                child
                    .as_ref()
                    .map_or(0, |child| child.size(axis, cross.saturating_sub(edge)))
                    .saturating_add(edge)
            }
        }
    }

    /// The cells on `axis`: the fixed size, else the content.
    fn size(&self, axis: Axis, cross: u16) -> u16 {
        let sizing = self.sizing();
        let fixed = if axis == Axis::Vertical {
            sizing.height
        } else {
            sizing.width
        };
        fixed.unwrap_or_else(|| self.content(axis, cross))
    }

    fn draw(&self, screen: &mut Screen, area: Area) {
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
                corners,
                padding,
                style,
                title_style,
                ..
            } => draw_frame(
                screen,
                area,
                child.as_deref(),
                title.as_deref(),
                corners,
                *padding,
                *style,
                *title_style,
            ),
        }
    }
}

fn draw_text(screen: &mut Screen, area: Area, content: &str, wrap: bool, scroll: usize, align: Align, style: Style) {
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
        let row = i32::from(area.row) + i32::try_from(row).unwrap_or(i32::MAX);
        screen.text(i32::from(area.column + indent), row, text, style, clip.clone());
    }
}

fn draw_stack(screen: &mut Screen, area: Area, axis: Axis, children: &[Node], gap: u16, padding: u16) {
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
    let gaps = gap.saturating_mul(u16::try_from(children.len().saturating_sub(1)).unwrap_or(0));
    let mut sizes: Vec<u16> = children
        .iter()
        .map(|child| {
            if child.sizing().grow > 0 {
                0
            } else {
                child.size(axis, cross)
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
        if let Some(size) = sizes
            .iter_mut()
            .zip(children)
            .find(|(_, child)| child.sizing().grow > 0)
        {
            *size.0 += u16::try_from(rest).unwrap_or(0);
        }
    }
    let end = match axis {
        Axis::Vertical => inner.row.saturating_add(inner.height),
        Axis::Horizontal => inner.column.saturating_add(inner.width),
    };
    let mut at = match axis {
        Axis::Vertical => inner.row,
        Axis::Horizontal => inner.column,
    };
    for (child, size) in children.iter().zip(sizes) {
        let size = size.min(end.saturating_sub(at));
        let part = match axis {
            Axis::Vertical => Area {
                row: at,
                height: size,
                ..inner
            },
            Axis::Horizontal => Area {
                column: at,
                width: size,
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

#[expect(clippy::too_many_arguments, reason = "one parameter for each field of the element")]
fn draw_frame(
    screen: &mut Screen,
    area: Area,
    child: Option<&Node>,
    title: Option<&str>,
    corners: &[&'static str; 6],
    padding: u16,
    style: Style,
    title_style: Style,
) {
    let [top_left, top_right, bottom_left, bottom_right, line, side] = corners;
    let clip = area.column..area.column.saturating_add(area.width);
    if style != Style::default() {
        screen.fill(area.column, area.row, area.width, area.height, style);
    }
    if area.width >= 2 && area.height >= 2 {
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
        let text = truncate(title, area.width.saturating_sub(2));
        screen.text(
            i32::from(area.column) + 1,
            i32::from(area.row),
            &text,
            title_style,
            clip,
        );
    }
    if let Some(child) = child {
        let edge = 1 + padding;
        child.draw(
            screen,
            Area {
                column: area.column + edge,
                row: area.row + edge,
                width: area.width.saturating_sub(2 * edge),
                height: area.height.saturating_sub(2 * edge),
            },
        );
    }
}

/// Lay out the element `tree` on the whole of `screen`, and draw it.
pub(super) fn draw<'js>(ctx: &Ctx<'js>, screen: &mut Screen, tree: Value<'js>) -> rquickjs::Result<()> {
    let tree = node(ctx, tree)?;
    let size = screen.size();
    tree.draw(
        screen,
        Area {
            column: 0,
            row: 0,
            width: size.columns,
            height: size.rows,
        },
    );
    Ok(())
}
