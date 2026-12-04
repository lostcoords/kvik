use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder as _, Rgb, RgbImage};

use super::*;

#[test]
fn the_size_of_a_turned_photo_has_its_sides_swapped() {
    let exif_turned_90_degrees = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new(&mut jpeg);
    encoder.set_exif_metadata(exif_turned_90_degrees).unwrap();
    DynamicImage::ImageRgb8(RgbImage::from_pixel(40, 10, Rgb([10, 20, 30])))
        .write_with_encoder(encoder)
        .unwrap();
    assert_eq!(size(&jpeg).unwrap(), (10, 40));
}
