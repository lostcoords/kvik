//! The styles of the JavaScript: a style object, or a list of style objects where a later one wins per field. Without
//! 24-bit color, each `#rrggbb` becomes the nearest of the 256 colors.

use kvik_term::{Attributes, Color, Rgb, Style};
use rquickjs::{Coerced, Ctx, Object, Value};

use super::whole;
use kvik_core::error::{ErrorClass, throw};

const FLAGS: [(&str, Attributes); 5] = [
    ("bold", Attributes::BOLD),
    ("dim", Attributes::DIM),
    ("italic", Attributes::ITALIC),
    ("underline", Attributes::UNDERLINE),
    ("reverse", Attributes::REVERSE),
];

/// The fields that a list of styles has set so far. A missing field keeps the default.
#[derive(Debug, Default)]
pub(super) struct Patch {
    fg: Option<Color>,
    bg: Option<Color>,
    underline_color: Option<Color>,
    flags: [Option<bool>; 5],
}

impl Patch {
    /// Add `value` on top: a style object, a list of them, `undefined`, or `null`. A flag is on when its value is truthy.
    pub(super) fn add<'js>(&mut self, ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<()> {
        if value.is_undefined() || value.is_null() {
            return Ok(());
        }
        if let Some(list) = value.as_array() {
            for item in list.iter::<Value<'js>>() {
                self.add(ctx, &item?)?;
            }
            return Ok(());
        }
        let Some(object) = value.as_object() else {
            return Err(throw(
                ctx,
                ErrorClass::TypeError,
                "a style is an object or a list of objects",
            ));
        };
        color(ctx, object, "fg", &mut self.fg)?;
        color(ctx, object, "bg", &mut self.bg)?;
        color(ctx, object, "underlineColor", &mut self.underline_color)?;
        for ((name, _), flag) in FLAGS.iter().zip(&mut self.flags) {
            if let Some(value) = object.get::<_, Option<Coerced<bool>>>(*name)? {
                *flag = Some(value.0);
            }
        }
        Ok(())
    }

    /// The cell style, with each `#rrggbb` as an index of the 256 colors when `truecolor` is false.
    pub(super) fn style(&self, truecolor: bool) -> Style {
        let shown = |color: Option<Color>| match color {
            Some(Color::Rgb(rgb)) if !truecolor => Color::Index(indexed(rgb)),
            color => color.unwrap_or_default(),
        };
        let mut attributes = Attributes::NONE;
        for ((_, attribute), flag) in FLAGS.iter().zip(self.flags) {
            if flag == Some(true) {
                attributes |= *attribute;
            }
        }
        Style {
            fg: shown(self.fg),
            bg: shown(self.bg),
            underline_color: shown(self.underline_color),
            attributes,
        }
    }
}

/// The cell style of `value`, as [`Patch::add`] reads it.
pub(super) fn read<'js>(ctx: &Ctx<'js>, value: &Value<'js>, truecolor: bool) -> rquickjs::Result<Style> {
    let mut patch = Patch::default();
    patch.add(ctx, value)?;
    Ok(patch.style(truecolor))
}

/// Set `field` to the color of the field `name` of `object`, when it has one: a palette index from 0 to 255,
/// `#rrggbb`, or `reset`.
fn color<'js>(ctx: &Ctx<'js>, object: &Object<'js>, name: &str, field: &mut Option<Color>) -> rquickjs::Result<()> {
    let value: Value<'js> = object.get(name)?;
    if value.is_undefined() {
        return Ok(());
    }
    if let Some(index) = value
        .as_number()
        .filter(|number| number.fract() == 0.0)
        .and_then(whole)
        .and_then(|number| u8::try_from(number).ok())
    {
        *field = Some(Color::Index(index));
        return Ok(());
    }
    if let Some(text) = value.as_string() {
        let text = text.to_string()?;
        if text == "reset" {
            *field = Some(Color::Default);
            return Ok(());
        }
        if let Some(rgb) = hex(&text) {
            *field = Some(Color::Rgb(rgb));
            return Ok(());
        }
    }
    Err(throw(
        ctx,
        ErrorClass::TypeError,
        "a color is an index from 0 to 255, #rrggbb, or reset",
    ))
}

fn hex(text: &str) -> Option<Rgb> {
    let digits = text
        .strip_prefix('#')
        // External: `from_str_radix` takes a sign too.
        .filter(|digits| digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some(Rgb {
        red: channel(0)?,
        green: channel(2)?,
        blue: channel(4)?,
    })
}

/// The steps of the color cube of the 256-color palette, which starts at index 16.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// The nearest index of the color cube or of the grays to `rgb`.
fn indexed(rgb: Rgb) -> u8 {
    let parts = [rgb.red, rgb.green, rgb.blue].map(i32::from);
    let distance = |others: [i32; 3]| -> i32 {
        others
            .iter()
            .zip(parts)
            .map(|(other, part)| (other - part).pow(2))
            .sum()
    };
    let steps = parts.map(|part| {
        (0..CUBE.len())
            .min_by_key(|&step| (i32::from(CUBE[step]) - part).abs())
            .unwrap_or(0)
    });
    let gray = ((parts.iter().sum::<i32>() - 24 + 15) / 30).clamp(0, 23);
    let level = 8 + 10 * gray;
    let cube = distance(steps.map(|step| i32::from(CUBE[step])));
    let index = if cube <= distance([level; 3]) {
        16 + 36 * steps[0] + 6 * steps[1] + steps[2]
    } else {
        232 + usize::try_from(gray).unwrap_or(0)
    };
    u8::try_from(index).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests;
