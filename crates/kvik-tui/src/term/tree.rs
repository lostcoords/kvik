//! The element tree of `kvik:tui`: at each frame the JavaScript gives a tree of `column`, `row`, `text`, `box`,
//! `spacer`, and `paint`, and Rust lays it out and draws it in one call. A `paint` element draws itself: Rust gives back
//! its rect, and the JavaScript calls its draw function after the call. Rust resolves each style through a function of
//! the JavaScript once for each different style in a call.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use kvik_term::{Cursor, CursorShape, Screen, Style, graphemes};
use rquickjs::{Array, Ctx, Function, Object, Value};

use super::{Frames, style_of};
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
        child: Option<Box<Node>>,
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
    /// A paint element: `index` is its place in the list of the draw functions.
    Paint {
        index: usize,
        sizing: Sizing,
    },
    /// A list: `index` is its place in the lists of the reader, and `length` its count of items.
    List {
        index: usize,
        length: usize,
        sizing: Sizing,
    },
    /// An input or a text area: `index` is its place in the inputs of the reader, and `value` its text.
    Input {
        index: usize,
        multiline: bool,
        value: String,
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

/// What the draw of a tree leaves for after the grid: the rect of each paint element, and each image with its rect.
#[derive(Debug, Default)]
struct Drawn {
    canvases: Vec<Area>,
}

/// The draws of a tree in the order of the tree, so a later layer covers an earlier one. A list, an input, and an image
/// wait as they are until the draw: a list and an input need the styles of the JavaScript, and an image takes the grid
/// itself.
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

    /// Write each draw of text and fill on `screen`, and give the others.
    fn apply(ops: Vec<Op>, screen: &mut Screen) -> Vec<Op> {
        let mut rest = Vec::new();
        for op in ops {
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
                Op::Cursor(cursor) => screen.set_cursor(Some(cursor)),
                other => rest.push(other),
            }
        }
        rest
    }
}

/// A draw that waits for the styles of the JavaScript: text from `column` in its row of `part`, cut to `part`, and
/// with `fill` the whole row first; or the place of the cursor.
enum Op {
    Write {
        column: i32,
        row: i32,
        text: String,
        style: Style,
        clip: std::ops::Range<u16>,
    },
    Fill(Area, Style),
    Cursor(Cursor),
    Image(u32, Area),
    List(usize, Area),
    Input(usize, Area),
}

/// A draw of text in its row of `part` from `column`, cut to `part`; with `fill`, the row takes `style` first.
fn row_ops(ops: &mut Vec<Op>, part: Area, column: i32, text: String, style: Style, fill: bool) {
    if fill {
        ops.push(Op::Fill(Area { height: 1, ..part }, style));
    }
    ops.push(Op::Write {
        column,
        row: i32::from(part.row),
        text,
        style,
        clip: part.column..part.column.saturating_add(part.width),
    });
}

/// An input of the JavaScript: its state, and its options.
struct InputSource<'js> {
    state: Object<'js>,
    value: String,
    multiline: bool,
    placeholder: Option<String>,
    password: bool,
    focused: bool,
    style: Value<'js>,
    placeholder_style: Value<'js>,
    selection_style: Value<'js>,
}

/// One grapheme of the value of an input: its UTF-16 range, its text as it shows, and its cells.
struct Glyph {
    start: usize,
    end: usize,
    text: String,
    cells: u16,
}

/// The graphemes of `value`; with `password`, each one shows as `•`.
fn glyphs(value: &str, password: bool) -> Vec<Glyph> {
    let mut offset = 0;
    graphemes(value)
        .map(|(grapheme, cells)| {
            let start = offset;
            offset += usize::try_from(super::units(grapheme)).unwrap_or(0);
            let (text, cells) = if password {
                ("•".to_owned(), 1)
            } else {
                (grapheme.to_owned(), count(cells))
            };
            Glyph {
                start,
                end: offset,
                text,
                cells,
            }
        })
        .collect()
}

/// The cells of the glyphs from the UTF-16 offset `from` to before `to`.
fn cells_between(glyphs: &[Glyph], from: usize, to: usize) -> u16 {
    glyphs
        .iter()
        .filter(|glyph| glyph.start >= from && glyph.end <= to)
        .fold(0, |sum, glyph| sum.saturating_add(glyph.cells))
}

/// The text of the glyphs from the UTF-16 offset `from` to before `to`, without line ends.
fn text_between(glyphs: &[Glyph], from: usize, to: usize) -> String {
    glyphs
        .iter()
        .filter(|glyph| glyph.start >= from && glyph.end <= to && glyph.text != "\n")
        .map(|glyph| glyph.text.as_str())
        .collect()
}

/// The rows of a text area of `value` at `width` cells: the UTF-16 start and end of each row, as `wrap` of `kvik:tui`
/// gives them.
fn area_rows(value: &str, width: u16) -> Vec<(usize, usize)> {
    super::wrap(value, Some(usize::from(width.max(1))), 0)
        .chunks(3)
        .map(|triple| {
            let at = |index: usize| usize::try_from(triple.get(index).copied().unwrap_or(0)).unwrap_or(0);
            (at(0), at(1))
        })
        .collect()
}

/// A list of the JavaScript: its items, its state, and its styles. Rust reads only the items that show.
struct ListSource<'js> {
    items: Array<'js>,
    state: Object<'js>,
    style: Value<'js>,
    selected_style: Value<'js>,
}

/// The shown part of a list of `length` items in `height` rows: the selected item, cut to the last one, and the first
/// shown item, moved so the selected item shows, as `ListState` of ratatui moves its offset.
fn window(length: usize, selected: Option<usize>, offset: usize, height: usize) -> (Option<usize>, usize) {
    if length == 0 {
        return (None, 0);
    }
    let selected = selected.map(|selected| selected.min(length - 1));
    let mut offset = offset.min(length.saturating_sub(height.max(1)));
    if let Some(selected) = selected {
        if selected < offset {
            offset = selected;
        } else if height > 0 && selected >= offset + height {
            offset = selected + 1 - height;
        }
    }
    (selected, offset)
}

/// A rect of cells on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Area {
    pub(super) column: u16,
    pub(super) row: u16,
    pub(super) width: u16,
    pub(super) height: u16,
}

/// A style of the JavaScript as a key of the cache of resolved styles. Two keys are equal when the two styles are equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum StyleKey {
    None,
    Name(String),
    Fields(Vec<FieldKey>),
}

/// The value of one field of a style object.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum FieldKey {
    Missing,
    Number(u64),
    Text(String),
    Flag(bool),
}

/// The fields of a style that change its cell.
const STYLE_FIELDS: [&str; 9] = [
    "fg",
    "bg",
    "underlineColor",
    "bold",
    "dim",
    "italic",
    "reverse",
    "underline",
    "inherits",
];

/// Reads the element tree of one call, and resolves each different style once.
struct Reader<'js> {
    ctx: Ctx<'js>,
    resolve: Function<'js>,
    resolved: HashMap<(StyleKey, StyleKey), Style>,
    draws: Vec<Value<'js>>,
    lists: Vec<ListSource<'js>>,
    inputs: Vec<InputSource<'js>>,
    /// The pixels of a cell: width, then height.
    cell: (u32, u32),
}

impl<'js> Reader<'js> {
    /// The key of `style`, or `None` for a style that the cache does not take, such as a list of styles.
    fn key(style: &Value<'js>) -> rquickjs::Result<Option<StyleKey>> {
        if style.is_undefined() || style.is_null() {
            return Ok(Some(StyleKey::None));
        }
        if let Some(name) = style.as_string() {
            return Ok(Some(StyleKey::Name(name.to_string()?)));
        }
        let Some(object) = style.as_object().filter(|object| !object.is_array()) else {
            return Ok(None);
        };
        let mut fields = Vec::with_capacity(STYLE_FIELDS.len());
        for name in STYLE_FIELDS {
            let value: Value<'js> = object.get(name)?;
            fields.push(if let Some(number) = value.as_number() {
                FieldKey::Number(number.to_bits())
            } else if let Some(text) = value.as_string() {
                FieldKey::Text(text.to_string()?)
            } else if let Some(flag) = value.as_bool() {
                FieldKey::Flag(flag)
            } else if value.is_undefined() {
                FieldKey::Missing
            } else {
                return Ok(None);
            });
        }
        Ok(Some(StyleKey::Fields(fields)))
    }

    /// The cell style of `style`, with `over` on top, in the theme of the JavaScript.
    fn style(&mut self, style: Value<'js>, over: Value<'js>) -> rquickjs::Result<Style> {
        let key = match (Self::key(&style)?, Self::key(&over)?) {
            (Some(style), Some(over)) => Some((style, over)),
            _ => None,
        };
        if let Some(cell) = key.as_ref().and_then(|key| self.resolved.get(key)) {
            return Ok(*cell);
        }
        let cell: Value<'js> = self.resolve.call((style, over))?;
        let cell = style_of(&self.ctx, Some(cell))?;
        if let Some(key) = key {
            self.resolved.insert(key, cell);
        }
        Ok(cell)
    }

    /// The shown rows of the list `index` in `area`, each with its rect, its text, its style, and whether it is the
    /// selected row. Moves the state of the list, so its selected item shows, and gives it the rows and the items.
    fn list_rows(&mut self, index: usize, area: Area, ops: &mut Vec<Op>) -> rquickjs::Result<()> {
        let Some(source) = self.lists.get(index) else {
            return Ok(());
        };
        let (items, state) = (source.items.clone(), source.state.clone());
        let (style, selected_style) = (source.style.clone(), source.selected_style.clone());
        let selected = state
            .get::<_, Option<f64>>("selectedIndex")?
            .filter(|selected| *selected >= 0.0)
            .map(|selected| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "the value is from 0, and the cast saturates past the last item"
                )]
                let selected = selected as usize;
                selected
            });
        let offset = cells(state.get("scroll")?).map_or(0, usize::from);
        let height = usize::from(area.height);
        let (selected, offset) = window(items.len(), selected, offset, height);
        state.set(
            "selectedIndex",
            selected.and_then(|selected| i64::try_from(selected).ok()).unwrap_or(-1),
        )?;
        state.set("scroll", offset)?;
        state.set("height", height)?;
        state.set("length", items.len())?;
        let none = Value::new_undefined(self.ctx.clone());
        for row in 0..height.min(items.len().saturating_sub(offset)) {
            let item: Value<'js> = items.get(offset + row)?;
            let (text, own) = if let Some(text) = item.as_string() {
                (text.to_string()?, none.clone())
            } else {
                let object = Object::from_value(item)?;
                (object.get("text")?, object.get("style")?)
            };
            let base = if own.is_undefined() { style.clone() } else { own };
            let chosen = Some(offset + row) == selected;
            let cell = self.style(base, if chosen { selected_style.clone() } else { none.clone() })?;
            let part = Area {
                row: area.row + count(row),
                height: 1,
                ..area
            };
            row_ops(ops, part, i32::from(part.column), text, cell, chosen);
        }
        Ok(())
    }

    /// The draws of the input `index` in `area`: its text or its placeholder, its selection, and with the focus its cursor.
    /// Moves the scroll of the state so the caret shows, and gives the state the cells that show.
    fn input_ops(&mut self, index: usize, area: Area, ops: &mut Vec<Op>) -> rquickjs::Result<()> {
        let Some(source) = self.inputs.get(index) else {
            return Ok(());
        };
        let state = source.state.clone();
        let (value, multiline, password, focused) =
            (source.value.clone(), source.multiline, source.password, source.focused);
        let placeholder = source.placeholder.clone();
        let (style, placeholder_style, selection_style) = (
            source.style.clone(),
            source.placeholder_style.clone(),
            source.selection_style.clone(),
        );
        let units = value.encode_utf16().count();
        let offset = |name: &str| -> rquickjs::Result<usize> {
            Ok(state
                .get::<_, Option<f64>>(name)?
                .and_then(|value| cells(Some(value)))
                .map_or(0, usize::from)
                .min(units))
        };
        let (start, end) = (offset("selectionStart")?, offset("selectionEnd")?);
        let (from, to) = (start.min(end), start.max(end));
        let backward = state.get::<_, Option<String>>("selectionDirection")?.as_deref() == Some("backward");
        let caret = if backward { from } else { to };
        let none = Value::new_undefined(self.ctx.clone());
        let cell = self.style(style.clone(), none.clone())?;
        let selection = self.style(style, selection_style)?;
        let glyphs = glyphs(&value, password && !multiline);
        let rows: Vec<(usize, usize)> = if multiline {
            area_rows(&value, area.width)
        } else {
            vec![(0, units)]
        };
        let caret_row = rows.iter().rposition(|(row_start, _)| *row_start <= caret).unwrap_or(0);
        let caret_column = cells_between(&glyphs, rows.get(caret_row).map_or(0, |row| row.0), caret);
        let scroll = cells(state.get("scroll")?).map_or(0, usize::from);
        let (scroll, first_row, shift) = if multiline {
            let (_, first) = window(rows.len(), Some(caret_row), scroll, usize::from(area.height));
            (first, first, 0)
        } else {
            let mut shift = u16::try_from(scroll).unwrap_or(u16::MAX);
            if caret_column < shift {
                shift = caret_column;
            } else if area.width > 0 && caret_column >= shift.saturating_add(area.width) {
                shift = caret_column + 1 - area.width;
            }
            (usize::from(shift), 0, shift)
        };
        state.set("scroll", scroll)?;
        state.set("width", area.width)?;
        state.set("height", area.height)?;
        if value.is_empty()
            && let Some(placeholder) = placeholder
        {
            let style = self.style(placeholder_style, none)?;
            row_ops(
                ops,
                Area { height: 1, ..area },
                i32::from(area.column),
                placeholder,
                style,
                false,
            );
        }
        let left = i32::from(area.column) - i32::from(shift);
        for (shown, (row_start, row_end)) in rows.iter().enumerate().skip(first_row).take(usize::from(area.height)) {
            let part = Area {
                row: area.row + count(shown - first_row),
                height: 1,
                ..area
            };
            row_ops(
                ops,
                part,
                left,
                text_between(&glyphs, *row_start, *row_end),
                cell,
                false,
            );
            let (marked_from, marked_to) = (from.max(*row_start), to.min(*row_end));
            if marked_from < marked_to {
                let column = left + i32::from(cells_between(&glyphs, *row_start, marked_from));
                row_ops(
                    ops,
                    part,
                    column,
                    text_between(&glyphs, marked_from, marked_to),
                    selection,
                    false,
                );
            }
        }
        if focused && caret_row >= first_row && caret_row < first_row + usize::from(area.height) {
            ops.push(Op::Cursor(Cursor {
                column: area.column + caret_column.saturating_sub(shift),
                row: area.row + count(caret_row - first_row),
                shape: CursorShape::Bar,
            }));
        }
        Ok(())
    }

    /// Read an input or a text area.
    fn input_node(&mut self, object: &Object<'js>, multiline: bool, sizing: Sizing) -> rquickjs::Result<Node> {
        let state: Object<'js> = object.get("state")?;
        let value: String = state.get("value")?;
        self.inputs.push(InputSource {
            state,
            value: value.clone(),
            multiline,
            placeholder: object.get("placeholder")?,
            password: object.get::<_, Option<String>>("type")?.as_deref() == Some("password"),
            focused: object.get::<_, Option<bool>>("focused")?.unwrap_or(false),
            style: object.get("style")?,
            placeholder_style: object.get("placeholderStyle")?,
            selection_style: object.get("selectionStyle")?,
        });
        Ok(Node::Input {
            index: self.inputs.len() - 1,
            multiline,
            value,
            sizing,
        })
    }

    /// Read a list. Only the length of its items counts now; the draw reads the items that show.
    fn list_node(&mut self, object: &Object<'js>, sizing: Sizing) -> rquickjs::Result<Node> {
        let items: Array<'js> = object.get("items")?;
        let length = items.len();
        self.lists.push(ListSource {
            items,
            state: object.get("state")?,
            style: object.get("style")?,
            selected_style: object.get("selectedStyle")?,
        });
        Ok(Node::List {
            index: self.lists.len() - 1,
            length,
            sizing,
        })
    }

    /// Read the element `value`. Each `paint` element adds its draw function to `draws`.
    fn node(&mut self, value: Value<'js>) -> rquickjs::Result<Node> {
        let object: Object<'js> = Object::from_value(value)?;
        let sizing = Sizing {
            width: dimension(object.get("width")?),
            height: dimension(object.get("height")?),
            grow: cells(object.get("grow")?).unwrap_or(0),
        };
        let kind: String = object.get("kind")?;
        let ctx = self.ctx.clone();
        let none = || Value::new_undefined(ctx.clone());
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
                style: self.style(object.get("style")?, none())?,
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
                        .map(|child| self.node(child))
                        .collect::<rquickjs::Result<_>>()?,
                    gap: cells(object.get("gap")?).unwrap_or(0),
                    padding: cells(object.get("padding")?).unwrap_or(0),
                    sizing,
                }
            }
            "spacer" => Node::Spacer { sizing },
            "layers" => {
                let children: Vec<Value<'js>> = object.get("children")?;
                Node::Layers {
                    children: children
                        .into_iter()
                        .map(|child| self.node(child))
                        .collect::<rquickjs::Result<_>>()?,
                    place: match object.get::<_, Option<String>>("align")?.as_deref() {
                        Some("start") => Place::Start,
                        Some("end") => Place::End,
                        _ => Place::Center,
                    },
                    sizing,
                }
            }
            "input" | "textarea" => self.input_node(&object, kind == "textarea", sizing)?,
            "list" => self.list_node(&object, sizing)?,
            "image" => {
                let image: Object<'js> = object.get("image")?;
                let side = |name: &str| -> rquickjs::Result<u32> { Ok(cells(image.get(name)?).map_or(0, u32::from)) };
                Node::Picture {
                    id: image
                        .get::<_, Option<f64>>("id")?
                        .and_then(|id| cells(Some(id)))
                        .map(u32::from),
                    pixels: (side("width")?, side("height")?),
                    cell: self.cell,
                    sizing,
                }
            }
            "paint" => {
                self.draws.push(object.get("draw")?);
                Node::Paint {
                    index: self.draws.len() - 1,
                    sizing,
                }
            }
            _ => {
                let style: Value<'js> = object.get("style")?;
                Node::Frame {
                    child: match object.get::<_, Option<Value<'js>>>("child")? {
                        Some(child) => Some(Box::new(self.node(child)?)),
                        None => None,
                    },
                    title: object.get("title")?,
                    border: if object.get::<_, Option<bool>>("border")?.unwrap_or(true) {
                        Some(border(object.get::<_, Option<String>>("borderStyle")?.as_deref()))
                    } else {
                        None
                    },
                    padding: cells(object.get("padding")?).unwrap_or(0),
                    title_style: self.style(style.clone(), object.get("titleStyle")?)?,
                    style: self.style(style, none())?,
                    sizing,
                }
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

/// A size from a JavaScript number of cells, or a text such as `"50%"`.
fn dimension(value: Option<Value<'_>>) -> Option<Dimension> {
    let value = value?;
    if let Some(number) = value.as_number() {
        return cells(Some(number)).map(Dimension::Cells);
    }
    let text = value.as_string()?.to_string().ok()?;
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
            | Self::Picture { sizing, .. }
            | Self::List { sizing, .. }
            | Self::Input { sizing, .. } => *sizing,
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
                child
                    .as_ref()
                    .map_or(0, |child| {
                        let inner = cross.saturating_sub(edge);
                        child.size(axis, child.across(axis, inner), 0)
                    })
                    .saturating_add(edge)
            }
            Self::Spacer { .. } | Self::Paint { .. } => 0,
            Self::Layers { children, .. } => children
                .iter()
                .map(|child| child.size(axis, child.across(axis, cross), 0))
                .max()
                .unwrap_or(0),
            Self::Input { multiline, value, .. } => match axis {
                Axis::Vertical if *multiline => count(area_rows(value, cross).len()),
                Axis::Vertical => 1,
                Axis::Horizontal => 0,
            },
            Self::List { length, .. } => match axis {
                Axis::Vertical => count(*length),
                Axis::Horizontal => 0,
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

    /// Draw the element in `area` on `screen`. A paint element keeps its area in `drawn`.
    fn draw(&self, screen: &mut Recorder, drawn: &mut Drawn, area: Area) {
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
            } => draw_stack(screen, drawn, area, *axis, children, *gap, *padding),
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
                if let Some(child) = child {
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
                    child.draw(screen, drawn, inner);
                }
            }
            Self::Spacer { .. } => {}
            Self::Layers { children, place, .. } => {
                for (layer, child) in children.iter().enumerate() {
                    let part = if layer == 0 { area } else { child.layer(area, *place) };
                    if layer > 0 {
                        screen.fill(part.column, part.row, part.width, part.height, Style::default());
                    }
                    child.draw(screen, drawn, part);
                }
            }
            Self::Paint { index, .. } => {
                if let Some(slot) = drawn.canvases.get_mut(*index) {
                    *slot = area;
                }
            }
            Self::Picture { id, .. } => {
                if let Some(id) = id {
                    screen.ops.push(Op::Image(*id, area));
                }
            }
            Self::List { index, .. } => screen.ops.push(Op::List(*index, area)),
            Self::Input { index, .. } => screen.ops.push(Op::Input(*index, area)),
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

fn draw_stack(
    screen: &mut Recorder,
    drawn: &mut Drawn,
    area: Area,
    axis: Axis,
    children: &[Node],
    gap: u16,
    padding: u16,
) {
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
        child.draw(screen, drawn, part);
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

/// Read the element `tree`, then lay it out in `area` of the grid of `display` and draw it. The styles resolve before
/// the draw takes the grid, because `resolve` reads the display. Gives the draw function and the area of each paint
/// element, in the order of the tree.
fn draw<'js>(
    ctx: &Ctx<'js>,
    display: &Arc<Display>,
    tree: Value<'js>,
    resolve: Function<'js>,
    area: Area,
) -> rquickjs::Result<Vec<(Value<'js>, Area)>> {
    let cell = display.frame().cell_pixels.map_or((1, 2), |pixels| {
        (u32::from(pixels.width.max(1)), u32::from(pixels.height.max(1)))
    });
    let mut reader = Reader {
        ctx: ctx.clone(),
        resolve,
        resolved: HashMap::new(),
        draws: Vec::new(),
        lists: Vec::new(),
        inputs: Vec::new(),
        cell,
    };
    let tree = reader.node(tree)?;
    let mut drawn = Drawn {
        canvases: vec![Area::default(); reader.draws.len()],
    };
    let mut recorder = Recorder::default();
    tree.draw(&mut recorder, &mut drawn, area);
    let mut ops = Vec::with_capacity(recorder.ops.len());
    for op in recorder.ops {
        match op {
            Op::List(index, part) => reader.list_rows(index, part, &mut ops)?,
            Op::Input(index, part) => reader.input_ops(index, part, &mut ops)?,
            other => ops.push(other),
        }
    }
    let mut ops = ops.into_iter().peekable();
    while ops.peek().is_some() {
        let mut batch = Vec::new();
        let mut image = None;
        for op in ops.by_ref() {
            if let Op::Image(id, part) = op {
                image = Some((id, part));
                break;
            }
            batch.push(op);
        }
        drop(Recorder::apply(batch, &mut display.frame().screen));
        if let Some((id, part)) = image {
            let clip = [
                f64::from(part.column),
                f64::from(part.row),
                f64::from(part.column + part.width),
                f64::from(part.row + part.height),
            ];
            let (column, row) = (f64::from(part.column), f64::from(part.row));
            if let Some(image) =
                super::image::Area::of(column, row, f64::from(part.width), f64::from(part.height), &clip)
            {
                super::image::draw(display, id, &image);
            }
        }
    }
    Ok(reader.draws.into_iter().zip(drawn.canvases).collect())
}

/// Add `termDrawTree` to `object`, the export object of the native module.
pub(super) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> rquickjs::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termDrawTree",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>,
                  tree: Value<'js>,
                  column: f64,
                  row: f64,
                  width: f64,
                  height: f64,
                  resolve: Function<'js>|
                  -> rquickjs::Result<_> {
                let display = held.display(&ctx)?;
                let area = Area {
                    column: super::cell(column).unwrap_or(0),
                    row: super::cell(row).unwrap_or(0),
                    width: super::cell(width).unwrap_or(0),
                    height: super::cell(height).unwrap_or(0),
                };
                let canvases = draw(&ctx, &display, tree, resolve, area)?;
                let list = Array::new(ctx.clone())?;
                for (index, (draw, area)) in canvases.into_iter().enumerate() {
                    let entry = Object::new(ctx.clone())?;
                    entry.set("draw", draw)?;
                    entry.set("column", area.column)?;
                    entry.set("row", area.row)?;
                    entry.set("width", area.width)?;
                    entry.set("height", area.height)?;
                    list.set(index, entry)?;
                }
                Ok(list)
            },
        )?,
    )?;
    Ok(())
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

    /// The rows of the screen after `tree` draws on a screen of `columns` × `rows` cells, and the canvas areas.
    fn drawn(tree: &Node, columns: u16, rows: u16, canvases: usize) -> (Vec<String>, Vec<Area>) {
        let mut screen = Screen::new(Size { columns, rows });
        let mut drawn = Drawn {
            canvases: vec![Area::default(); canvases],
        };
        let area = Area {
            column: 0,
            row: 0,
            width: columns,
            height: rows,
        };
        let mut recorder = Recorder::default();
        tree.draw(&mut recorder, &mut drawn, area);
        drop(Recorder::apply(recorder.ops, &mut screen));
        let areas = drawn.canvases;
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
                    sizing: grow(1),
                },
                Node::Paint {
                    index: 1,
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
                    sizing: fixed,
                },
                Node::Paint { index: 1, sizing: half },
                Node::Spacer { sizing: grow(1) },
                Node::Paint {
                    index: 2,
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
            child: Some(Box::new(text("one two three four", Sizing::default()))),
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
                    sizing: fixed(3),
                },
                Node::Paint {
                    index: 1,
                    sizing: fixed(3),
                },
                Node::Paint {
                    index: 2,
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
        let mut drawn = Drawn::default();
        let mut recorder = Recorder::default();

        tree.draw(
            &mut recorder,
            &mut drawn,
            Area {
                column: 0,
                row: 0,
                width: 20,
                height: 10,
            },
        );

        let images: Vec<_> = Recorder::apply(recorder.ops, &mut screen)
            .into_iter()
            .filter_map(|op| {
                if let Op::Image(id, area) = op {
                    Some((id, area))
                } else {
                    None
                }
            })
            .collect();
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
                    sizing: sized(Dimension::Cells(4)),
                },
                Node::Paint {
                    index: 1,
                    sizing: sized(Dimension::Percent(50)),
                },
                Node::Paint {
                    index: 2,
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
            sizing: Sizing {
                width: Some(Dimension::Cells(4)),
                height: Some(Dimension::Cells(2)),
                grow: 0,
            },
        };
        let frame = Node::Frame {
            child: Some(Box::new(child)),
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
    fn a_list_window_cuts_the_selection_and_scrolls_only_as_far_as_it_needs() {
        assert_eq!(window(100, Some(0), 0, 10), (Some(0), 0));
        assert_eq!(window(100, Some(9), 0, 10), (Some(9), 0));
        assert_eq!(window(100, Some(10), 0, 10), (Some(10), 1));
        assert_eq!(window(100, Some(5), 20, 10), (Some(5), 5));
        assert_eq!(window(100, Some(usize::MAX), 0, 10), (Some(99), 90));
        assert_eq!(window(100, None, 95, 10), (None, 90));
        assert_eq!(window(3, Some(1), 0, 10), (Some(1), 0));
        assert_eq!(window(0, Some(4), 7, 10), (None, 0));
    }

    #[test]
    fn a_later_layer_takes_its_size_sits_in_the_center_and_covers_what_is_below() {
        let base = stack(
            Axis::Vertical,
            (0..5).map(|_| text("xxxxxxxxxx", Sizing::default())).collect(),
            0,
        );
        let dialog = Node::Frame {
            child: Some(Box::new(text("hi", Sizing::default()))),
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
