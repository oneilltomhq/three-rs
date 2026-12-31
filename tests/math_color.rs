//! Port of `three.js/test/unit/src/math/Color.tests.js`.
//!
//! three.js toggles a global `ColorManagement.enabled`; most of these tests set
//! it to `false`, which makes `setHex`/`setRGB`/`getHex` skip the transfer
//! function. The Rust port has no global: the colour space is an explicit
//! argument, so `ColorManagement.enabled = false` maps to
//! `ColorSpace::LinearSrgb` (identity) and `enabled = true` with an sRGB input
//! maps to `ColorSpace::Srgb`.
//!
//! The `setStyle*` tests are rows of one table. Skipped: `Color.NAMES` (the
//! table is private), `isColor`, `clone` (`Copy`), `toJSON`,
//! `iterable`, and the `toArray(array, offset)` sparse-array assertions.

mod support;

use support::EPS;
use three_rs::math::{Color, ColorSpace};

/// QUnit's `assert.numEqual`: tolerance 0.1.
#[track_caller]
fn num_equal(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.1, "{what}: {a} vs {b}");
}

fn hex_linear(hex: u32) -> Color {
    let mut c = Color::new(0.0, 0.0, 0.0);
    c.set_hex(hex, ColorSpace::LinearSrgb);
    c
}

#[test]
fn instancing() {
    // `new Color()` is white.
    let c = Color::default();
    assert!(c.r > 0.0 && c.g > 0.0 && c.b > 0.0);

    let c = Color::new(1.0, 1.0, 1.0);
    assert_eq!((c.r, c.g, c.b), (1.0, 1.0, 1.0));
}

#[test]
fn set_scalar() {
    let mut c = Color::default();
    c.set_scalar(0.5);
    assert_eq!((c.r, c.g, c.b), (0.5, 0.5, 0.5));
}

#[test]
fn set_hex() {
    let c = hex_linear(0xFA8072);
    assert_eq!(c.get_hex(ColorSpace::LinearSrgb), 0xFA8072);
    assert_eq!(c.r, 0xFA as f64 / 0xFF as f64);
    assert_eq!(c.g, 0x80 as f64 / 0xFF as f64);
    assert_eq!(c.b, 0x72 as f64 / 0xFF as f64);
}

#[test]
fn set_rgb() {
    let mut c = Color::default();

    c.set_rgb(0.3, 0.5, 0.7, ColorSpace::LinearSrgb);
    assert_eq!((c.r, c.g, c.b), (0.3, 0.5, 0.7), "srgb-linear");

    c.set_rgb(0.3, 0.5, 0.7, ColorSpace::Srgb);
    assert_eq!(
        (
            format!("{:.3}", c.r),
            format!("{:.3}", c.g),
            format!("{:.3}", c.b)
        ),
        ("0.073".into(), "0.214".into(), "0.448".into()),
        "srgb"
    );
}

#[test]
fn set_hsl() {
    let mut c = Color::default();
    c.set_hsl(0.75, 1.0, 0.25, ColorSpace::LinearSrgb);
    let hsl = c.get_hsl(ColorSpace::LinearSrgb);

    assert_eq!(hsl.h, 0.75);
    assert_eq!(hsl.s, 1.0);
    assert_eq!(hsl.l, 0.25);
}

#[test]
fn copy() {
    // 'teal' == 0x008080
    let a = hex_linear(0x008080);
    let mut b = Color::default();
    b.copy(&a);
    assert_eq!(b.r, 0.0);
    assert_eq!(b.g, 0x80 as f64 / 255.0);
    assert_eq!(b.b, 0x80 as f64 / 255.0);
}

#[test]
fn copy_srgb_to_linear() {
    let mut c = Color::default();
    let mut c2 = Color::default();
    c2.set_rgb(0.3, 0.5, 0.9, ColorSpace::LinearSrgb);
    c.copy_srgb_to_linear(&c2);
    num_equal(c.r, 0.09, "Red");
    num_equal(c.g, 0.25, "Green");
    num_equal(c.b, 0.81, "Blue");
}

#[test]
fn copy_linear_to_srgb() {
    let mut c = Color::default();
    let mut c2 = Color::default();
    c2.set_rgb(0.09, 0.25, 0.81, ColorSpace::LinearSrgb);
    c.copy_linear_to_srgb(&c2);
    num_equal(c.r, 0.3, "Red");
    num_equal(c.g, 0.5, "Green");
    num_equal(c.b, 0.9, "Blue");
}

#[test]
fn convert_srgb_to_linear() {
    let mut c = Color::default();
    c.set_rgb(0.3, 0.5, 0.9, ColorSpace::LinearSrgb);
    c.convert_srgb_to_linear();
    num_equal(c.r, 0.09, "Red");
    num_equal(c.g, 0.25, "Green");
    num_equal(c.b, 0.81, "Blue");
}

#[test]
fn convert_linear_to_srgb() {
    let mut c = Color::default();
    c.set_rgb(4.0, 9.0, 16.0, ColorSpace::LinearSrgb);
    c.convert_linear_to_srgb();
    num_equal(c.r, 1.82, "Red");
    num_equal(c.g, 2.58, "Green");
    num_equal(c.b, 3.29, "Blue");
}

#[test]
fn get_hex() {
    // 'red'
    let c = hex_linear(0xFF0000);
    assert_eq!(c.get_hex(ColorSpace::LinearSrgb), 0xFF0000);
}

#[test]
fn get_hex_string() {
    // 'tomato'
    let c = hex_linear(0xFF6347);
    assert_eq!(c.get_hex_string(ColorSpace::LinearSrgb), "ff6347");
}

#[test]
fn get_hsl() {
    let c = hex_linear(0x80ffff);
    let hsl = c.get_hsl(ColorSpace::LinearSrgb);

    assert_eq!(hsl.h, 0.5, "hue");
    assert_eq!(hsl.s, 1.0, "saturation");
    assert_eq!((hsl.l * 100.0).round() / 100.0, 0.75, "lightness");
}

#[test]
fn get_rgb() {
    // 'plum' == 0xDDA0DD, authored in sRGB with colour management on
    let mut c = Color::default();
    c.set_hex(0xDDA0DD, ColorSpace::Srgb);

    let t = c.get_rgb(ColorSpace::LinearSrgb);
    assert_eq!(format!("{:.3}", t.r), "0.723", "r (srgb-linear)");
    assert_eq!(format!("{:.3}", t.g), "0.352", "g (srgb-linear)");
    assert_eq!(format!("{:.3}", t.b), "0.723", "b (srgb-linear)");

    let t = c.get_rgb(ColorSpace::Srgb);
    assert_eq!(
        format!("{:.3}", t.r),
        format!("{:.3}", 221.0 / 255.0),
        "r (srgb)"
    );
    assert_eq!(
        format!("{:.3}", t.g),
        format!("{:.3}", 160.0 / 255.0),
        "g (srgb)"
    );
    assert_eq!(
        format!("{:.3}", t.b),
        format!("{:.3}", 221.0 / 255.0),
        "b (srgb)"
    );
}

#[test]
fn get_style() {
    let mut c = Color::default();
    c.set_hex(0xDDA0DD, ColorSpace::Srgb); // 'plum'
    assert_eq!(c.get_style(), "rgb(221,160,221)", "style: srgb");
}

#[test]
fn offset_hsl() {
    // 'hsl(120,50%,50%)' with colour management off
    let mut a = Color::default();
    a.set_hsl(120.0 / 360.0, 0.5, 0.5, ColorSpace::LinearSrgb);
    let b = Color::new(0.36, 0.84, 0.648);

    a.offset_hsl(0.1, 0.1, 0.1);

    support::close(a.r, b.r, EPS, "Check r");
    support::close(a.g, b.g, EPS, "Check g");
    support::close(a.b, b.b, EPS, "Check b");
}

#[test]
fn add() {
    let mut a = hex_linear(0x0000FF);
    let b = hex_linear(0xFF0000);
    let c = hex_linear(0xFF00FF);

    a.add(&b);
    assert!(a.equals(&c), "Check new value");
}

#[test]
fn add_colors() {
    let a = hex_linear(0x0000FF);
    let b = hex_linear(0xFF0000);
    let c = hex_linear(0xFF00FF);
    let mut d = Color::default();

    d.add_colors(&a, &b);
    assert!(d.equals(&c));
}

#[test]
fn add_scalar() {
    let mut a = Color::new(0.1, 0.0, 0.0);
    let b = Color::new(0.6, 0.5, 0.5);

    a.add_scalar(0.5);
    assert!(a.equals(&b), "Check new value");
}

#[test]
fn sub() {
    let mut a = hex_linear(0x0000CC);
    let b = hex_linear(0xFF0000);
    let c = hex_linear(0x0000AA);

    a.sub(&b);
    assert_eq!(
        a.get_hex(ColorSpace::LinearSrgb),
        0xCC,
        "Difference too large"
    );

    a.sub(&c);
    assert_eq!(a.get_hex(ColorSpace::LinearSrgb), 0x22, "Difference fine");
}

#[test]
fn multiply() {
    let mut a = Color::new(1.0, 0.0, 0.5);
    let b = Color::new(0.5, 1.0, 0.5);
    let c = Color::new(0.5, 0.0, 0.25);

    a.multiply(&b);
    assert!(a.equals(&c), "Check new value");
}

#[test]
fn multiply_scalar() {
    let mut a = Color::new(0.25, 0.0, 0.5);
    let b = Color::new(0.5, 0.0, 1.0);

    a.multiply_scalar(2.0);
    assert!(a.equals(&b), "Check new value");
}

#[test]
fn lerp() {
    let mut c = Color::default();
    let c2 = Color::default(); // white
    c.set_rgb(0.0, 0.0, 0.0, ColorSpace::LinearSrgb);
    c.lerp(&c2, 0.2);
    assert_eq!((c.r, c.g, c.b), (0.2, 0.2, 0.2));
}

#[test]
fn lerp_colors() {
    let a = Color::new(0.0, 0.0, 0.0);
    let b = Color::new(1.0, 1.0, 1.0);
    let mut c = Color::default();

    c.lerp_colors(&a, &b, 0.25);
    assert_eq!((c.r, c.g, c.b), (0.25, 0.25, 0.25));
}

#[test]
fn lerp_hsl() {
    let hex = |c: &Color| c.get_hex(ColorSpace::LinearSrgb);

    let mut c = Color::new(1.0, 0.0, 0.0);
    c.lerp_hsl(&Color::new(0.0, 1.0, 0.0), 0.5);
    assert_eq!(hex(&c), 0xffff00, "Red to green passes through yellow");

    let mut white = Color::new(1.0, 1.0, 1.0);
    white.lerp_hsl(&Color::new(0.0, 0.0, 1.0), 0.5);
    assert_eq!(hex(&white), 0x9f9fdf, "White to blue keeps the hue of blue");

    let mut blue = Color::new(0.0, 0.0, 1.0);
    blue.lerp_hsl(&Color::new(0.5, 0.5, 0.5), 0.5);
    assert_eq!(hex(&blue), 0x4040bf, "Blue to gray keeps the hue of blue");

    let mut gray = Color::new(0.2, 0.2, 0.2);
    gray.lerp_hsl(&Color::new(0.6, 0.6, 0.6), 0.5);
    assert!(
        gray.r == gray.g && gray.g == gray.b,
        "Gray to gray stays gray"
    );
}

#[test]
fn equals() {
    let mut a = Color::new(0.5, 0.0, 1.0);
    let b = Color::new(0.5, 1.0, 0.0);

    assert_eq!(a.r, b.r, "Components: r is equal");
    assert_ne!(a.g, b.g, "Components: g is not equal");
    assert_ne!(a.b, b.b, "Components: b is not equal");

    assert!(!a.equals(&b), "equals(): a not equal b");
    assert!(!b.equals(&a), "equals(): b not equal a");

    a.copy(&b);
    assert_eq!(a.r, b.r);
    assert_eq!(a.g, b.g);
    assert_eq!(a.b, b.b);

    assert!(a.equals(&b), "equals() after copy(): a equals b");
    assert!(b.equals(&a), "equals() after copy(): b equals a");
}

#[test]
fn from_array() {
    let mut a = Color::default();
    let array = [0.5, 0.6, 0.7, 0.0, 1.0, 0.0];

    a.from_array(&array, 0);
    assert_eq!((a.r, a.g, a.b), (0.5, 0.6, 0.7), "No offset");

    a.from_array(&array, 3);
    assert_eq!((a.r, a.g, a.b), (0.0, 1.0, 0.0), "With offset");
}

#[test]
fn to_array() {
    let (r, g, b) = (0.5, 1.0, 0.0);
    let a = Color::new(r, g, b);
    assert_eq!(a.to_array(), [r, g, b]);
}

#[test]
fn copy_hex() {
    let c2 = hex_linear(0xF5FFFA);
    let mut c = Color::default();
    c.copy(&c2);
    assert_eq!(
        c.get_hex(ColorSpace::LinearSrgb),
        c2.get_hex(ColorSpace::LinearSrgb)
    );
}

#[test]
fn set_with_num() {
    let mut c = Color::default();
    c.set_hex(0xFF0000, ColorSpace::LinearSrgb);
    assert_eq!((c.r, c.g, c.b), (1.0, 0.0, 0.0));
}

#[test]
fn set_hsl_red() {
    // the 'hsl(360,100%,50%)' expectation, via set_hsl
    let mut c = Color::default();
    c.set_hsl(1.0, 1.0, 0.5, ColorSpace::LinearSrgb);
    assert_eq!((c.r, c.g, c.b), (1.0, 0.0, 0.0));
}

#[test]
fn set_style() {
    let aliceblue = Some([240.0 / 255.0, 248.0 / 255.0, 1.0]);
    let red = Some([1.0, 0.0, 0.0]);
    let navy = Some([8.0 / 255.0, 25.0 / 255.0, 178.0 / 255.0]);
    for (style, want) in [
        ("rgb(8,25,178)", navy),
        ("rgba(8,25,178,200)", navy),
        ("rgb( 255 , 0,   0 )", red),
        ("rgb(300,0,0)", red),
        ("rgba( 100% ,50%  ,  10%, 0.5 )", Some([1.0, 0.5, 0.1])),
        ("rgb(100%,50.5%,10.25%)", Some([1.0, 0.505, 0.1025])),
        ("hsl(360,100.0%,50.0%)", red),
        ("hsla( 360,  100% , 50%,  .5 )", red),
        ("hsl(-120,100%,50%)", Some([0.0, 0.0, 1.0])),
        ("#F8A", Some([1.0, 136.0 / 255.0, 170.0 / 255.0])),
        (
            "#F8ABC1",
            Some([248.0 / 255.0, 171.0 / 255.0, 193.0 / 255.0]),
        ),
        ("aliceblue", aliceblue),
        ("AliceBlue", aliceblue),
        // None of these is a colour to three.
        ("", None),
        ("#12345", None),
        ("#ff000080", None),
        ("#\u{e9}", None),
        ("rgb(1,2)", None),
        ("rgb(1%,2,3)", None),
        ("rgb(1.5,2,3)", None),
        ("rgb(-1,2,3)", None),
        ("rgb(255 0 0)", None),
        ("rgba(1,2,3,x)", None),
        ("hsl(--1,1%,1%)", None),
        ("url(#a)", None),
        ("nocolor", None),
    ] {
        let mut c = Color::new(0.25, 0.5, 0.75);
        c.set_style(style, ColorSpace::LinearSrgb);
        assert_eq!(c.to_array(), want.unwrap_or([0.25, 0.5, 0.75]), "{style}");
    }
    let mut c = Color::default();
    c.set_color_name("yellowgreen", ColorSpace::Srgb);
    assert_eq!(c, Color::from_hex(0x9acd32));
}
