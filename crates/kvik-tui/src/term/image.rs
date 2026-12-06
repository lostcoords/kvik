//! The images of the terminal. A new image reads only the size in its header, and its first draw decodes it to fit its
//! cells, so only the images that a frame shows cost a decode. With kitty images: the upload, the placeholders with a placement for
//! each new size, and the delete. In another terminal with 24-bit color: half-blocks, `▀` cells with the top pixel in
//! the foreground and the bottom pixel in the background.

use std::io::Cursor;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::imageops::FilterType as ScaleFilter;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Rgba};
use kvik_core::engine::{Ctx, Function, IntoJs, Object, Uint8Array};
use kvik_term::{Color, Pixels, Rgb, Screen, Style, kitty};
use tokio::sync::oneshot;

use super::{Frames, cell, edge, position, whole};
use crate::display::{Decoded, Display, DisplayInput, HalfBlocks, Image, ImageMode, Live, lock};
use kvik_core::error::{ErrorClass, throw};

/// The longest side of an image that the terminal gets. When the terminal reports the
/// pixels of its cells, an image also fits the cells of its first draw, and a live image fits them in place of this.
const LONGEST_SIDE: u32 = 768;

/// The longest side of the copy for half-blocks.
const BLOCK_SIDE: u32 = 256;

/// One decode at a time.
static DECODE: Mutex<()> = Mutex::new(());

const BEGIN_SYNCHRONIZED_UPDATE: &[u8] = b"\x1b[?2026h";
const END_SYNCHRONIZED_UPDATE: &[u8] = b"\x1b[?2026l";

/// The next kitty image id. All runtimes share the ids.
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Add the functions of the images to `object`, the export object of the native module.
pub(super) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    add_live(ctx, object, frames)?;
    let held = Rc::clone(frames);
    object.set(
        "termCreateImage",
        Function::new(ctx, "termCreateImage", 1, move |ctx, args| {
            let bytes = args.get::<Uint8Array<'_>>(0)?.to_vec()?;
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let display = held.image_display();
            Ok(kvik_core::native::spawn_promise(
                ctx,
                async move {
                    tokio::task::spawn_blocking(move || {
                        size(&bytes)
                            .map(|(width, height)| (bytes, width, height))
                            .map_err(|error| error.to_string())
                    })
                    .await
                    .map_err(|error| error.to_string())
                    .and_then(|result| result)
                },
                move |ctx, result| {
                    let (bytes, width, height) = result.map_err(|error| {
                        throw(ctx, ErrorClass::Error, &format!("the image does not decode: {error}"))
                    })?;
                    if let Some(display) = display {
                        lock(&display.images).insert(id, Image::Waiting(bytes));
                    }
                    let result = Object::new(ctx)?;
                    result.set("id", id)?;
                    result.set("width", width)?;
                    result.set("height", height)?;
                    Ok(result.into_value())
                },
            )?
            .into_value())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termDeleteImage",
        Function::new(ctx, "termDeleteImage", 1, move |ctx, args| {
            let display = held.display(ctx)?;
            let Some(id) = image_id(args.get(0)?) else {
                return Ok(ctx.undefined());
            };
            let removed = lock(&display.images).remove(&id);
            if let Some(mut image) = removed
                && matches!(image.decoded_mut(), Some(Decoded::Kitty { placed: Some(_), .. }))
            {
                let mut out = Vec::new();
                kitty::delete(&mut out, id);
                display.write(&out);
            }
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termImage",
        Function::new(ctx, "termImage", 6, move |ctx, args| {
            let display = held.display(ctx)?;
            let mut clip = Vec::new();
            let clip_array = args.get::<kvik_core::engine::Array<'_>>(5)?;
            for index in 0..clip_array.len() {
                clip.push(clip_array.get(index)?);
            }
            let (Some(id), Some(area)) = (
                image_id(args.get(2)?),
                Area::of(args.get(0)?, args.get(1)?, args.get(3)?, args.get(4)?, &clip),
            ) else {
                return Ok(ctx.undefined());
            };
            draw(&display, id, &area);
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termImages",
        Function::new(ctx, "termImages", 0, move |ctx, _args| {
            (held.display(ctx)?.image_mode != ImageMode::None).into_js(ctx)
        })?,
    )
}

impl Frames {
    /// The display when its terminal draws images.
    fn image_display(&self) -> Option<Arc<Display>> {
        self.display
            .borrow()
            .clone()
            .filter(|display| display.image_mode != ImageMode::None)
    }
}

/// Add the functions of the live images to `object`.
fn add_live<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termCreateLiveImage",
        Function::new(ctx, "termCreateLiveImage", 0, move |ctx, _args| {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            if let Some(display) = held.image_display() {
                lock(&display.images).insert(id, Image::Live(Live::default()));
            }
            id.into_js(ctx)
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termUpdateLiveImage",
        Function::new(ctx, "termUpdateLiveImage", 2, move |ctx, args| {
            let bytes = args.get::<Uint8Array<'_>>(1)?.to_vec()?;
            let (width, height) = size(&bytes)
                .map_err(|error| throw(ctx, ErrorClass::Error, &format!("the image does not decode: {error}")))?;
            let shown = (width, height);
            let Some(display) = held.image_display() else {
                return Ok(
                    kvik_core::native::spawn_promise(ctx, async move { shown }, |ctx, (width, height)| {
                        let o = Object::new(ctx)?;
                        o.set("width", width)?;
                        o.set("height", height)?;
                        Ok(o.into_value())
                    })?
                    .into_value(),
                );
            };
            let (update, receiver) = oneshot::channel();
            if let Some(id) = image_id(args.get(0)?) {
                update_live(&display, id, bytes, update);
            }
            Ok(kvik_core::native::spawn_promise(
                ctx,
                async move { receiver.await.is_ok().then_some(shown) },
                |ctx, shown| match shown {
                    Some((width, height)) => {
                        let o = Object::new(ctx)?;
                        o.set("width", width)?;
                        o.set("height", height)?;
                        Ok(o.into_value())
                    }
                    None => Ok(ctx.undefined()),
                },
            )?
            .into_value())
        })?,
    )
}

/// Draw the image `id` in `area` of the next frame of `display`. The first draw of an image starts its decode, and the
/// frame after the decode shows it. A live image shows its next frame when it has one.
pub(super) fn draw(display: &Arc<Display>, id: u32, area: &Area) {
    let mut images = lock(&display.images);
    let Some(image) = images.get_mut(&id) else {
        return;
    };
    let mut replaces = false;
    let decoded = match image {
        Image::Waiting(bytes) => {
            let bytes = std::mem::take(bytes);
            *image = Image::Decoding;
            let fit = display
                .frame()
                .cell_pixels
                .and_then(|cell| area.pixels(cell))
                .map_or((LONGEST_SIDE, LONGEST_SIDE), |(width, height)| {
                    (width.min(LONGEST_SIDE), height.min(LONGEST_SIDE))
                });
            let (display, mode) = (Arc::clone(display), display.image_mode);
            tokio::task::spawn_blocking(move || decoded(&display, id, &bytes, mode, fit));
            return;
        }
        Image::Decoding | Image::Failed => return,
        Image::Decoded(decoded) => decoded,
        Image::Live(live) => {
            if area.columns > 0 && area.rows > 0 {
                live.area_pixels = display.frame().cell_pixels.and_then(|cell| area.pixels(cell));
            }
            if let Some((next, update)) = live.next.take() {
                replaces = live.shown.is_some();
                live.shown = Some(next);
                _ = update.send(());
            }
            let Some(decoded) = &mut live.shown else {
                return;
            };
            decoded
        }
    };
    let (png, placed) = match decoded {
        Decoded::Kitty { png, placed } => (png, placed),
        Decoded::HalfBlocks(blocks) => {
            write_half_blocks(&mut display.frame().screen, blocks, area);
            return;
        }
    };
    let size = (area.columns, area.rows);
    let mut out = Vec::new();
    match *placed {
        Some(shown) if shown == size => {}
        Some(_) => kitty::place(&mut out, id, size.0, size.1),
        None => {
            out.extend_from_slice(BEGIN_SYNCHRONIZED_UPDATE);
            kitty::upload(&mut out, id, png);
            kitty::place(&mut out, id, size.0, size.1);
            out.extend_from_slice(END_SYNCHRONIZED_UPDATE);
        }
    }
    *placed = Some(size);
    drop(images);
    if replaces {
        display.frame().after.append(&mut out);
    } else if !out.is_empty() {
        display.write(&out);
    }
    write_image(&mut display.frame().screen, id, area);
}

/// Give the live image `id` of `display` the frame `bytes`, and `update` to resolve when a draw shows it. The bytes
/// wait for a decode that runs, in place of older waiting bytes.
fn update_live(display: &Arc<Display>, id: u32, bytes: Vec<u8>, update: oneshot::Sender<()>) {
    let mut images = lock(&display.images);
    let Some(Image::Live(live)) = images.get_mut(&id) else {
        return;
    };
    if live.decoding {
        live.waiting = Some((bytes, update));
    } else {
        live.decoding = true;
        let (display, mode, fit) = (Arc::clone(display), display.image_mode, live.fit());
        tokio::task::spawn_blocking(move || decode_live(&display, id, bytes, update, mode, fit));
    }
}

/// Decode `bytes` to the next frame of the live image `id`, then the bytes that wait after it, until none wait or a
/// close removes the image. A newer frame replaces a next frame that no draw showed.
fn decode_live(
    display: &Display,
    id: u32,
    mut bytes: Vec<u8>,
    mut update: oneshot::Sender<()>,
    mode: ImageMode,
    mut fit: (u32, u32),
) {
    loop {
        let frame = {
            let _one = DECODE.lock().unwrap_or_else(PoisonError::into_inner);
            decode(&bytes, mode, fit)
        };
        let mut images = lock(&display.images);
        let Some(Image::Live(live)) = images.get_mut(&id) else {
            return;
        };
        if let Ok(frame) = frame {
            live.next = Some((frame, update));
        }
        let waiting = live.waiting.take();
        live.decoding = waiting.is_some();
        fit = live.fit();
        drop(images);
        display.send(DisplayInput::Redraw);
        match waiting {
            Some(next) => (bytes, update) = next,
            None => return,
        }
    }
}

impl Live {
    /// The pixels that a frame fits in: those of the cells of the last draw, or [`LONGEST_SIDE`] before a draw.
    fn fit(&self) -> (u32, u32) {
        self.area_pixels.unwrap_or((LONGEST_SIDE, LONGEST_SIDE))
    }
}

/// Decode the image `id` from `bytes` to fit in `fit` pixels for a terminal of `mode`, one decode at a time, and ask
/// `display` for a frame that shows it. An image that a close removed meanwhile stays removed.
fn decoded(display: &Display, id: u32, bytes: &[u8], mode: ImageMode, fit: (u32, u32)) {
    let image = {
        let _one = DECODE.lock().unwrap_or_else(PoisonError::into_inner);
        decode(bytes, mode, fit).map_or(Image::Failed, Image::Decoded)
    };
    if let Some(entry) = lock(&display.images).get_mut(&id) {
        *entry = image;
        display.send(DisplayInput::Redraw);
    }
}

/// The cells of an image on the grid: `columns` × `rows` from (`column`, `row`), and the cells that show.
pub(super) struct Area {
    column: i32,
    row: i32,
    columns: u16,
    rows: u16,
    clip_columns: std::ops::Range<u16>,
    clip_rows: std::ops::Range<i32>,
}

impl Area {
    /// The area of `columns` × `rows` cells from the cell (`x`, `y`) of JavaScript, cut to `clip`, `[left, top, right,
    /// bottom]`: a row from `top` to before `bottom`, a column from `left` to before `right`. A number that is no cell
    /// gives `None`.
    pub(super) fn of(x: f64, y: f64, columns: f64, rows: f64, clip: &[f64]) -> Option<Self> {
        let (Some(columns), Some(rows), [left, top, right, bottom]) = (cell(columns), cell(rows), clip) else {
            return None;
        };
        Some(Self {
            column: position(x),
            row: position(y),
            columns,
            rows,
            clip_columns: edge(*left)..edge(*right),
            clip_rows: i32::from(edge(*top))..i32::from(edge(*bottom)),
        })
    }

    /// The pixels of all cells of the area, with cells of `cell` pixels, or `None` for an empty area.
    fn pixels(&self, cell: Pixels) -> Option<(u32, u32)> {
        (self.columns > 0 && self.rows > 0).then(|| {
            (
                u32::from(self.columns) * u32::from(cell.width),
                u32::from(self.rows) * u32::from(cell.height),
            )
        })
    }

    /// Each row of the image that the clip shows: the row on the grid, and the row in the image.
    fn shown_rows(&self) -> impl Iterator<Item = (i32, u16)> + '_ {
        (self.row..)
            .zip(0..self.rows)
            .filter(|(row, _)| self.clip_rows.contains(row))
    }
}

/// Write the kitty image `id` on `screen` as placeholder cells in `area`.
fn write_image(screen: &mut Screen, id: u32, area: &Area) {
    for (row, image_row) in area.shown_rows() {
        screen.image(area.column, row, id, image_row, area.columns, area.clip_columns.clone());
    }
}

/// Write `blocks` on `screen` as half-block cells in `area`. The pixels scale to two for each cell once for each new
/// size.
fn write_half_blocks(screen: &mut Screen, blocks: &mut HalfBlocks, area: &Area) {
    let size = (u32::from(area.columns), u32::from(area.rows) * 2);
    let scaled = match &mut blocks.scaled {
        Some(scaled) if scaled.dimensions() == size => scaled,
        other => other.insert(image::imageops::resize(
            &blocks.pixels,
            size.0,
            size.1,
            ScaleFilter::Triangle,
        )),
    };
    let rgb = |pixel: &Rgba<u8>| {
        let [red, green, blue, _] = pixel.0;
        Color::Rgb(Rgb { red, green, blue })
    };
    for (row, image_row) in area.shown_rows() {
        let top = u32::from(image_row) * 2;
        for (at, image_column) in (area.column..).zip(0..size.0) {
            let style = Style {
                fg: rgb(scaled.get_pixel(image_column, top)),
                bg: rgb(scaled.get_pixel(image_column, top + 1)),
                ..Style::default()
            };
            screen.text(at, row, "▀", style, area.clip_columns.clone());
        }
    }
}

/// The image id of a number from JavaScript: a whole number that fits in 32 bits.
fn image_id(value: f64) -> Option<u32> {
    whole(value).and_then(|value| u32::try_from(value).ok())
}

/// The width and the height of the image `bytes` from its header, as its orientation turns it. No pixel decodes.
fn size(bytes: &[u8]) -> ImageResult<(u32, u32)> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation()?,
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    );
    Ok(if turned { (height, width) } else { (width, height) })
}

/// Decode `bytes`, turn the pixels to the orientation of the camera, and give what a terminal of `mode` keeps: for
/// kitty, a PNG that fits in `fit` pixels; for half-blocks, a copy of at most [`BLOCK_SIDE`]. The scale only shrinks.
fn decode(bytes: &[u8], mode: ImageMode, fit: (u32, u32)) -> ImageResult<Decoded> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(match mode {
        ImageMode::Kitty => {
            let (width, height) = (fit.0.max(1), fit.1.max(1));
            if image.width() > width || image.height() > height {
                image = image.thumbnail(width, height);
            }
            let mut png = Vec::new();
            image.write_with_encoder(PngEncoder::new_with_quality(
                &mut png,
                CompressionType::Fast,
                FilterType::Adaptive,
            ))?;
            Decoded::Kitty { png, placed: None }
        }
        ImageMode::HalfBlocks | ImageMode::None => {
            if image.width().max(image.height()) > BLOCK_SIDE {
                image = image.thumbnail(BLOCK_SIDE, BLOCK_SIDE);
            }
            Decoded::HalfBlocks(HalfBlocks {
                pixels: image.into_rgba8(),
                scaled: None,
            })
        }
    })
}

#[cfg(test)]
mod tests;
