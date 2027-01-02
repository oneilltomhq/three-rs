//! Port of `three.js/examples/jsm/loaders/FBXLoader.js` — the ASCII half of
//! the FBX format and its static meshes, as far as `webgpu_materials_sss`
//! loads `models/fbx/stanford-bunny.fbx` with it.
//!
//! Ported: `TextParser` (nested nodes, `Properties70`, connections and number
//! arrays continued over several lines), `parseConnections()`,
//! `parseMaterials()` (Phong and Lambert, without textures), the mesh half of
//! `GeometryParser` (the four mapping types, `Direct` and `IndexToDirect`,
//! n-gons through `ShapeUtils.triangulateShape()`, normals, colours, every uv
//! set, material groups and the model's `Geometric*` transform),
//! `parseScene()` for meshes and groups, `generateTransform()` with its three
//! inherit types, pivots and offsets, and the global ambient colour, unit
//! scale and up axis. Upstream's quirks are kept:
//!
//! - every polygon vertex is its own vertex — the geometry is never indexed;
//! - objects are visited in JavaScript's property order: ids that are array
//!   indices (below `2^32 - 1`) ascending, then the others as they appear;
//! - ids are doubles, so two 64-bit ids that round to the same one are one;
//! - a value read past the end of its array is NaN in the attribute;
//! - `vertexColors` lands on the material, and so on every mesh sharing it;
//! - a file whose scene is a single `Group` returns that group.
//!
//! Not ported. A file that needs one of these is an
//! [`Error::UnsupportedFormat`] rather than a model with a part missing:
//!
//! - the binary encoding (`BinaryParser`);
//! - deformers — skins and morph targets — and the bones and bind poses that
//!   go with them;
//! - NURBS curves, cameras, lights and `LookAtProperty`;
//! - textures and embedded images, when a material uses one;
//! - animation curves;
//! - an attribute with a mapping type three does not know, where upstream
//!   warns and repeats whatever the previous read left behind.
//!
//! Not ported either, and silent:
//!
//! - `material.name`: the port's is a `&'static str`;
//! - `userData.transformData`: only `originalName` and `unitScaleFactor` are
//!   carried onto [`Object3D::user_data`](crate::core::Object3D::user_data);
//! - `console.warn`, and `Loader`'s `manager`, `path`, `requestHeader` and
//!   callback-style `load()` — this one is synchronous.
//!
//! `tests/loaders_fbx.rs` checks the bunny and a set of synthetic files
//! against three's own parse.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use super::loader::LoaderSettings;
use super::obj_loader::{is_js_whitespace, parse_float, parse_int};
use crate::animation::property_binding::sanitize_node_name;
use crate::core::{BufferAttribute, BufferGeometry, ObjectRef};
use crate::error::Error;
use crate::extras::shape_utils::triangulate_shape;
use crate::lights::AmbientLight;
use crate::materials::{MaterialKind, MeshBasicNodeMaterial};
use crate::math::{math_utils, Color, ColorSpace, Euler, EulerOrder};
use crate::math::{Matrix3, Matrix4, Vector2, Vector3};
use crate::objects::{Group, Mesh};

/// `new FBXLoader()`.
#[derive(Debug, Clone, Default)]
pub struct FbxLoader {
    pub(super) settings: LoaderSettings,
}

fn unsupported(value: impl Into<String>) -> Error {
    Error::UnsupportedFormat {
        what: "FBX",
        value: value.into(),
    }
}

// ---------------------------------------------------------------------------
// TextParser
// ---------------------------------------------------------------------------

/// What a key of a `TextParser` node holds.
#[derive(Debug)]
enum Entry {
    /// `Key: value`, unquoted.
    Text(String),
    /// A `Properties70` entry, `{ type, value }`.
    Property { ty: String, value: Property },
    /// `Key: { … }`.
    Node(Node),
    /// `Key: id, … { … }`, by id, in file order.
    Nodes(Vec<(f64, Node)>),
}

/// A `Properties70` entry's `value`, cast by its type.
#[derive(Debug)]
enum Property {
    Number(f64),
    Array(Vec<f64>),
    Text(String),
}

/// One `connections` row: `[ from, to, relationship ]`.
#[derive(Debug)]
struct RawConnection {
    from: f64,
    to: f64,
    relationship: String,
}

#[derive(Debug, Default)]
struct Node {
    name: String,
    /// `attrs.id`, when it is a number.
    id: Option<f64>,
    attr_name: String,
    attr_type: String,
    entries: Vec<(String, Entry)>,
    connections: Vec<RawConnection>,
    /// `node.a` while it is still a string that ended in a comma.
    pending: Option<String>,
    a: Vec<f64>,
}

impl Node {
    fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn set(&mut self, key: &str, entry: Entry) {
        match self.entries.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = entry,
            None => self.entries.push((key.to_string(), entry)),
        }
    }

    fn node(&self, key: &str) -> Option<&Node> {
        match self.get(key) {
            Some(Entry::Node(node)) => Some(node),
            _ => None,
        }
    }

    /// `for ( const id in node[ key ] )`: array indices ascending, then the
    /// other ids in insertion order.
    fn nodes(&self, key: &str) -> Vec<(f64, &Node)> {
        let Some(Entry::Nodes(nodes)) = self.get(key) else {
            return Vec::new();
        };
        let is_index = |id: f64| (0.0..4_294_967_295.0).contains(&id);
        let mut nodes: Vec<(f64, &Node)> = nodes.iter().map(|(id, node)| (*id, node)).collect();
        nodes.sort_by(|(a, _), (b, _)| match (is_index(*a), is_index(*b)) {
            (true, true) => a.total_cmp(b),
            (a, b) => b.cmp(&a),
        });
        nodes
    }

    /// `node[ key ][ id ]`.
    fn node_at(&self, key: &str, id: f64) -> Option<&Node> {
        match self.get(key) {
            Some(Entry::Nodes(nodes)) => nodes.iter().find(|(i, _)| *i == id).map(|(_, n)| n),
            _ => None,
        }
    }

    fn text(&self, key: &str) -> &str {
        match self.get(key) {
            Some(Entry::Text(text)) => text,
            _ => "",
        }
    }

    /// `node[ key ].a`.
    fn array(&self, key: &str) -> &[f64] {
        self.node(key).map_or(&[], |node| &node.a)
    }

    /// `node[ key ].value` read as a number.
    fn number(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Entry::Property { value, .. } => Some(match value {
                Property::Number(n) => *n,
                Property::Array(a) => at(a, 0),
                Property::Text(s) => parse_float(s),
            }),
            _ => None,
        }
    }

    /// `node[ key ].value` read as three numbers.
    fn triple(&self, key: &str) -> Option<[f64; 3]> {
        match self.get(key)? {
            Entry::Property {
                value: Property::Array(a),
                ..
            } => Some([at(a, 0), at(a, 1), at(a, 2)]),
            _ => None,
        }
    }
}

/// `array[ index ]` as a `Float32Array` would store it: `undefined` is NaN.
fn at(array: &[f64], index: usize) -> f64 {
    array.get(index).copied().unwrap_or(f64::NAN)
}

/// `parseNumberArray()`.
fn parse_number_array(value: &str) -> Vec<f64> {
    value.split(',').map(parse_float).collect()
}

/// `s.trim()`.
fn trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// `s.replace( /^"/, '' ).replace( /"$/, '' )`.
fn unquote(s: &str) -> &str {
    let s = s.strip_prefix('"').unwrap_or(s);
    s.strip_suffix('"').unwrap_or(s)
}

/// The `^\t{ indent }(\w+):` both line patterns start with: the word, and
/// what follows the colon.
fn keyword(line: &str, indent: usize) -> Option<(&str, &str)> {
    let tabs = line
        .bytes()
        .take(indent)
        .take_while(|b| *b == b'\t')
        .count();
    if tabs < indent {
        return None;
    }
    let line = &line[indent..];
    let end = line
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if end == 0 {
        return None;
    }
    Some((&line[..end], line[end..].strip_prefix(':')?))
}

/// `new TextParser().parse( text )`: the top-level nodes, as one node.
fn parse_text(text: &str) -> Result<Node, Error> {
    // `nodeStack`, over the root that is `allNodes`. A node joins its parent
    // when it closes rather than when it opens; its siblings are what decides
    // how it is stored, and those are the same either way.
    let mut stack = vec![Node::default()];

    for line in text.split(['\r', '\n']) {
        let content = line.trim_start_matches(is_js_whitespace);
        if content.is_empty() || content.starts_with(';') {
            continue;
        }
        let indent = stack.len() - 1;
        let word = keyword(line, indent);

        if let Some((name, attrs)) =
            word.and_then(|(name, rest)| Some((name, &rest[..rest.rfind('{')?])))
        {
            stack.push(node_begin(name, attrs));
        } else if let Some((name, value)) =
            word.and_then(|(name, rest)| Some((name, rest.strip_prefix(is_js_whitespace)?)))
        {
            node_property(&mut stack, name, value)?;
        } else if indent > 0
            && line
                .strip_prefix(&"\t".repeat(indent - 1))
                .is_some_and(|rest| rest.starts_with('}'))
        {
            pop(&mut stack);
        } else if !line.starts_with(is_js_whitespace) && !line.starts_with('}') {
            // large arrays are split over multiple lines terminated with a
            // ',' character; if this is encountered the line needs to be
            // joined to the previous line
            let node = stack.last_mut().expect("the root is never popped");
            let Some(mut a) = node.pending.take() else {
                return Err(unsupported(format!("line {line:?}")));
            };
            a.push_str(line);
            if a.ends_with(',') {
                node.pending = Some(a);
            } else {
                node.a = parse_number_array(&a);
            }
        }
    }

    while stack.len() > 1 {
        pop(&mut stack);
    }
    Ok(stack.remove(0))
}

/// `parseNodeBegin()` and `parseNodeAttr()`, short of the insertion.
fn node_begin(name: &str, attrs: &str) -> Node {
    let attrs: Vec<&str> = attrs.split(',').map(|attr| unquote(trim(attr))).collect();
    let id = parse_int(attrs[0]);
    let mut node = Node {
        name: name.to_string(),
        id: (!id.is_nan()).then_some(id),
        ..Node::default()
    };
    if let Some(name) = attrs.get(1) {
        // `.replace( /^(\w+)::/, '' )`
        node.attr_name = match keyword(name, 0) {
            Some((_, rest)) if rest.starts_with(':') => rest[1..].to_string(),
            _ => (*name).to_string(),
        };
        node.attr_type = attrs.get(2).copied().unwrap_or_default().to_string();
    }
    node
}

/// `popStack()`, with the insertion `parseNodeBegin()` does.
fn pop(stack: &mut Vec<Node>) {
    let top = stack.len() == 2;
    let node = stack.pop().expect("a node is open");
    let parent = stack.last_mut().expect("the root is never popped");
    let name = node.name.clone();

    if top {
        parent.set(&name, Entry::Node(node));
        return;
    }
    match (parent.entries.iter_mut().find(|(k, _)| *k == name), node.id) {
        (Some((_, Entry::Nodes(nodes))), Some(id)) => {
            match nodes.iter_mut().find(|(i, _)| *i == id) {
                Some(slot) => slot.1 = node,
                None => nodes.push((id, node)),
            }
        }
        // A repeated name without a number to file it under is dropped.
        (Some(_), _) => {}
        (None, Some(id)) => parent.set(&name, Entry::Nodes(vec![(id, node)])),
        (None, None) if name != "Properties70" => parent.set(&name, Entry::Node(node)),
        (None, None) => {}
    }
}

/// `parseNodeProperty()`.
fn node_property(stack: &mut [Node], name: &str, value: &str) -> Result<(), Error> {
    let value = trim(unquote(value));
    let depth = stack.len();
    let current = &mut stack[depth - 1];

    if current.name == "Properties70" {
        // these props must append to parent's parent
        let (name, entry) = special_property(value);
        if depth < 3 {
            return Err(unsupported("Properties70 outside an object"));
        }
        stack[depth - 2].set(&name, entry);
        return Ok(());
    }

    match name {
        "C" => {
            let props: Vec<&str> = value.split(',').collect();
            let id = |i: usize| props.get(i).map_or(f64::NAN, |s| parse_int(s));
            current.connections.push(RawConnection {
                from: id(1),
                to: id(2),
                relationship: props.get(3).map_or(String::new(), |s| {
                    let s = trim(s);
                    s.strip_prefix('"').unwrap_or(s).to_string()
                }),
            });
        }
        "a" if value.ends_with(',') => current.pending = Some(value.to_string()),
        "a" => current.a = parse_number_array(value),
        _ => current.set(name, Entry::Text(value.to_string())),
    }
    Ok(())
}

/// `parseNodeSpecialProperty()`: one `P:` line of a `Properties70`.
fn special_property(value: &str) -> (String, Entry) {
    // `P: "Lcl Scaling", "Lcl Scaling", "", "A",1,1,1` becomes
    // `[ "Lcl_Scaling", "Lcl_Scaling", "", "A", "1,1,1" ]`
    let mut props = value.split("\",").map(|prop| {
        let prop = trim(prop);
        prop.strip_prefix('"')
            .unwrap_or(prop)
            .replacen(is_js_whitespace, "_", 1)
    });
    let name = props.next().unwrap_or_default();
    let ty = props.next().unwrap_or_default();
    let value = props.nth(2).unwrap_or_default();

    let value = match ty.as_str() {
        "int" | "enum" | "bool" | "ULongLong" | "double" | "Number" | "FieldOfView" => {
            Property::Number(parse_float(&value))
        }
        "Color" | "ColorRGB" | "Vector3D" | "Lcl_Translation" | "Lcl_Rotation" | "Lcl_Scaling" => {
            Property::Array(parse_number_array(&value))
        }
        _ => Property::Text(value),
    };
    (name, Entry::Property { ty, value })
}

// ---------------------------------------------------------------------------
// FBXTreeParser
// ---------------------------------------------------------------------------

/// An id as a `Map` key.
fn key(id: f64) -> u64 {
    // `Map` treats -0 as 0.
    (id + 0.0).to_bits()
}

/// `connections.get( id )`: ids, with what the connection is for.
#[derive(Debug, Default)]
struct Relationships {
    parents: Vec<(f64, String)>,
    children: Vec<(f64, String)>,
}

/// `parseConnections()`.
fn parse_connections(tree: &Node) -> HashMap<u64, Relationships> {
    let mut map: HashMap<u64, Relationships> = HashMap::new();
    for c in tree.node("Connections").map_or(&[][..], |n| &n.connections) {
        map.entry(key(c.from))
            .or_default()
            .parents
            .push((c.to, c.relationship.clone()));
        map.entry(key(c.to))
            .or_default()
            .children
            .push((c.from, c.relationship.clone()));
    }
    map
}

/// Refuses what the module doc lists as not ported and a file can only want
/// drawn.
fn check_objects(objects: &Node) -> Result<(), Error> {
    for (name, what) in [
        ("Deformer", "a skin or morph target"),
        ("AnimationCurve", "an animation curve"),
    ] {
        if objects.get(name).is_some() {
            return Err(unsupported(what));
        }
    }
    Ok(())
}

/// The first of `keys` that `parseParameters()` would take a colour from. The
/// second only counts when it is typed as a colour.
fn material_color(node: &Node, [plain, blender]: [&str; 2]) -> Result<Option<Color>, Error> {
    let name = if node.get(plain).is_some() {
        plain
    } else {
        match node.get(blender) {
            Some(Entry::Property { ty, .. })
                if ty == "Color" || (ty == "ColorRGB" && blender != "SpecularColor") =>
            {
                blender
            }
            _ => return Ok(None),
        }
    };
    let [r, g, b] = node
        .triple(name)
        .ok_or_else(|| unsupported(format!("material {name} that is not three numbers")))?;
    let mut color = Color::default();
    color.set_rgb(r, g, b, ColorSpace::Srgb);
    Ok(Some(color))
}

/// `parseMaterial()` and `parseParameters()`.
fn parse_material(
    node: &Node,
    relationships: &Relationships,
) -> Result<MeshBasicNodeMaterial, Error> {
    // The shading model may be wrapped in a property object.
    let shading_model = match node.get("ShadingModel") {
        Some(Entry::Property {
            value: Property::Text(text),
            ..
        }) => text,
        _ => node.text("ShadingModel"),
    };
    let white = Color::from_hex(0xffffff);
    let mut material = if shading_model.eq_ignore_ascii_case("lambert") {
        MeshBasicNodeMaterial::lambert(white)
    } else {
        MeshBasicNodeMaterial::phong(white)
    };

    if let Some(bump_scale) = node.number("BumpFactor") {
        material.bump_scale = bump_scale;
    }
    if let Some(color) = material_color(node, ["Diffuse", "DiffuseColor"])? {
        material.color = color;
    }
    if let Some(emissive) = material_color(node, ["Emissive", "EmissiveColor"])? {
        material.emissive = emissive;
    }
    if let Some(intensity) = node.number("EmissiveFactor") {
        material.emissive_intensity = intensity;
    }

    // the transparency handling is implemented based on Blender's approach
    let mut opacity = 1.0 - node.number("TransparencyFactor").unwrap_or(0.0);
    if opacity == 1.0 || opacity == 0.0 {
        opacity = node.number("Opacity").unwrap_or(1.0);
    }
    material.opacity = opacity;
    if opacity < 1.0 {
        material.transparent = true;
    }

    if let Some(reflectivity) = node.number("ReflectionFactor") {
        material.reflectivity = reflectivity;
    }
    // `setValues()` skips what a `MeshLambertMaterial` does not have.
    if material.kind == MaterialKind::Phong {
        if let Some(shininess) = node.number("Shininess") {
            material.shininess = shininess;
        }
        if let Some(specular) = material_color(node, ["Specular", "SpecularColor"])? {
            material.specular = specular;
        }
    }

    for (_, relationship) in &relationships.children {
        if matches!(
            relationship.as_str(),
            "Bump"
                | "Maya|TEX_ao_map"
                | "DiffuseColor"
                | "Maya|TEX_color_map"
                | "DisplacementColor"
                | "EmissiveColor"
                | "NormalMap"
                | "Maya|TEX_normal_map"
                | "ReflectionColor"
                | "SpecularColor"
                | "TransparentColor"
                | "TransparencyFactor"
        ) {
            return Err(unsupported(format!("material texture {relationship}")));
        }
    }

    Ok(material)
}

/// What `getTransformData()` leaves in `userData.transformData`, and
/// `parseMeshGeometry()` builds for the geometric transform.
#[derive(Debug, Default)]
struct TransformData {
    inherit_type: f64,
    euler_order: Option<EulerOrder>,
    translation: Option<[f64; 3]>,
    pre_rotation: Option<[f64; 3]>,
    rotation: Option<[f64; 3]>,
    post_rotation: Option<[f64; 3]>,
    scale: Option<[f64; 3]>,
    scaling_offset: Option<[f64; 3]>,
    scaling_pivot: Option<[f64; 3]>,
    rotation_offset: Option<[f64; 3]>,
    rotation_pivot: Option<[f64; 3]>,
    /// `parentMatrix` and `parentMatrixWorld`.
    parent: Option<(Matrix4, Matrix4)>,
}

impl TransformData {
    /// The two fields a model and its geometry both read.
    fn of(model: &Node) -> Self {
        Self {
            // `parseInt( value )`, and `NaN` is falsy.
            inherit_type: model
                .number("InheritType")
                .filter(|n| !n.is_nan())
                .map_or(0.0, f64::trunc),
            euler_order: euler_order(model.number("RotationOrder").unwrap_or(0.0)),
            ..Self::default()
        }
    }

    /// `getTransformData()`.
    fn model(model: &Node) -> Self {
        Self {
            translation: model.triple("Lcl_Translation"),
            pre_rotation: model.triple("PreRotation"),
            rotation: model.triple("Lcl_Rotation"),
            post_rotation: model.triple("PostRotation"),
            scale: model.triple("Lcl_Scaling"),
            scaling_offset: model.triple("ScalingOffset"),
            scaling_pivot: model.triple("ScalingPivot"),
            rotation_offset: model.triple("RotationOffset"),
            rotation_pivot: model.triple("RotationPivot"),
            ..Self::of(model)
        }
    }

    /// The `Geometric*` transform `parseMeshGeometry()` bakes into the
    /// vertices.
    fn geometric(model: &Node) -> Self {
        Self {
            translation: model.triple("GeometricTranslation"),
            rotation: model.triple("GeometricRotation"),
            scale: model.triple("GeometricScaling"),
            ..Self::of(model)
        }
    }
}

/// `getEulerOrder()`: the intrinsic order for FBX's extrinsic one. `None` is
/// an index past the table, which every reader replaces with the default.
fn euler_order(order: f64) -> Option<EulerOrder> {
    // Spherical XYZ, 6, is not supported and falls back to the first.
    [
        EulerOrder::ZYX, // -> XYZ extrinsic
        EulerOrder::YZX, // -> XZY extrinsic
        EulerOrder::XZY, // -> YZX extrinsic
        EulerOrder::ZXY, // -> YXZ extrinsic
        EulerOrder::YXZ, // -> ZXY extrinsic
        EulerOrder::XYZ, // -> ZYX extrinsic
        EulerOrder::ZYX,
    ]
    .into_iter()
    .enumerate()
    .find_map(|(i, o)| (i as f64 == order).then_some(o))
}

fn product(factors: &[&Matrix4]) -> Matrix4 {
    let mut m = Matrix4::default();
    m.copy(factors[0]);
    for factor in &factors[1..] {
        m.multiply(factor);
    }
    m
}

fn inverse(m: &Matrix4) -> Matrix4 {
    let mut m = *m;
    m.invert();
    m
}

/// `generateTransform()`.
fn generate_transform(data: &TransformData) -> Matrix4 {
    let position = |v: &Option<[f64; 3]>| {
        let mut m = Matrix4::default();
        if let Some([x, y, z]) = *v {
            m.set_position(x, y, z);
        }
        m
    };
    let rotation = |v: &Option<[f64; 3]>, order: EulerOrder| {
        let mut m = Matrix4::default();
        if let Some(v) = v {
            let [x, y, z] = v.map(math_utils::deg_to_rad);
            m.make_rotation_from_euler(&Euler::new_with_order(x, y, z, order));
        }
        m
    };

    let translation = position(&data.translation);
    // For Maya models using "Joint Orient", Euler order only applies to
    // rotation, not pre/post-rotations
    let default_order = EulerOrder::ZYX;
    let pre_rotation = rotation(&data.pre_rotation, default_order);
    let own_rotation = rotation(&data.rotation, data.euler_order.unwrap_or(default_order));
    let mut post_rotation = rotation(&data.post_rotation, default_order);
    if data.post_rotation.is_some() {
        post_rotation.invert();
    }

    let mut scaling = Matrix4::default();
    if let Some([x, y, z]) = data.scale {
        scaling.scale(&Vector3::new(x, y, z));
    }

    // Pivots and offsets
    let scaling_offset = position(&data.scaling_offset);
    let scaling_pivot = position(&data.scaling_pivot);
    let rotation_offset = position(&data.rotation_offset);
    let rotation_pivot = position(&data.rotation_pivot);

    // parent transform
    let (parent_lx, parent_gx) = data.parent.unwrap_or_default();

    let local_rotation = product(&[&pre_rotation, &own_rotation, &post_rotation]);

    // Global Rotation
    let mut parent_grm = Matrix4::default();
    parent_grm.extract_rotation(&parent_gx);

    // Global Shear*Scaling
    let mut parent_tm = Matrix4::default();
    parent_tm.copy_position(&parent_gx);

    let parent_grsm = product(&[&inverse(&parent_tm), &parent_gx]);
    let parent_gsm = product(&[&inverse(&parent_grm), &parent_grsm]);

    let global_rs = if data.inherit_type == 0.0 {
        product(&[&parent_grm, &local_rotation, &parent_gsm, &scaling])
    } else if data.inherit_type == 1.0 {
        product(&[&parent_grm, &parent_gsm, &local_rotation, &scaling])
    } else {
        let mut parent_scale = Vector3::default();
        parent_scale.set_from_matrix_scale(&parent_lx);
        let mut parent_lsm = Matrix4::default();
        parent_lsm.scale(&parent_scale);
        let parent_gsm_no_local = product(&[&parent_gsm, &inverse(&parent_lsm)]);
        product(&[&parent_grm, &local_rotation, &parent_gsm_no_local, &scaling])
    };

    // Calculate the local transform matrix
    let transform = product(&[
        &translation,
        &rotation_offset,
        &rotation_pivot,
        &pre_rotation,
        &own_rotation,
        &post_rotation,
        &inverse(&rotation_pivot),
        &scaling_offset,
        &scaling_pivot,
        &scaling,
        &inverse(&scaling_pivot),
    ]);

    let mut local_t = Matrix4::default();
    local_t.copy_position(&transform);
    let mut global_t = Matrix4::default();
    global_t.copy_position(&product(&[&parent_gx, &local_t]));

    // from global to local
    let mut transform = product(&[&global_t, &global_rs]);
    transform.premultiply(&inverse(&parent_gx));
    transform
}

// ---------------------------------------------------------------------------
// GeometryParser
// ---------------------------------------------------------------------------

/// How a layer's entries map to vertices.
#[derive(Debug, Clone, Copy)]
enum Mapping {
    ByPolygonVertex,
    ByPolygon,
    ByVertice,
    AllSame,
}

/// The `{ dataSize, buffer, indices, mappingType, referenceType }` record.
#[derive(Debug)]
struct Layer {
    data_size: usize,
    buffer: Vec<f64>,
    /// `Some` for `IndexToDirect`.
    indices: Option<Vec<f64>>,
    mapping: Mapping,
}

impl Layer {
    fn new(node: &Node, data_size: usize, buffer: &str, index: &[&str]) -> Result<Self, Error> {
        let reference = node.text("ReferenceInformationType");
        let indices = (reference == "IndexToDirect").then(|| {
            index
                .iter()
                .find(|name| node.get(name).is_some())
                .map_or(Vec::new(), |name| node.array(name).to_vec())
        });
        let mapping = match node.text("MappingInformationType") {
            "ByPolygonVertex" => Mapping::ByPolygonVertex,
            "ByPolygon" => Mapping::ByPolygon,
            "ByVertice" => Mapping::ByVertice,
            // Upstream reads the one index of an `AllSame` layer from the
            // index array whatever the reference type says.
            "AllSame" if indices.is_some() => Mapping::AllSame,
            other => {
                return Err(unsupported(format!(
                    "{} mapped {other} {reference}",
                    node.name
                )))
            }
        };
        Ok(Self {
            data_size,
            buffer: node.array(buffer).to_vec(),
            indices,
            mapping,
        })
    }

    /// `parseMaterialIndices()`: `None` when one material covers the mesh.
    fn materials(node: &Node) -> Result<Option<Self>, Error> {
        if matches!(
            node.text("MappingInformationType"),
            "NoMappingInformation" | "AllSame"
        ) {
            return Ok(None);
        }
        let mut layer = Self::new(node, 1, "Materials", &[])?;
        // The buffer is already indices, so upstream points each at itself.
        layer.indices = None;
        Ok(Some(layer))
    }

    /// `getData()`: element `c` of the vertex's entry.
    fn get(&self, corner: &Corner, c: usize) -> f64 {
        let mut index = match self.mapping {
            Mapping::ByPolygonVertex => corner.polygon_vertex as f64,
            Mapping::ByPolygon => corner.polygon as f64,
            Mapping::ByVertice => corner.vertex,
            Mapping::AllSame => self.indices.as_ref().map_or(f64::NAN, |i| at(i, 0)),
        };
        if let Some(indices) = &self.indices {
            index = element(indices, index);
        }
        element(&self.buffer, index * self.data_size as f64 + c as f64)
    }
}

/// `array[ index ]` for an index that is itself a JavaScript number.
fn element(array: &[f64], index: f64) -> f64 {
    if index >= 0.0 && index.fract() == 0.0 {
        at(array, index as usize)
    } else {
        f64::NAN
    }
}

/// One entry of `PolygonVertexIndex`.
#[derive(Debug, Clone, Copy)]
struct Corner {
    polygon_vertex: usize,
    polygon: usize,
    vertex: f64,
}

/// `getNormalTangentAndBitangent()`: the two axes a face is flattened on.
fn tangent_and_bitangent(vertices: &[Vector3]) -> (Vector3, Vector3) {
    // `getNormalNewell()`
    let mut normal = Vector3::default();
    for (i, current) in vertices.iter().enumerate() {
        let next = &vertices[(i + 1) % vertices.len()];
        normal.x += (current.y - next.y) * (current.z + next.z);
        normal.y += (current.z - next.z) * (current.x + next.x);
        normal.z += (current.x - next.x) * (current.y + next.y);
    }
    normal.normalize();

    // Avoid up being equal or almost equal to the normal
    let mut tangent = if normal.z.abs() > 0.5 {
        Vector3::new(0.0, 1.0, 0.0)
    } else {
        Vector3::new(0.0, 0.0, 1.0)
    };
    tangent.cross(&normal).normalize();
    let mut bitangent = normal;
    bitangent.cross(&tangent).normalize();
    (tangent, bitangent)
}

/// `genFace()`'s triangulation: corners of `face`, three to a triangle.
fn triangulate(face: &[Corner], positions: &[f64]) -> Vec<[usize; 3]> {
    if face.len() <= 3 {
        return vec![[0, 1, 2]];
    }
    let vertices: Vec<Vector3> = face
        .iter()
        .map(|corner| {
            let [x, y, z] = [0.0, 1.0, 2.0].map(|c| element(positions, corner.vertex * 3.0 + c));
            Vector3::new(x, y, z)
        })
        .collect();
    let (tangent, bitangent) = tangent_and_bitangent(&vertices);
    let mut contour: Vec<Vector2> = vertices
        .iter()
        .map(|v| Vector2::new(v.dot(&tangent), v.dot(&bitangent)))
        .collect();
    triangulate_shape(&mut contour, &mut [])
}

/// `genGeometry()`, with `parseGeoNode()` and `genBuffers()`.
fn mesh_geometry(node: &Node, pre_transform: &Matrix4) -> Result<BufferGeometry, Error> {
    let positions = node.array("Vertices");
    let color = match node.node_at("LayerElementColor", 0.0) {
        Some(layer) if layer.get("Colors").is_some() => {
            let mut layer = Layer::new(layer, 4, "Colors", &["ColorIndex"])?;
            for rgba in layer.buffer.chunks_mut(4) {
                let mut color = Color::default();
                color.set_rgb(at(rgba, 0), at(rgba, 1), at(rgba, 2), ColorSpace::Srgb);
                for (slot, value) in rgba.iter_mut().zip([color.r, color.g, color.b]) {
                    *slot = value;
                }
            }
            Some(layer)
        }
        _ => None,
    };
    let material = match node.node_at("LayerElementMaterial", 0.0) {
        Some(layer) => Layer::materials(layer)?,
        None => None,
    };
    let normal = match node.node_at("LayerElementNormal", 0.0) {
        Some(layer) => Some(Layer::new(
            layer,
            3,
            "Normals",
            &["NormalIndex", "NormalsIndex"],
        )?),
        None => None,
    };
    let mut uv = Vec::new();
    for i in 0.. {
        let Some(layer) = node.node_at("LayerElementUV", f64::from(i)) else {
            break;
        };
        if layer.get("UV").is_some() {
            uv.push(Layer::new(layer, 2, "UV", &["UVIndex"])?);
        }
    }

    // `genBuffers()`
    let mut vertices: Vec<f32> = Vec::new();
    let mut colors: Vec<f32> = Vec::new();
    let mut normals: Vec<f32> = Vec::new();
    let mut uvs: Vec<Vec<f32>> = vec![Vec::new(); uv.len()];
    let mut material_index: Vec<usize> = Vec::new();

    let mut face: Vec<Corner> = Vec::new();
    let mut polygon = 0;
    for (polygon_vertex, &index) in node.array("PolygonVertexIndex").iter().enumerate() {
        // Face index and vertex index arrays are combined in a single array.
        // A negative number marks the end of a face, and `^ - 1` is its index.
        let end_of_face = index < 0.0;
        face.push(Corner {
            polygon_vertex,
            polygon,
            vertex: if end_of_face { -index - 1.0 } else { index },
        });
        if !end_of_face {
            continue;
        }

        // The face's material is the one its last corner reads.
        let face_material = material
            .as_ref()
            .map(|layer| layer.get(&face[face.len() - 1], 0).max(0.0) as usize);

        for corners in triangulate(&face, positions) {
            for corner in corners {
                let corner = face.get(corner);
                let push = |out: &mut Vec<f32>, layer: &Layer, size: usize| {
                    out.extend(
                        (0..size)
                            .map(|c| corner.map_or(f64::NAN, |corner| layer.get(corner, c)) as f32),
                    );
                };
                vertices.extend([0.0, 1.0, 2.0].map(|c| {
                    corner.map_or(f64::NAN, |corner| {
                        element(positions, corner.vertex * 3.0 + c)
                    }) as f32
                }));
                if let Some(layer) = &color {
                    push(&mut colors, layer, 3);
                }
                if let Some(layer) = &normal {
                    push(&mut normals, layer, 3);
                }
                for (out, layer) in uvs.iter_mut().zip(&uv) {
                    push(out, layer, 2);
                }
                material_index.extend(face_material);
            }
        }
        polygon += 1;
        face.clear();
    }

    let mut geometry = BufferGeometry::default();
    let mut position = BufferAttribute::new(vertices, 3);
    position.apply_matrix4(pre_transform);
    geometry.set_attribute("position", position);

    if !colors.is_empty() {
        geometry.set_attribute("color", BufferAttribute::new(colors, 3));
    }
    if !normals.is_empty() {
        let mut normal_matrix = Matrix3::default();
        normal_matrix.get_normal_matrix(pre_transform);
        let mut normal = BufferAttribute::new(normals, 3);
        normal.apply_normal_matrix(&normal_matrix);
        geometry.set_attribute("normal", normal);
    }
    for (i, uv) in uvs.into_iter().enumerate().filter(|(_, uv)| !uv.is_empty()) {
        let name = if i == 0 {
            "uv".to_string()
        } else {
            format!("uv{i}")
        };
        geometry.set_attribute(&name, BufferAttribute::new(uv, 2));
    }

    // Convert the material indices of each vertex into rendering groups on
    // the geometry.
    let mut start = 0;
    for run in material_index.chunk_by(|a, b| a == b) {
        geometry.add_group(start, run.len(), run[0]);
        start += run.len();
    }

    Ok(geometry)
}

// ---------------------------------------------------------------------------
// parseScene
// ---------------------------------------------------------------------------

/// A `modelMap` entry.
struct Model<'a> {
    id: f64,
    node: &'a Node,
    object: ObjectRef,
}

/// What a mesh model is connected to.
struct MeshParts {
    geometry: f64,
    materials: Vec<f64>,
}

fn mesh_parts(
    relationships: &Relationships,
    geometries: &HashMap<u64, Rc<BufferGeometry>>,
    materials: &HashMap<u64, MeshBasicNodeMaterial>,
) -> Result<MeshParts, Error> {
    let mut parts = MeshParts {
        geometry: f64::NAN,
        materials: Vec::new(),
    };
    for (id, _) in &relationships.children {
        if geometries.contains_key(&key(*id)) {
            parts.geometry = *id;
        }
        if materials.contains_key(&key(*id)) {
            parts.materials.push(*id);
        }
    }
    if parts.geometry.is_nan() {
        return Err(unsupported("a mesh model without a mesh geometry"));
    }
    Ok(parts)
}

/// `createMesh()`.
fn create_mesh(
    parts: &MeshParts,
    geometries: &mut HashMap<u64, Rc<BufferGeometry>>,
    materials: &HashMap<u64, MeshBasicNodeMaterial>,
) -> ObjectRef {
    let geometry = geometries
        .get_mut(&key(parts.geometry))
        .expect("mesh_parts() found it");
    let mut materials: Vec<MeshBasicNodeMaterial> = parts
        .materials
        .iter()
        .map(|id| materials[&key(*id)].clone())
        .collect();
    if materials.is_empty() {
        let mut material = MeshBasicNodeMaterial::phong(Color::from_hex(0xcccccc));
        material.vertex_colors = geometry.get_attribute("color").is_some();
        materials.push(material);
    }

    // Sanitization: If geometry has groups, then it must match the provided
    // material array. If not, we need to clean up the `group.materialIndex`
    // properties inside the groups and point at a (new) default material.
    let count = materials.len();
    if geometry.groups.iter().any(|g| g.material_index >= count) {
        let mut sanitized = BufferGeometry::clone(geometry);
        for group in &mut sanitized.groups {
            group.material_index = group.material_index.min(count);
        }
        *geometry = Rc::new(sanitized);
        // With a single material `mesh.material` is not the array upstream
        // adds the default to, and the groups are not looked at.
        if count > 1 {
            materials.push(MeshBasicNodeMaterial::phong(Color::from_hex(0xffffff)));
        }
    }

    if count > 1 {
        Mesh::with_materials(geometry.clone(), materials)
    } else {
        Mesh::new(geometry.clone(), materials.remove(0))
    }
}

/// `new FBXTreeParser().parse( tree )`.
fn parse_tree(tree: &Node) -> Result<ObjectRef, Error> {
    let connections = parse_connections(tree);
    let related = |id: f64| {
        connections
            .get(&key(id))
            .ok_or_else(|| unsupported(format!("object {id} without a connection")))
    };
    let objects = tree
        .node("Objects")
        .ok_or_else(|| unsupported("a file without Objects"))?;
    check_objects(objects)?;

    // `parseMaterials()`: unused materials, without any connection, are left
    // out.
    let mut materials = HashMap::new();
    for (id, node) in objects.nodes("Material") {
        if let Some(relationships) = connections.get(&key(id)) {
            materials.insert(key(id), parse_material(node, relationships)?);
        }
    }

    // `GeometryParser.parse()`
    let mut geometries = HashMap::new();
    for (id, node) in objects.nodes("Geometry") {
        match node.attr_type.as_str() {
            "Mesh" => {}
            "NurbsCurve" => return Err(unsupported("a NURBS curve")),
            _ => continue,
        }
        // Assume one model and get the geometric transform from that.
        let Some((parent, _)) = related(id)?.parents.first() else {
            continue;
        };
        let model = objects
            .node_at("Model", *parent)
            .ok_or_else(|| unsupported(format!("geometry {id} outside a model")))?;
        let transform = generate_transform(&TransformData::geometric(model));
        geometries.insert(key(id), Rc::new(mesh_geometry(node, &transform)?));
    }

    // `material.vertexColors = true` reaches every mesh that shares the
    // material, so it is settled before any mesh takes its copy.
    let model_nodes = objects.nodes("Model");
    let mut colored = HashSet::new();
    for (id, _) in model_nodes.iter().filter(|(_, n)| n.attr_type == "Mesh") {
        let parts = mesh_parts(related(*id)?, &geometries, &materials)?;
        if geometries[&key(parts.geometry)]
            .get_attribute("color")
            .is_some()
        {
            colored.extend(parts.materials.iter().map(|id| key(*id)));
        }
    }
    for id in colored {
        if let Some(material) = materials.get_mut(&id) {
            material.vertex_colors = true;
        }
    }

    // `parseModels()`
    let mut models = Vec::new();
    for (id, node) in model_nodes {
        let relationships = related(id)?;
        let object = match node.attr_type.as_str() {
            "Mesh" => {
                let parts = mesh_parts(relationships, &geometries, &materials)?;
                create_mesh(&parts, &mut geometries, &materials)
            }
            kind @ ("Camera" | "Light" | "NurbsCurve" | "LimbNode" | "Root") => {
                return Err(unsupported(format!("{kind} model")))
            }
            _ => Group::new(),
        };
        if node.get("LookAtProperty").is_some() {
            return Err(unsupported("LookAtProperty"));
        }
        {
            let mut object = object.borrow_mut();
            object.name = sanitize_node_name(&node.attr_name);
            if !node.attr_name.is_empty() {
                object
                    .user_data
                    .insert("originalName".to_string(), node.attr_name.clone().into());
            }
        }
        models.push(Model { id, node, object });
    }

    // `parseScene()`
    let scene = Group::new();
    for model in &models {
        for (parent, _) in &related(model.id)?.parents {
            if let Some(parent) = models.iter().find(|m| m.id == *parent) {
                parent.object.add(&model.object);
            }
        }
        if model.object.parent().is_none() {
            scene.add(&model.object);
        }
    }

    // `addGlobalSceneSettings()`
    let settings = tree.node("GlobalSettings");
    if let Some([r, g, b]) = settings.and_then(|s| s.triple("AmbientColor")) {
        if r != 0.0 || g != 0.0 || b != 0.0 {
            let mut color = Color::default();
            color.set_rgb(r, g, b, ColorSpace::Srgb);
            scene.add(&AmbientLight::new(color, 1.0));
        }
    }
    if let Some(factor) = settings.and_then(|s| s.number("UnitScaleFactor")) {
        scene
            .borrow_mut()
            .user_data
            .insert("unitScaleFactor".to_string(), factor.into());
    }

    scene.traverse(&mut |object| {
        let Some(model) = models.iter().find(|m| ObjectRef::ptr_eq(&m.object, object)) else {
            return;
        };
        let mut data = TransformData::model(model.node);
        data.parent = object.parent().map(|parent| {
            let parent = parent.borrow();
            (parent.matrix, parent.matrix_world)
        });
        object.apply_matrix4(&generate_transform(&data));
        object.update_world_matrix(false, false);
    });

    // if all the models where already combined in a single group, just return
    // that
    let children = scene.children();
    let scene = match children.as_slice() {
        [only] if only.borrow().is_group => {
            let user_data = scene.borrow().user_data.clone();
            only.borrow_mut().user_data.extend(user_data);
            only.clone()
        }
        _ => scene,
    };

    // Three.js uses Y-up, so rotate the scene when the file uses Z-up.
    if settings.and_then(|s| s.number("UpAxis")) == Some(2.0) {
        scene
            .borrow_mut()
            .set_rotation(-std::f64::consts::FRAC_PI_2, 0.0, 0.0);
    }

    Ok(scene)
}

/// `isFbxFormatASCII()`. Upstream's `read()` skips one character more each
/// time, so these are the characters it looks at, and one match is enough to
/// say no.
fn is_ascii_format(text: &str) -> bool {
    let correct = "Kaydara\\FBX\\Binary\\\\";
    let head: Vec<char> = text.chars().take(200).collect();
    !correct
        .chars()
        .enumerate()
        .any(|(i, c)| head.get(i * (i + 1) / 2) == Some(&c))
}

/// `getFbxVersion()`.
fn fbx_version(text: &str) -> Option<f64> {
    text.match_indices("FBXVersion: ")
        .map(|(i, label)| &text[i + label.len()..])
        .find(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .map(parse_int)
}

impl FbxLoader {
    /// `new FBXLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously: the scene, a `Group`.
    pub fn load<P: AsRef<Path>>(&self, path: P) -> Result<ObjectRef, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&bytes))
    }

    /// `loader.parse( buffer )`.
    pub fn parse(&self, buffer: &[u8]) -> Result<ObjectRef, Error> {
        if buffer.starts_with(b"Kaydara FBX Binary  \0") {
            return Err(unsupported("a binary file"));
        }
        let text = String::from_utf8_lossy(buffer);
        if !is_ascii_format(&text) {
            return Err(unsupported("Unknown format."));
        }
        let version = fbx_version(&text)
            .ok_or_else(|| unsupported("Cannot find the version number for the file given."))?;
        if version < 7000.0 {
            return Err(unsupported(format!("FileVersion: {version}")));
        }
        parse_tree(&parse_text(&text)?)
    }
}
