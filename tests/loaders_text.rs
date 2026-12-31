//! `MtlLoader`, `StlLoader`, `XyzLoader`, `GcodeLoader`, `PcdLoader` and
//! `VtkLoader` against three.js' own classes.
//!
//! No GPU: `parse()` is CPU work. `tests/text_loaders/oracle.json` is written
//! by `tests/text_loaders/gen.mjs`, which runs three's loaders under node over
//! every file of their formats in the vendor tree and over inputs that
//! exercise upstream's quirks. Attributes are compared bit for bit.
//!
//! Regenerate with `node tests/text_loaders/gen.mjs` after a vendor bump.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::{json, Value};
use three_rs::core::{BufferGeometry, TypedArray};
use three_rs::loaders::{
    GcodeLoader, Loader, LoaderSettings, LoadingManager, MtlLoader, MtlMaterialOptions, PcdLoader,
    Stl, StlLoader, VtkLoader, XyzLoader,
};
use three_rs::materials::{MeshBasicNodeMaterial, Side};
use three_rs::math::ColorSpace;
use three_rs::objects::Payload;
use three_rs::testing::three_js_dir;
use three_rs::textures::Wrapping;
use three_rs::{Error, ObjectRef, Texture};

fn oracle(format: &str) -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/text_loaders/oracle.json"
    );
    let text = std::fs::read_to_string(path).expect("the oracle is in the tree");
    let mut oracle: Value = serde_json::from_str(&text).expect("the oracle is JSON");
    oracle[format].take()
}

fn cases<'a>(oracle: &'a Value, kind: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    oracle[kind].as_object().unwrap().iter()
}

fn model(name: &str) -> PathBuf {
    three_js_dir().join("examples/models").join(name)
}

fn text(case: &Value) -> &str {
    case["text"].as_str().unwrap()
}

/// A synthetic input, which the oracle holds as text or as hex.
fn input(case: &Value) -> Vec<u8> {
    let Some(hex) = case["hex"].as_str() else {
        return text(case).as_bytes().to_vec();
    };
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

// FNV-1a 64 over bytes, as `gen.mjs` computes it.
fn fnv1a64(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

fn check_geometry(case: &str, geometry: &BufferGeometry, want: &Value) {
    let attributes: serde_json::Map<String, Value> = geometry
        .attributes()
        .map(|(name, attribute)| {
            // An integer attribute's words are its own.
            let words: Vec<u32> = match &*attribute.data() {
                TypedArray::I32(values) => values.iter().map(|&v| v as u32).collect(),
                _ => attribute.array().iter().map(|v| v.to_bits()).collect(),
            };
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            let head = &words[..words.len().min(12)];
            let value = json!({
                "count": attribute.count(),
                "hash": fnv1a64(&bytes),
                "head": head,
            });
            (name.to_string(), value)
        })
        .collect();
    assert_eq!(
        Value::Object(attributes),
        want["attributes"],
        "{case}: attributes"
    );

    let groups: Vec<[usize; 3]> = geometry
        .groups
        .iter()
        .map(|g| [g.start, g.count, g.material_index])
        .collect();
    assert_eq!(json!(groups), want["groups"], "{case}: groups");
}

#[test]
fn xyz_matches_three() {
    let oracle = oracle("xyz");
    for (name, want) in cases(&oracle, "files") {
        check_geometry(name, &XyzLoader::new().load(model(name)).unwrap(), want);
    }
    for (name, want) in cases(&oracle, "synthetic") {
        check_geometry(name, &XyzLoader::new().parse(text(want)), want);
    }
}

fn check_gcode(case: &str, group: &ObjectRef, want: &Value) {
    assert_eq!(json!(group.borrow().name), want["name"], "{case}: name");
    let rotation = group.borrow().rotation;
    assert_eq!(
        Some(rotation.x),
        want["rotation"][0].as_f64(),
        "{case}: rotation"
    );
    assert_eq!((rotation.y, rotation.z), (0.0, 0.0));

    let children = group.children();
    let want = want["children"].as_array().unwrap();
    assert_eq!(children.len(), want.len(), "{case}: children");
    for (child, want) in children.iter().zip(want) {
        let child = child.borrow();
        let case = format!("{case}/{}", child.name);
        assert_eq!(child.object_type, want["type"], "{case}: type");
        assert_eq!(child.name, want["name"], "{case}: name");
        let Payload::Line(line) = &child.payload else {
            panic!("{case}: not a line");
        };
        let material = line.material.as_ref().unwrap();
        assert_eq!(material.name, want["material"], "{case}: material");
        assert_eq!(
            json!(material.color.get_hex(ColorSpace::Srgb)),
            want["color"],
            "{case}: color"
        );
        check_geometry(&case, &line.geometry, want);
    }
}

#[test]
fn gcode_matches_three() {
    let oracle = oracle("gcode");
    let mut loader = GcodeLoader::new();
    for (name, want) in cases(&oracle, "files") {
        check_gcode(name, &loader.load(model(name)).unwrap(), want);
    }
    for (name, want) in cases(&oracle, "synthetic") {
        loader.split_layer = false;
        check_gcode(name, &loader.parse(text(want)), &want["whole"]);
        loader.split_layer = true;
        check_gcode(name, &loader.parse(text(want)), &want["split"]);
    }
}

fn check_stl(case: &str, stl: &Stl, want: &Value) {
    check_geometry(case, &stl.geometry, want);
    assert_eq!(json!(stl.group_names), want["groupNames"], "{case}: names");
    assert_eq!(stl.alpha, want["alpha"].as_f64(), "{case}: alpha");
}

#[test]
fn stl_matches_three() {
    let oracle = oracle("stl");
    for (name, want) in cases(&oracle, "files") {
        check_stl(name, &StlLoader::new().load(model(name)).unwrap(), want);
    }
    for (name, want) in cases(&oracle, "synthetic") {
        let bytes = input(want);
        check_stl(name, &StlLoader::new().parse(&bytes).unwrap(), want);
    }
}

/// Three throws a `RangeError` from its `DataView` for each of these.
#[test]
fn a_truncated_stl_is_an_error() {
    let mut claims_two_faces = vec![0; 84 + 50];
    claims_two_faces[80] = 2;
    let mut claims_them_all = vec![0; 84];
    claims_them_all[80..].fill(0xff);
    for bytes in [
        &b"solid x\nendsolid x\n"[..],
        &claims_two_faces,
        &claims_them_all,
    ] {
        let error = StlLoader::new().parse(bytes).unwrap_err();
        assert!(matches!(error, Error::Parse { .. }), "{error}");
        assert!(error.to_string().starts_with("THREE.STLLoader: "));
    }
}

fn check_pcd(case: &str, points: &ObjectRef, want: &Value) {
    let points = points.borrow();
    let Payload::Points(points) = &points.payload else {
        panic!("{case}: not points");
    };
    check_geometry(case, &points.geometry, want);
    let material = points.material.as_ref().unwrap();
    let material = json!({
        "size": material.size,
        "sizeAttenuation": material.size_attenuation,
        "vertexColors": material.vertex_colors,
    });
    assert_eq!(material, want["material"], "{case}: material");
}

#[test]
fn pcd_matches_three() {
    let oracle = oracle("pcd");
    let mut loader = PcdLoader::new();
    for (name, want) in cases(&oracle, "files") {
        check_pcd(name, &loader.load(model(name)).unwrap(), want);
    }
    for (name, want) in cases(&oracle, "synthetic") {
        loader.little_endian = want["littleEndian"].as_bool().unwrap();
        check_pcd(name, &loader.parse(&input(want)).unwrap(), want);
    }
}

#[test]
fn a_damaged_pcd_is_an_error() {
    let pcl_logo = std::fs::read(model("pcd/binary_compressed/pcl_logo.pcd")).unwrap();
    let header = |points: &str, data: &str| {
        format!("VERSION .7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nPOINTS {points}\nDATA {data}\n")
    };
    for bytes in [
        &b""[..],
        b"VERSION .7\nFIELDS x y z\n",
        &pcl_logo[..pcl_logo.len() / 2],
        header("99999999999999999999", "binary").as_bytes(),
        header("1", "binary_compressed").as_bytes(),
    ] {
        let error = PcdLoader::new().parse(bytes).unwrap_err();
        assert!(error.to_string().starts_with("THREE.PCDLoader: "));
    }
}

#[test]
fn vtk_matches_three() {
    let oracle = oracle("vtk");
    for (name, want) in cases(&oracle, "synthetic") {
        let geometry = VtkLoader::new()
            .parse(&input(want))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        check_geometry(name, &geometry, want);
        let index = geometry.index.as_ref();
        let index = index.map(|index| {
            (0..index.count())
                .map(|i| index.get_x(i))
                .collect::<Vec<_>>()
        });
        assert_eq!(json!(index), want["index"], "{name}: index");
    }
}

#[test]
fn a_damaged_vtk_is_an_error() {
    let oracle = oracle("vtk");
    let case = |name: &str| input(&oracle["synthetic"][name]);
    let edited = |name: &str, from: &str, to: &str| {
        let text = String::from_utf8(case(name)).unwrap();
        assert!(text.contains(from), "{name}: {from}");
        text.replace(from, to).into_bytes()
    };
    let binary = case("binary_polygons");
    for bytes in [
        Vec::new(),
        b"# vtk\ntitle\nASCII\nDATASET STRUCTURED_GRID\n".to_vec(),
        binary[..binary.len() - 20].to_vec(),
        edited("polygons", "3 0 2 3", "3 0 2 9"),
        edited("polygons", "3 0 2 3", "999999999 0 2 3"),
        edited("xml_ascii", "</PolyData>", ""),
        edited("xml_ascii", "<Piece", "<Piece/><Piece"),
        edited("xml_ascii", "NumberOfPoints=\"4\"", "NumberOfPoints=\"3\""),
        edited("xml_compressed", " header_type=\"UInt32\"", ""),
    ] {
        let error = VtkLoader::new().parse(&bytes).unwrap_err();
        assert!(error.to_string().starts_with("THREE.VTKLoader: "));
    }
}

/// `gen.mjs`' texture handler: notes the URL and makes a texture of nothing.
struct Recorder {
    settings: LoaderSettings,
    urls: Rc<RefCell<Vec<String>>>,
}

impl Loader for Recorder {
    type Output = Texture;

    fn settings(&self) -> &LoaderSettings {
        &self.settings
    }

    fn settings_mut(&mut self) -> &mut LoaderSettings {
        &mut self.settings
    }

    fn load(&self, url: &Path) -> Result<Texture, Error> {
        self.urls.borrow_mut().push(url.to_str().unwrap().into());
        Ok(Texture::new(1, 1, Some(vec![255; 4])))
    }
}

/// The maps' own URLs are not compared here, because a `Texture` has no name:
/// `urls` holds them, in the order they were asked for.
fn describe_material(m: &MeshBasicNodeMaterial, name: &str, want: &Value) -> Value {
    let map = |key: &str, map: &Option<Texture>| match map {
        None => Value::Null,
        Some(map) => {
            // three's constants
            let wrap = |wrap| match wrap {
                Wrapping::Repeat => 1000,
                Wrapping::ClampToEdge => 1001,
                Wrapping::MirroredRepeat => 1002,
            };
            let (s, t) = map.wrapping();
            let matrix = map.matrix();
            json!({
                "url": want["maps"][key]["url"],
                "repeat": [matrix.elements[0], matrix.elements[4]],
                "offset": [matrix.elements[6], matrix.elements[7]],
                "wrap": [wrap(s), wrap(t)],
                "colorSpace": match map.color_space() {
                    ColorSpace::Srgb => "srgb",
                    ColorSpace::NoColorSpace => "",
                    _ => "another",
                },
            })
        }
    };
    json!({
        "name": name,
        "color": m.color.to_array(),
        "specular": m.specular.to_array(),
        "emissive": m.emissive.to_array(),
        "shininess": m.shininess,
        "opacity": m.opacity,
        "transparent": m.transparent,
        "side": match m.side { Side::Front => 0, Side::Back => 1, Side::Double => 2 },
        "bumpScale": m.bump_scale,
        "displacementScale": m.displacement_scale,
        "displacementBias": m.displacement_bias,
        "maps": {
            "map": map("map", &m.map),
            "specularMap": map("specularMap", &m.specular_map),
            "emissiveMap": map("emissiveMap", &m.emissive_map),
            "normalMap": map("normalMap", &m.normal_map),
            "bumpMap": map("bumpMap", &m.bump_map),
            "displacementMap": map("displacementMap", &m.displacement_map),
            "alphaMap": map("alphaMap", &m.alpha_map),
        },
    })
}

/// 1 and 1.0 are one number to JavaScript and two to `serde_json`. Rounded to
/// the `f32` a uniform holds: node's `Math.pow` and Rust's `powf` can differ in
/// the last bit of the sRGB conversion.
fn as_floats(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64().unwrap() as f32),
        Value::Array(values) => values.iter().map(as_floats).collect(),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), as_floats(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn check_mtl(case: &str, text: &str, base: &str, options: MtlMaterialOptions, want: &Value) {
    let manager = LoadingManager::new();
    let urls = Rc::new(RefCell::new(Vec::new()));
    let recorder = Recorder {
        settings: LoaderSettings::default(),
        urls: urls.clone(),
    };
    manager.add_handler(|_| true, recorder);
    let creator = MtlLoader::with_manager(manager)
        .set_material_options(options)
        .parse(text, base);

    let materials = creator.get_as_array().unwrap();
    let want_materials = want["materials"].as_array().unwrap();
    assert_eq!(materials.len(), want_materials.len(), "{case}: materials");
    for ((material, name), want) in materials.iter().zip(creator.names()).zip(want_materials) {
        assert_eq!(
            as_floats(&describe_material(material, name, want)),
            as_floats(want),
            "{case}: {name}"
        );
    }
    assert_eq!(json!(*urls.borrow()), want["urls"], "{case}: textures");

    // Made once, whoever asks.
    creator.preload().unwrap();
    assert_eq!(json!(*urls.borrow()), want["urls"]);
}

#[test]
fn mtl_matches_three() {
    let oracle = oracle("mtl");
    let base = oracle["base"].as_str().unwrap();
    for (name, want) in cases(&oracle, "files") {
        let text = std::fs::read_to_string(model(name)).unwrap();
        check_mtl(name, &text, base, Default::default(), want);
    }
    for (name, want) in cases(&oracle, "synthetic") {
        let options = match name.as_str() {
            "options" => MtlMaterialOptions {
                side: Side::Double,
                wrap: Wrapping::ClampToEdge,
                normalize_rgb: true,
                ignore_zero_rgbs: true,
                invert_tr_property: true,
            },
            _ => Default::default(),
        };
        check_mtl(name, text(want), base, options, want);
    }
}

#[test]
fn mtl_textures_load_from_beside_the_file() {
    let creator = MtlLoader::new()
        .load(model("obj/male02/male02.mtl"))
        .unwrap();
    creator.preload().unwrap();
    assert_eq!(creator.get_index("nothing of the name"), None);
    for (index, name) in creator.names().enumerate() {
        assert_eq!(creator.get_index(name), Some(index));
        let map = creator.create(name).unwrap().map.unwrap();
        assert!(map.size().0 > 1, "{name}");
    }

    // The resource path wins over the file's directory, and a texture that is
    // not there is an error.
    let creator = MtlLoader::new()
        .set_resource_path(model("obj"))
        .load(model("obj/male02/male02.mtl"))
        .unwrap();
    assert!(matches!(creator.preload(), Err(Error::Io { .. })));
}
