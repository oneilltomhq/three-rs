//! The dashed line programs against three.js' own WGSL: `LineDashedNodeMaterial`
//! on a `Line`, and `Line2NodeMaterial( { dashed: true } )` in screen space and
//! in world units. No GPU: this reads the generated WGSL.
//!
//! No three.js example dashes on its first frame (`webgpu_lines_fat` and
//! `webgpu_lines_fat_wireframe` keep `dashed` behind a GUI toggle), so the
//! fixtures in `tests/fixtures/line_dashes/` are the modules of
//! `node tools/dump-webgpu.mjs line_dashes --html tools/dump-pages/line_dashes.html`
//! at r188, verbatim, named by the material's name on that page.
//!
//! The vertex `main` is compared in full and the fragment `main` from its first
//! statement, with every temporary, uniform, varying and function renumbered
//! by first appearance on both sides, as `tests/nodes_line2_world_units.rs`
//! does and for the reasons it gives.

use std::collections::HashMap;

use three_rs::addons::lines::{Line2, LineGeometry};
use three_rs::core::AttributeDesc;
use three_rs::core::{BufferAttribute, BufferGeometry};
use three_rs::materials::{setup, MeshBasicNodeMaterial, SetupContext};
use three_rs::math::Color;
use three_rs::nodes::tsl::uniform_value;
use three_rs::nodes::{NodeBuilder, NodeProgram, Type};
use three_rs::objects::Line;

const POINTS: [f32; 12] = [
    -10.0, 0.0, 0.0, -4.0, 3.0, 0.0, 2.0, -3.0, 0.0, 10.0, 0.0, 0.0,
];
const COLORS: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0];

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/line_dashes/{name}.wgsl",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn build(material: &MeshBasicNodeMaterial, geometry_attributes: Vec<AttributeDesc>) -> NodeProgram {
    let vertex_color_size = geometry_attributes
        .iter()
        .find(|attribute| attribute.name == "color")
        .map_or(0, |attribute| attribute.item_size);
    let flow = setup(
        material,
        &SetupContext {
            vertex_color_size,
            geometry_attributes,
            ..SetupContext::default()
        },
        None,
    );
    NodeBuilder::new().build(&flow)
}

/// The page's `hairline()`: a `Line` with `position`, `color` and the
/// `lineDistance` that `computeLineDistances()` adds.
fn hairline(material: &MeshBasicNodeMaterial) -> NodeProgram {
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(POINTS.to_vec(), 3));
    geometry.set_attribute("color", BufferAttribute::new(COLORS.to_vec(), 3));
    let line = Line::new(std::rc::Rc::new(geometry), material.clone());
    Line::compute_line_distances(&line);
    let node = line.borrow();
    let geometry = node.payload.geometry().expect("a line has a geometry");
    build(material, geometry.attribute_descs())
}

/// The page's `fat()`: a `Line2` after `computeLineDistances()`.
fn fat(material: &MeshBasicNodeMaterial) -> NodeProgram {
    let mut geometry = LineGeometry::new();
    geometry.set_positions(&POINTS);
    geometry.set_colors(&COLORS);
    let line = Line2::new(&geometry, material.clone());
    Line2::compute_line_distances(&line);
    let node = line.borrow();
    let geometry = node.payload.geometry().expect("a fat line has a geometry");
    build(material, geometry.attribute_descs())
}

/// The page's `nodes()`: all four dash inputs as uniform nodes.
fn with_nodes(mut material: MeshBasicNodeMaterial) -> MeshBasicNodeMaterial {
    material.offset_node = Some(uniform_value(Type::F32, vec![0.25]));
    material.dash_scale_node = Some(uniform_value(Type::F32, vec![2.0]));
    material.dash_size_node = Some(uniform_value(Type::F32, vec![1.5]));
    material.gap_size_node = Some(uniform_value(Type::F32, vec![0.5]));
    material
}

fn white() -> Color {
    Color::from_hex(0xffffff)
}

fn fat_dashed() -> MeshBasicNodeMaterial {
    let mut material = MeshBasicNodeMaterial::line2(white());
    material.linewidth = 5.0;
    material.dashed = true;
    material
}

/// Three declares a value it reads twice where it is first read, as `let
/// nodeConstN`, and reuses the name in a sibling scope; the port hoists a
/// `var<private> nodeVarN` per value, or writes a uniform member out again
/// (`docs/nodes.md` §8). So each `let` becomes a name of its own from its line
/// on, and one that only renames a uniform member is folded into its readers.
fn scope_lets(lines: &[&str]) -> Vec<String> {
    let mut names: HashMap<String, String> = HashMap::new();
    let mut fresh = 0;
    let mut out = Vec::new();
    for line in lines {
        let mut line = line.to_string();
        let declared = line
            .trim_start()
            .strip_prefix("let ")
            .and_then(|rest| rest.split_once(" = "))
            .map(|(name, value)| (name.to_string(), value.trim_end_matches(';').to_string()));
        if let Some((name, value)) = &declared {
            let is_member = value.starts_with("object.nodeUniform")
                && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
            if is_member {
                names.insert(name.clone(), value.clone());
                continue;
            }
            // The value may read the name's previous holder.
            for (from, to) in &names {
                line = line.replacen(
                    &format!("= {value}"),
                    &format!("= {}", value.replace(from, to)),
                    1,
                );
            }
            fresh += 1;
            let unique = format!("nodeConst7777{fresh}");
            line = line.replacen(&format!("let {name} "), &format!("let {unique} "), 1);
            names.insert(name.clone(), unique);
            out.push(line);
            continue;
        }
        // Longest first, so `nodeConst1` does not rewrite part of `nodeConst12`.
        let mut ordered: Vec<_> = names.iter().collect();
        ordered.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
        for (from, to) in ordered {
            line = line
                .replace(&format!("{from} "), &format!("{to} "))
                .replace(&format!("{from}."), &format!("{to}."))
                .replace(&format!("{from};"), &format!("{to};"));
        }
        out.push(line);
    }
    out
}

/// [`scope_lets`], then fold `nodeConstN` / `nodeVarN` into one `tmpN`
/// namespace, renumber every counter by first appearance, drop `let`, and
/// drop blank lines.
fn canonical(lines: &[&str]) -> Vec<String> {
    let mut out = scope_lets(lines)
        .iter()
        .map(|line| line.trim_end())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .replace("nodeVarying", "VARYING")
        .replace("nodeConst", "tmp9999")
        .replace("nodeVar", "tmp")
        .replace("VARYING", "nodeVarying")
        .replace("let ", "")
        // Three's `VERTEX_` sub-build prefix (`docs/nodes.md` §8).
        .replace("VERTEX_v_", "v_");
    for prefix in ["nodeUniform", "nodeVarying", "tmp", "fn"] {
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut result = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(at) = rest.find(prefix) {
            result.push_str(&rest[..at]);
            let after = &rest[at + prefix.len()..];
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() {
                result.push_str(prefix);
                rest = after;
                continue;
            }
            let next = seen.len();
            let n = *seen.entry(digits.clone()).or_insert(next);
            result.push_str(&format!("{prefix}{n}"));
            rest = &after[digits.len()..];
        }
        result.push_str(rest);
        out = result;
    }
    out.lines().map(str::to_string).collect()
}

/// The lines of `main`, from its signature to the closing brace.
fn main_of(wgsl: &str) -> Vec<&str> {
    wgsl.lines()
        .skip_while(|line| !line.starts_with("fn main("))
        .take_while(|line| *line != "}")
        .collect()
}

#[track_caller]
fn assert_main(port: &str, three: &str, what: &str) {
    let (port, three) = (canonical(&main_of(port)), canonical(&main_of(three)));
    if port == three {
        return;
    }
    let mut report = String::new();
    for (i, (a, b)) in port.iter().zip(&three).enumerate() {
        if a != b && report.lines().count() < 18 {
            report.push_str(&format!(
                "line {}:\n  port : {a:?}\n  three: {b:?}\n",
                i + 1
            ));
        }
    }
    report.push_str(&format!(
        "lines: port {} three {}\n",
        port.len(),
        three.len()
    ));
    panic!(
        "{what} differs from three.js\n{report}\n{}",
        port.join("\n")
    );
}

#[track_caller]
fn assert_program(program: &NodeProgram, name: &str) {
    assert_main(
        &program.vertex_wgsl,
        &fixture(&format!("{name}.vert")),
        &format!("{name} vertex main"),
    );
    // Without the signature: the port numbers `@location`s in its own
    // varying order (`docs/nodes.md` §8, "Builtins before varyings"), and the
    // body names each varying where it reads it.
    let body =
        |wgsl: &str| wgsl[wgsl.find("fn main(").expect("main")..].replacen("fn main(", "", 1);
    let body = |wgsl: &str| {
        let main = body(wgsl);
        format!("fn main(\n{}", &main[main.find("// flow").expect("flow")..])
    };
    assert_main(
        &body(&program.fragment_wgsl),
        &body(&fixture(&format!("{name}.frag"))),
        &format!("{name} fragment main"),
    );
}

/// `new LineDashedNodeMaterial( { vertexColors: true, scale: 2, dashSize: 1,
/// gapSize: 1 } )`, `webgpu_lines_fat`'s `matLineDashed`. `dashOffset` is 0,
/// so the offset is three's literal `0.0`.
#[test]
fn line_dashed_matches_three() {
    let mut material = MeshBasicNodeMaterial::line_dashed(white());
    material.vertex_colors = true;
    material.scale = 2.0;
    material.dash_size = 1.0;
    material.gap_size = 1.0;
    assert_program(&hairline(&material), "dashed");
}

#[test]
fn line_dashed_with_nodes_matches_three() {
    let material = with_nodes(MeshBasicNodeMaterial::line_dashed(white()));
    assert_program(&hairline(&material), "dashedNodes");
}

/// Screen space with `alphaToCoverage` (the default) and per-end colours.
#[test]
fn fat_dashed_matches_three() {
    let mut material = fat_dashed();
    material.vertex_colors = true;
    material.scale = 2.0;
    material.dash_size = 1.0;
    material.gap_size = 1.0;
    assert_program(&fat(&material), "fatDashed");
}

#[test]
fn fat_dashed_without_alpha_to_coverage_matches_three() {
    let mut material = fat_dashed();
    material.alpha_to_coverage = false;
    assert_program(&fat(&material), "fatDashedCut");
}

/// World units: no cap extension in the vertex stage, and no distance test
/// in the fragment stage. `alphaToCoverage` changes nothing there, which is
/// why the page's `fatDashedWorldCut` shares this program in three's dump.
#[test]
fn fat_dashed_world_units_matches_three() {
    let mut material = fat_dashed();
    material.linewidth = 0.5;
    material.world_units = true;
    let program = fat(&material);
    assert_program(&program, "fatDashedWorld");

    material.alpha_to_coverage = false;
    let cut = fat(&material);
    assert_eq!(cut.vertex_wgsl, program.vertex_wgsl);
    assert_eq!(cut.fragment_wgsl, program.fragment_wgsl);
}

#[test]
fn fat_dashed_with_nodes_matches_three() {
    assert_program(&fat(&with_nodes(fat_dashed())), "fatDashedNodes");
}

/// A non-zero `dashOffset` is the `materialLineDashOffset` uniform; zero is
/// a literal, so the two are different programs, as in three.
#[test]
fn dash_offset_is_a_uniform_only_when_set() {
    let mut material = MeshBasicNodeMaterial::line_dashed(white());
    let without = hairline(&material).fragment_wgsl;
    assert!(without.contains("+ 0.0 )"), "{without}");
    material.dash_offset = 0.5;
    let with = hairline(&material).fragment_wgsl;
    assert!(!with.contains("+ 0.0 )"), "{with}");
    assert_ne!(with, without);
}
