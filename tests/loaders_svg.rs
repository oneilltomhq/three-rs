//! `SvgLoader` against three.js' own `SVGLoader`.
//!
//! No GPU: `parse()` is CPU work. `tests/text_loaders/svg.json` is written by
//! `tests/text_loaders/gen_svg.mjs`, which runs three's loader in Chrome over
//! every SVG in the vendor tree and over inputs that exercise its quirks.
//! Points and stroke vertices are compared bit for bit as `f32`.
//!
//! Regenerate with `node tests/text_loaders/gen_svg.mjs` after a vendor bump.

use serde_json::{json, Value};
use three_rs::core::BufferGeometry;
use three_rs::extras::{Curve, FillRule};
use three_rs::loaders::{
    StrokeBuffers, StrokeLineCap, StrokeLineJoin, SvgLoader, SvgPath, SvgStyle, SvgUnit,
};
use three_rs::math::Vector2;
use three_rs::testing::three_js_dir;
use three_rs::textures::Wrapping;

fn oracle(part: &str) -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/text_loaders/svg.json");
    let text = std::fs::read_to_string(path).expect("the oracle is in the tree");
    let mut oracle: Value = serde_json::from_str(&text).expect("the oracle is JSON");
    oracle[part].take()
}

/// The count and FNV-1a 64 of a `Float32Array`, as `gen_svg.mjs` has them.
fn digest(values: impl IntoIterator<Item = f32>) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut count = 0;
    for value in values {
        // JavaScript has one NaN.
        let bits = if value.is_nan() {
            0x7fc0_0000
        } else {
            value.to_bits()
        };
        for byte in bits.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        count += 1;
    }
    format!("{count} {hash:016x}")
}

fn digest_points(points: &[Vector2]) -> String {
    digest(points.iter().flat_map(|p| [p.x as f32, p.y as f32]))
}

fn digest_stroke(geometry: Option<BufferGeometry>) -> Value {
    let Some(geometry) = geometry else {
        return Value::Null;
    };
    let array = |name| geometry.get_attribute(name).unwrap().array().clone();
    assert!(array("normal").chunks(3).all(|n| n == [0.0, 0.0, 1.0]));
    json!(digest([array("position"), array("uv")].concat()))
}

#[track_caller]
fn check_numbers(case: &str, got: &[f64], want: &Value) {
    let want: Vec<f64> = want
        .as_array()
        .unwrap_or_else(|| panic!("{case}: {want}"))
        .iter()
        .map(|value| value.as_f64().unwrap_or(f64::NAN))
        .collect();
    let is_close = |(a, b): (&f64, &f64)| {
        (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-10 * b.abs().max(1.0)
    };
    let same = got.len() == want.len() && got.iter().zip(&want).all(is_close);
    assert!(same, "{case}: {got:?} is not {want:?}");
}

/// A browser writes the colours and URLs of a `style` in a notation of its
/// own; what they come to is checked as the material.
fn check_string(case: &str, got: Option<&str>, want: Option<&str>) {
    let is_rewritten =
        want.is_some_and(|want| want.starts_with("rgb(") || want.starts_with("url("));
    assert!(
        got == want || is_rewritten,
        "{case}: {got:?} is not {want:?}"
    );
}

fn check_style(case: &str, style: &SvgStyle, want: &Value) {
    let string = |name: &str, default| want[name].as_str().or(default);
    let number = |name: &str, default: f64| want[name].as_f64().unwrap_or(default);
    let black = Some("#000");
    check_string(case, Some(&style.color), string("color", black));
    check_string(case, Some(&style.fill), string("fill", black));
    check_string(case, style.stroke.as_deref(), string("stroke", None));
    check_string(
        case,
        style.visibility.as_deref(),
        string("visibility", None),
    );
    check_string(case, style.display.as_deref(), string("display", None));
    let got = [
        style.fill_opacity,
        style.stroke_opacity,
        style.stroke_miter_limit,
        style.opacity.unwrap_or(-1.0),
    ];
    let want_numbers = [
        number("fillOpacity", 1.0),
        number("strokeOpacity", 1.0),
        number("strokeMiterLimit", 4.0),
        number("opacity", -1.0),
    ];
    // Chrome keeps six digits of a number in a `style`.
    let close = got
        .iter()
        .zip(want_numbers)
        .all(|(a, b)| (a - b).abs() <= 1e-5 * b.abs());
    assert!(close, "{case}: {got:?} is not {want_numbers:?}");
    let join = match string("strokeLineJoin", None) {
        Some("round") => StrokeLineJoin::Round,
        Some("bevel") => StrokeLineJoin::Bevel,
        Some("miter-clip") => StrokeLineJoin::MiterClip,
        _ => StrokeLineJoin::Miter,
    };
    assert_eq!(style.stroke_line_join, join, "{case}");
    let cap = match string("strokeLineCap", None) {
        Some("round") => StrokeLineCap::Round,
        Some("square") => StrokeLineCap::Square,
        _ => StrokeLineCap::Butt,
    };
    assert_eq!(style.stroke_line_cap, cap, "{case}");
    let is_even_odd = string("fillRule", None) == Some("evenodd");
    assert_eq!(style.fill_rule == FillRule::EvenOdd, is_even_odd, "{case}");
}

fn check_fill(case: &str, path: &SvgPath, want: &Value) {
    let Some(material) = path.create_fill_material() else {
        assert!(want.is_null(), "{case}: no fill");
        return;
    };
    let opacity = want["opacity"].as_f64().expect(case);
    assert!((material.opacity - opacity).abs() < 1e-5, "{case}: opacity");
    let want = &want["map"];
    let Some(map) = &material.map else {
        assert!(want.is_null(), "{case}: no gradient");
        return;
    };
    check_numbers(case, &map.matrix().elements, &want["matrix"]);
    let map = map.borrow();
    assert_eq!(json!([map.width, map.height]), want["size"], "{case}");
    assert_eq!(json!(map.generate_mipmaps), want["mipmaps"], "{case}");
    let wrap = match map.wrap_s {
        Wrapping::Repeat => 1000,
        Wrapping::ClampToEdge => 1001,
        Wrapping::MirroredRepeat => 1002,
    };
    assert_eq!(json!(wrap), want["wrap"], "{case}");

    let step = if map.height == 1 { 5 } else { 1009 };
    let pixels = map.data.as_ref().unwrap().chunks(4).step_by(step);
    let want: Vec<u8> = serde_json::from_value(want["pixels"].clone()).unwrap();
    for (i, (got, want)) in pixels.zip(want.chunks(4)).enumerate() {
        // A canvas holds its colours times their alpha, which costs them
        // precision where that is low.
        let tolerance = 1 + 255 / u16::from(want[3].max(1));
        let close = |c: usize| u16::from(got[c].abs_diff(want[c])) <= tolerance;
        let transparent = got[3] == 0 && want[3] == 0;
        assert!(
            transparent || ((0..3).all(close) && got[3].abs_diff(want[3]) <= 1),
            "{case}: pixel {} is {got:?}, not {want:?}",
            i * step
        );
    }
}

fn check_paths(case: &str, paths: &[SvgPath], want: &Value) {
    let want = want.as_array().unwrap();
    assert_eq!(paths.len(), want.len(), "{case}: paths");
    for (i, (path, want)) in paths.iter().zip(want).enumerate() {
        let case = format!("{case} #{i}");
        check_style(&case, &path.style, &want["style"]);
        check_numbers(&case, &path.path.color.to_array(), &want["color"]);
        let identity = json!([1, 0, 0, 0, 1, 0, 0, 0, 1]);
        let transform = Some(&want["transform"]).filter(|transform| !transform.is_null());
        check_numbers(
            &case,
            &path.transform.elements,
            transform.unwrap_or(&identity),
        );
        check_fill(&case, path, &want["fill"]);
        match path.create_stroke_material() {
            None => assert!(want["stroke"].is_null(), "{case}: no stroke"),
            Some(material) => {
                check_numbers(&case, &material.color.to_array(), &want["stroke"]["color"]);
                let opacity = want["stroke"]["opacity"].as_f64().unwrap();
                assert!((material.opacity - opacity).abs() < 1e-5, "{case}: opacity");
            }
        }

        // Only then can the strokes be the same.
        let width = u64::from_str_radix(want["strokeWidth"].as_str().unwrap(), 16).unwrap();
        let mut style = path.style.clone();
        style.stroke_width = f64::from_bits(width);
        let difference = (path.style.stroke_width - style.stroke_width).abs();
        assert!(difference <= 1e-5 * style.stroke_width, "{case}: width");

        let sub_paths: Vec<Value> = path
            .path
            .sub_paths
            .iter()
            .map(|sub_path| {
                let points = sub_path.get_points(12);
                let stroke = SvgLoader::points_to_stroke(&points, &style, 12, 0.001);
                let is_closed = sub_path.curve_path.auto_close;
                json!([is_closed, digest_points(&points), digest_stroke(stroke)])
            })
            .collect();
        assert_eq!(json!(sub_paths), want["subPaths"], "{case}: sub-paths");
        let shapes: Vec<[usize; 2]> = path
            .to_shapes()
            .iter()
            .map(|shape| [shape.path.curve_path.curves.len(), shape.holes.len()])
            .collect();
        assert_eq!(json!(shapes), want["shapes"], "{case}: shapes");
    }
}

#[test]
fn the_vendor_files_match_three() {
    let dir = three_js_dir().join("examples/models/svg");
    for (name, want) in oracle("files").as_object().unwrap() {
        let data = SvgLoader::new().load(dir.join(name)).unwrap();
        check_paths(name, &data.paths, want);
    }
}

#[test]
fn synthetic_files_match_three() {
    for (name, want) in oracle("synthetic").as_object().unwrap() {
        let mut loader = SvgLoader::new();
        loader.default_unit = match want["unit"].as_str() {
            Some("mm") => SvgUnit::Mm,
            Some("in") => SvgUnit::In,
            _ => SvgUnit::Px,
        };
        loader.default_dpi = want["dpi"].as_f64().unwrap_or(90.0);
        let data = loader
            .parse(want["text"].as_str().unwrap())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        check_paths(name, &data.paths, &want["paths"]);
    }
}

#[test]
fn strokes_match_three() {
    for (name, want) in oracle("strokes").as_object().unwrap() {
        let points: Vec<f64> = serde_json::from_value(want["points"].clone()).unwrap();
        let points: Vec<_> = points.chunks(2).map(|p| Vector2::new(p[0], p[1])).collect();
        for (key, want) in want["strokes"].as_object().unwrap() {
            let words: Vec<&str> = key.split(' ').collect();
            let style = SvgStyle {
                stroke_line_join: match words[0] {
                    "miter-clip" => StrokeLineJoin::MiterClip,
                    "round" => StrokeLineJoin::Round,
                    "bevel" => StrokeLineJoin::Bevel,
                    _ => StrokeLineJoin::Miter,
                },
                stroke_line_cap: match words[1] {
                    "round" => StrokeLineCap::Round,
                    "square" => StrokeLineCap::Square,
                    _ => StrokeLineCap::Butt,
                },
                stroke_width: words[2].parse().unwrap(),
                stroke_miter_limit: words[3].parse().unwrap(),
                ..Default::default()
            };
            let got = digest_stroke(SvgLoader::points_to_stroke(&points, &style, 5, 0.001));
            assert_eq!(got, *want, "{name}: {key}");
        }
    }
}

#[test]
fn strokes_append_to_buffers() {
    let points = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)].map(|(x, y)| Vector2::new(x, y));
    let style = SvgStyle::default();
    let stroke = |buffers: Option<&mut StrokeBuffers>, offset| {
        SvgLoader::points_to_stroke_with_buffers(&points, &style, 12, 0.001, buffers, offset)
    };
    let mut once = StrokeBuffers::default();
    let count = stroke(Some(&mut once), 0);
    // Three to a vertex, as three counts them.
    assert_eq!(count, once.vertices.len());
    assert_eq!(stroke(None, 0), count);

    let mut twice = once.clone();
    stroke(Some(&mut twice), count / 3);
    assert_eq!(twice.vertices, once.vertices.repeat(2));
    assert_eq!(twice.normals, once.normals.repeat(2));
    assert_eq!(twice.uvs, once.uvs.repeat(2));
}

#[test]
fn a_path_keeps_its_element() {
    let data = SvgLoader::new()
        .parse("<svg><path id=\"a\" class=\"b\" d=\"M0 0h1\"/></svg>")
        .unwrap();
    let node = &data.paths[0].node;
    assert_eq!(node.name, "path");
    assert_eq!(node.attribute("id"), Some("a"));
    assert_eq!(node.attribute("fill"), None);
}
