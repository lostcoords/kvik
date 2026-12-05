use super::*;

#[test]
fn indexed_picks_the_nearest_cube_color_or_gray() {
    let rgb = |red, green, blue| Rgb { red, green, blue };
    assert_eq!(indexed(rgb(0, 0, 0)), 16);
    assert_eq!(indexed(rgb(255, 255, 255)), 231);
    assert_eq!(indexed(rgb(255, 0, 0)), 196);
    assert_eq!(indexed(rgb(0x80, 0x80, 0x80)), 244);
    assert_eq!(indexed(rgb(0x35, 0x5c, 0x4a)), 239);
}
