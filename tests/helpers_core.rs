//! The helpers gate (issue #300): `tools/helpers_reference.mjs` runs
//! three.js' own `src/helpers/` and `examples/jsm/helpers/` classes (and the
//! `Octree` one of them draws) from the pinned checkout under node
//! and prints what each builds; this test builds the same helpers with the
//! same inputs and compares the two node for node: type, visibility,
//! `matrixAutoUpdate`, position, quaternion, scale, local and world matrices,
//! every geometry attribute and the index, and the material's type
//! (`LineBasicMaterial` or `MeshBasicMaterial`; see `material_type`), side,
//! colour and flags.
//!
//! The reference is computed live, not checked in, so the comparison is
//! always against three.js itself. A missing `node` or checkout fails the test
//! rather than skipping it: without them there is no gate.
//!
//! Each scenario below mirrors the one of the same name in the script; a
//! change to one is a change to both. Where three's `root.updateMatrixWorld()`
//! runs a helper's `updateMatrixWorld` override, the port calls the scene's
//! update and then the helper's `update_matrix_world` (see
//! `three_rs::helpers`).
//!
//! Tolerances: geometry arrays are `Float32Array`s on both sides, filled from
//! `f64` arithmetic whose order may differ, so they get a relative 1e-6;
//! everything else is `f64` on both sides and gets 1e-9.
//!
//! Three's helpers all set `toneMapped: false`, `RapierHelper` excepted, which
//! the port's materials have no field for: the test checks the reference says
//! `false` and drops it from the comparison.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::process::Command;

use serde_json::{json, Map, Value};
use three_rs::addons::controls::PointerEvent;
use three_rs::addons::helpers::{
    AnimationPathHelper, AnimationPathHelperOptions, DebugRenderBuffers, OctreeHelper,
    RapierHelper, VertexNormalsHelper, VertexTangentsHelper, ViewHelper,
};
use three_rs::addons::math::{Capsule, Octree, OctreeCollision};
use three_rs::animation::{AnimationClip, InterpolationMode, KeyframeTrack};
use three_rs::cameras::RenderCamera;
use three_rs::core::{BufferAttribute, Index, Object3D, ObjectRef};
use three_rs::geometries::{box_geometry, sphere_geometry};
use three_rs::helpers::{
    ArrowHelper, AxesHelper, Box3Helper, BoxHelper, CameraHelper, DirectionalLightHelper,
    HemisphereLightHelper, PlaneHelper, PointLightHelper, PolarGridHelper, SkeletonHelper,
    SpotLightHelper,
};
use three_rs::lights::{DirectionalLight, HemisphereLight, PointLight, SpotLight};
use three_rs::materials::{MaterialKind, MeshBasicNodeMaterial, Side};
use three_rs::math::{Box3, Color, Plane, Quaternion, Ray, Sphere, Vector3, Vector4};
use three_rs::objects::{Bone, Group, Mesh, Skeleton, SkinnedMesh};
use three_rs::testing::three_js_dir;
use three_rs::{OrthographicCamera, PerspectiveCamera};

// --- Reference ---------------------------------------------------------------

fn reference() -> Value {
    let three_dir = three_js_dir();
    let module = three_dir.join("build/three.module.js");
    assert!(
        module.is_file(),
        "the helpers gate needs the pinned three.js checkout: {} is missing \
         (set THREE_JS_DIR)",
        module.display()
    );

    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/helpers_reference.mjs");
    let output = Command::new("node")
        .arg(script)
        .arg(&three_dir)
        .output()
        .unwrap_or_else(|error| panic!("the helpers gate needs node on PATH: {error}"));
    assert!(
        output.status.success(),
        "{script} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    serde_json::from_slice(&output.stdout).expect("the reference script prints JSON")
}

// --- The port's side of the dump ----------------------------------------------

fn floats(values: impl IntoIterator<Item = f64>) -> Value {
    Value::Array(values.into_iter().map(|v| json!(v)).collect())
}

fn color(c: Color) -> Value {
    floats([c.r, c.g, c.b])
}

/// Three's `material.type` for a port material. `LineBasicNodeMaterial` is an
/// alias of `MeshBasicNodeMaterial` with no kind of its own (both are
/// `MaterialKind::Basic`); what tells `::line()` from `::new()` is
/// `refraction_ratio`, 0 where three's class has no `refractionRatio`
/// (`LineBasicMaterial`) and `MeshBasicMaterial`'s 0.98 otherwise. Any other
/// combination is named by its parts, so it fails the comparison.
fn material_type(m: &MeshBasicNodeMaterial) -> String {
    match (m.kind, m.refraction_ratio) {
        (MaterialKind::Basic, 0.0) => "LineBasicMaterial".to_owned(),
        (MaterialKind::Basic, 0.98) => "MeshBasicMaterial".to_owned(),
        (MaterialKind::Points, _) => "PointsMaterial".to_owned(),
        (MaterialKind::Sprite, _) => "SpriteMaterial".to_owned(),
        (kind, ratio) => format!("{kind:?} with refraction_ratio {ratio}"),
    }
}

/// Three's `FrontSide`, `BackSide` and `DoubleSide` constants.
fn side(side: Side) -> Value {
    json!(match side {
        Side::Front => 0,
        Side::Back => 1,
        Side::Double => 2,
    })
}

/// `dump( object )` in the script, without `material.toneMapped`.
fn dump(node: &ObjectRef) -> Value {
    let object = node.borrow();

    // The script leaves out the quad every sprite shares.
    let geometry = object.geometry().filter(|_| !object.payload.is_sprite());
    let geometry = geometry.map_or(Value::Null, |geometry| {
        let index = match &geometry.index {
            None => Value::Null,
            Some(Index::U16(values)) => json!(values),
            Some(Index::U32(values)) => json!(values),
        };
        let attributes: BTreeMap<_, _> = geometry
            .attributes()
            .map(|(name, attribute)| {
                (
                    name.to_owned(),
                    json!({
                        "itemSize": attribute.item_size,
                        "array": floats(attribute.array().iter().map(|&v| f64::from(v))),
                    }),
                )
            })
            .collect();
        json!({ "index": index, "attributes": attributes })
    });

    let material = object.material().map_or(Value::Null, |m| {
        let mut value = json!({
            "type": material_type(m),
            "side": side(m.side),
            "color": color(m.color),
            "opacity": m.opacity,
            "transparent": m.transparent,
            "depthTest": m.depth_test,
            "depthWrite": m.depth_write,
            "vertexColors": m.vertex_colors,
            "wireframe": m.wireframe,
            "fog": m.fog,
        });
        if m.kind == MaterialKind::Points {
            value["size"] = json!(m.size);
            value["sizeAttenuation"] = json!(m.size_attenuation);
        }
        value
    });

    let q = object.quaternion;
    let value = json!({
        "type": object.object_type,
        "visible": object.visible,
        "matrixAutoUpdate": object.matrix_auto_update,
        "position": floats([object.position.x, object.position.y, object.position.z]),
        "quaternion": floats([q.x, q.y, q.z, q.w]),
        "scale": floats([object.scale.x, object.scale.y, object.scale.z]),
        "matrix": floats(object.matrix.elements),
        "matrixWorld": floats(object.matrix_world.elements),
        "geometry": geometry,
        "material": material,
    });
    drop(object);

    let mut value = value;
    value["children"] = Value::Array(node.children().iter().map(dump).collect());
    value
}

// --- Comparison ----------------------------------------------------------------

fn compare(path: &str, expected: &Value, actual: &Value, failures: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Number(e), Value::Number(a)) => {
            let (e, a) = (e.as_f64().unwrap(), a.as_f64().unwrap());
            let tolerance = if path.contains(".geometry.") {
                1e-6 * e.abs().max(a.abs()).max(1.0)
            } else {
                1e-9 * e.abs().max(a.abs()).max(1.0)
            };
            if (e - a).abs() > tolerance {
                failures.push(format!("{path}: three {e}, port {a}"));
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            if e.len() != a.len() {
                failures.push(format!(
                    "{path}: three has {} items, port {}",
                    e.len(),
                    a.len()
                ));
                return;
            }
            for (i, (e, a)) in e.iter().zip(a).enumerate() {
                compare(&format!("{path}[{i}]"), e, a, failures);
            }
        }
        (Value::Object(e), Value::Object(a)) => {
            let mut e: Map<String, Value> = e.clone();
            if path.ends_with(".material") {
                match e.remove("toneMapped") {
                    Some(Value::Bool(false)) => {}
                    Some(Value::Bool(true)) if path.starts_with("rapier.") => {}
                    other => failures.push(format!(
                        "{path}.toneMapped: three {other:?}, the port only has false"
                    )),
                }
            }
            let keys: std::collections::BTreeSet<&String> = e.keys().chain(a.keys()).collect();
            for key in keys {
                match (e.get(key), a.get(key)) {
                    (Some(ev), Some(av)) => compare(&format!("{path}.{key}"), ev, av, failures),
                    (Some(_), None) => failures.push(format!("{path}.{key}: missing in the port")),
                    (None, Some(_)) => failures.push(format!("{path}.{key}: not in three")),
                    (None, None) => unreachable!(),
                }
            }
        }
        _ if expected == actual => {}
        _ => failures.push(format!("{path}: three {expected}, port {actual}")),
    }
}

// --- Scenarios -------------------------------------------------------------------

fn transformed_root() -> ObjectRef {
    let root = Object3D::new_node();
    {
        let mut object = root.borrow_mut();
        object.position.set(0.25, -1.0, 2.0);
        object.set_rotation(0.1, 0.2, 0.3);
        object.scale.set(1.5, 1.5, 1.5);
    }
    root
}

fn normalized(x: f64, y: f64, z: f64) -> Vector3 {
    Vector3::new(x, y, z).normalized()
}

fn hex(hex: u32) -> Color {
    Color::from_hex(hex)
}

fn light_target(light: &ObjectRef) -> ObjectRef {
    light
        .borrow()
        .light()
        .and_then(|light| light.target.clone())
        .expect("the light has a target")
}

fn set_light_color(light: &ObjectRef, color: Color) {
    light.borrow_mut().light_mut().unwrap().light.color = color;
}

fn stages(stages: Vec<(&str, Value)>) -> Value {
    Value::Object(stages.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn axes_default() -> Value {
    let helper = AxesHelper::default();
    stages(vec![("built", dump(&helper.node))])
}

fn axes_colors() -> Value {
    let helper = AxesHelper::new(2.5);
    let built = dump(&helper.node);
    helper.set_colors(hex(0x123456), hex(0xabcdef), hex(0xff8800));
    stages(vec![("built", built), ("colored", dump(&helper.node))])
}

fn arrow_default() -> Value {
    let root = transformed_root();
    let helper = ArrowHelper::default();
    root.add(&helper.node);
    root.update_matrix_world(false);
    stages(vec![("built", dump(&helper.node))])
}

fn arrow_full() -> Value {
    let root = transformed_root();
    let helper = ArrowHelper::new(
        normalized(1.0, 2.0, 3.0),
        Vector3::new(1.0, -2.0, 0.5),
        3.0,
        hex(0x00ff88),
        Some(0.7),
        Some(0.4),
    );
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    helper.set_length(5.0, None, None);
    helper.set_color(hex(0x112233));
    helper.set_direction(&normalized(-1.0, 0.5, 0.25));
    root.update_matrix_world(false);

    stages(vec![("built", built), ("changed", dump(&helper.node))])
}

fn arrow_up() -> Value {
    let helper = ArrowHelper::new(
        Vector3::new(0.0, 1.0, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
        1.0,
        hex(0xffff00),
        None,
        None,
    );
    helper.node.update_matrix_world(false);
    stages(vec![("built", dump(&helper.node))])
}

fn arrow_down() -> Value {
    let helper = ArrowHelper::new(
        Vector3::new(0.0, -1.0, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
        2.0,
        hex(0xffff00),
        None,
        None,
    );
    helper.node.update_matrix_world(false);
    stages(vec![("built", dump(&helper.node))])
}

fn box_helper() -> Value {
    let root = transformed_root();
    let group = Group::new();
    group.borrow_mut().position.set(-1.0, 0.0, 0.0);
    let mesh = Mesh::new(
        std::rc::Rc::new(box_geometry(1.0, 2.0, 3.0, 1, 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    {
        let mut object = mesh.borrow_mut();
        object.position.set(1.0, 2.0, 3.0);
        object.set_rotation(0.3, 0.4, 0.5);
        object.scale.set(1.0, 2.0, 0.5);
    }
    group.add(&mesh);
    root.add(&group);

    let mut helper = BoxHelper::new(Some(mesh.clone()), hex(0xff0000));
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    mesh.borrow_mut().position.set(-2.0, 0.0, 1.0);
    helper.update();
    root.update_matrix_world(false);
    let moved = dump(&helper.node);

    let sphere = Mesh::new(
        std::rc::Rc::new(sphere_geometry(1.0, 32, 16)),
        MeshBasicNodeMaterial::new(),
    );
    sphere.borrow_mut().position.set(0.0, 3.0, 0.0);
    root.add(&sphere);
    root.update_matrix_world(false);
    helper.set_from_object(sphere);

    stages(vec![
        ("built", built),
        ("moved", moved),
        ("sphere", dump(&helper.node)),
    ])
}

fn box_helper_no_object() -> Value {
    // Every `BoxHelper` shares the module's `_box` (a thread local here), so
    // one built with no object draws whatever box the last `update()`
    // measured. Measure one here, so the scenario does not depend on the
    // ones before it.
    let seed = Mesh::new(
        std::rc::Rc::new(box_geometry(2.0, 1.0, 0.5, 1, 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    seed.borrow_mut().position.set(1.0, -1.0, 2.0);
    BoxHelper::new(Some(seed), hex(0xffff00));

    let mut helper = BoxHelper::new(None, hex(0x00ff00));
    let built = dump(&helper.node);

    let sphere = Mesh::new(
        std::rc::Rc::new(sphere_geometry(0.5, 32, 16)),
        MeshBasicNodeMaterial::new(),
    );
    sphere.borrow_mut().position.set(-2.0, 0.0, 1.0);
    helper.set_from_object(sphere);

    stages(vec![("built", built), ("set", dump(&helper.node))])
}

fn box3_helper() -> Value {
    let root = transformed_root();
    let mut helper = Box3Helper::new(
        Box3::new(Vector3::new(-1.0, 0.0, 2.0), Vector3::new(3.0, 4.0, 5.0)),
        hex(0x00ffff),
    );
    root.add(&helper.node);
    let built = dump(&helper.node);

    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let updated = dump(&helper.node);

    helper.box3.min.set(0.0, -2.0, -1.0);
    helper.box3.max.set(0.5, 2.0, 1.0);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let resized = dump(&helper.node);

    helper.box3.min.set(-3.0, -1.0, 0.0);
    helper.box3.max.set(-1.0, 1.0, 4.0);
    helper.update_matrix_world(true);

    stages(vec![
        ("built", built),
        ("updated", updated),
        ("resized", resized),
        ("forced", dump(&helper.node)),
    ])
}

fn plane_helper() -> Value {
    let root = transformed_root();
    let mut helper = PlaneHelper::new(
        Plane::new(normalized(1.0, 1.0, 0.0), -2.0),
        3.0,
        hex(0xff00ff),
    );
    root.add(&helper.node);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let updated = dump(&helper.node);

    helper.plane.normal.set(0.0, 0.0, 1.0);
    helper.plane.constant = 1.5;
    helper.size = 2.0;
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let changed = dump(&helper.node);

    helper.plane.normal = normalized(0.0, -1.0, 1.0);
    helper.plane.constant = 0.5;
    helper.update_matrix_world(true);

    stages(vec![
        ("updated", updated),
        ("changed", changed),
        ("forced", dump(&helper.node)),
    ])
}

fn polar_default() -> Value {
    let node = PolarGridHelper::new(10.0, 16, 8, 64, hex(0x444444), hex(0x888888));
    stages(vec![("built", dump(&node))])
}

fn polar_custom() -> Value {
    let node = PolarGridHelper::new(5.0, 6, 3, 12, hex(0xff0000), hex(0x00ff00));
    stages(vec![("built", dump(&node))])
}

fn polar_one_sector() -> Value {
    let node = PolarGridHelper::new(2.0, 1, 2, 8, hex(0x444444), hex(0x888888));
    stages(vec![("built", dump(&node))])
}

fn directional() -> Value {
    let root = transformed_root();
    let light = DirectionalLight::new(hex(0xffaa33), 2.0);
    light.borrow_mut().position.set(5.0, 10.0, 7.5);
    light_target(&light)
        .borrow_mut()
        .position
        .set(1.0, 0.0, -2.0);
    root.add(&light);

    let helper = DirectionalLightHelper::new(&light, 2.0, None);
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    set_light_color(&light, hex(0x3366ff));
    light.borrow_mut().position.set(-3.0, 4.0, 1.0);
    helper.update();
    root.update_matrix_world(false);

    stages(vec![("built", built), ("updated", dump(&helper.node))])
}

fn directional_colored() -> Value {
    let root = Object3D::new_node();
    let light = DirectionalLight::new(hex(0xffffff), 1.0);
    root.add(&light);

    let helper = DirectionalLightHelper::new(&light, 1.0, Some(hex(0xaabbcc)));
    root.add(&helper.node);
    root.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

fn hemisphere() -> Value {
    let root = transformed_root();
    let light = HemisphereLight::new(hex(0x123456), hex(0xabc012), 0.6);
    light.borrow_mut().position.set(2.0, 3.0, -1.0);
    root.add(&light);

    let helper = HemisphereLightHelper::new(&light, 1.5, None);
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    set_light_color(&light, hex(0xff0000));
    light.borrow_mut().light_mut().unwrap().ground_color = hex(0x0000ff);
    light.borrow_mut().position.set(0.0, -1.0, 1.0);
    helper.update();
    root.update_matrix_world(false);

    stages(vec![("built", built), ("updated", dump(&helper.node))])
}

fn hemisphere_colored() -> Value {
    let root = Object3D::new_node();
    let light = HemisphereLight::new(hex(0x123456), hex(0xabc012), 0.6);
    root.add(&light);

    let helper = HemisphereLightHelper::new(&light, 1.0, Some(hex(0xabc012)));
    root.add(&helper.node);
    root.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

fn point() -> Value {
    let root = transformed_root();
    let light = PointLight::new(hex(0x00ff00), 1.0, 100.0);
    light.borrow_mut().position.set(1.0, 2.0, 3.0);
    root.add(&light);

    let helper = PointLightHelper::new(&light, 0.5, None);
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    set_light_color(&light, hex(0xff00ff));
    helper.update();
    root.update_matrix_world(false);

    stages(vec![("built", built), ("updated", dump(&helper.node))])
}

fn point_colored() -> Value {
    let root = Object3D::new_node();
    let light = PointLight::new(hex(0x00ff00), 1.0, 0.0);
    root.add(&light);

    let helper = PointLightHelper::new(&light, 1.0, Some(hex(0xaaaaaa)));
    root.add(&helper.node);
    root.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

fn spot() -> Value {
    let root = transformed_root();
    let light = SpotLight::new(hex(0xff8844), 1.0);
    light.borrow_mut().position.set(3.0, 5.0, 2.0);
    light_target(&light)
        .borrow_mut()
        .position
        .set(0.0, 0.0, -1.0);
    {
        let mut object = light.borrow_mut();
        let spot = object.light_mut().unwrap();
        spot.angle = 0.4;
        spot.distance = 20.0;
    }
    root.add(&light);

    // Built with no parent, so `update()` copies the light's world matrix;
    // after `add()` the next `update()` takes the parent's out of it.
    let helper = SpotLightHelper::new(&light, None);
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    helper.update();
    root.update_matrix_world(false);

    stages(vec![("built", built), ("updated", dump(&helper.node))])
}

fn spot_colored() -> Value {
    let light = SpotLight::new(hex(0xffffff), 1.0);
    let helper = SpotLightHelper::new(&light, Some(hex(0x00ffff)));
    helper.node.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

/// `skeleton()` in the script: the bones under a transformed root.
struct Rig {
    root: ObjectRef,
    character: ObjectRef,
    b0: ObjectRef,
    b1: ObjectRef,
}

fn skeleton() -> Rig {
    let root = transformed_root();
    let character = Group::new();
    character.borrow_mut().position.set(0.0, 1.0, 0.0);
    root.add(&character);

    let bone = |x: f64, y: f64, z: f64| {
        let bone = Bone::new();
        bone.borrow_mut().position.set(x, y, z);
        bone
    };

    let b0 = bone(0.0, 1.0, 0.0);
    character.add(&b0);

    let b1 = bone(0.0, 1.0, 0.5);
    b1.borrow_mut().set_rotation(0.0, 0.0, 0.3);
    b0.add(&b1);

    let b2 = bone(0.5, 1.0, 0.0);
    b1.add(&b2);

    let b3 = bone(-1.0, 0.5, 0.0);
    b0.add(&b3);

    // A bone under a non-bone: in the list, but no segment to its parent.
    let holder = Object3D::new_node();
    holder.borrow_mut().position.set(0.0, 0.0, 1.0);
    b1.add(&holder);
    let b4 = bone(0.0, 0.5, 0.0);
    holder.add(&b4);

    Rig {
        root,
        character,
        b0,
        b1,
    }
}

fn skeleton_scenario() -> Value {
    let Rig {
        root,
        character,
        b1,
        ..
    } = skeleton();
    let helper = SkeletonHelper::new(&character);
    root.add(&helper.node);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let built = dump(&helper.node);

    b1.borrow_mut().set_rotation(0.5, 0.0, -0.2);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let posed = dump(&helper.node);

    character.borrow_mut().position.set(0.5, 1.0, -0.5);
    b1.borrow_mut().set_rotation(-0.4, 0.2, 0.0);
    character.update_matrix_world(false);
    helper.update_matrix_world(false);
    let unforced = dump(&helper.node);
    helper.update_matrix_world(true);

    stages(vec![
        ("built", built),
        ("posed", posed),
        ("unforced", unforced),
        ("forced", dump(&helper.node)),
    ])
}

fn skeleton_bone_root() -> Value {
    let Rig { root, b0, .. } = skeleton();
    let helper = SkeletonHelper::new(&b0);
    root.add(&helper.node);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

fn skeleton_skinned() -> Value {
    let root = transformed_root();
    let mesh = SkinnedMesh::new(
        std::rc::Rc::new(box_geometry(1.0, 3.0, 1.0, 1, 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    {
        let mut object = mesh.borrow_mut();
        object.position.set(0.5, 0.0, -1.0);
        object.set_rotation(0.0, 0.4, 0.0);
    }
    root.add(&mesh);

    let b0 = Bone::new();
    b0.borrow_mut().position.set(0.0, -1.5, 0.0);
    let b1 = Bone::new();
    {
        let mut object = b1.borrow_mut();
        object.position.set(0.0, 1.5, 0.0);
        object.set_rotation(0.2, 0.0, 0.0);
    }
    let b2 = Bone::new();
    b2.borrow_mut().position.set(0.0, 1.5, 0.25);
    b0.add(&b1);
    b1.add(&b2);
    mesh.add(&b0);
    let skeleton = Skeleton::new(vec![b0, b1.clone(), b2], None);
    SkinnedMesh::bind(&mesh, std::rc::Rc::new(RefCell::new(skeleton)), None);

    let helper = SkeletonHelper::new(&mesh);
    root.add(&helper.node);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let built = dump(&helper.node);

    helper.set_colors(hex(0xff8800), hex(0x8800ff));
    let colored = dump(&helper.node);

    b1.borrow_mut().set_rotation(-0.3, 0.1, 0.2);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);

    stages(vec![
        ("built", built),
        ("colored", colored),
        ("posed", dump(&helper.node)),
    ])
}

fn vector3(v: Vector3) -> Value {
    floats([v.x, v.y, v.z])
}

/// `cameraHelper( camera )` in the script, for a camera already posed. `zoom`
/// sets its zoom to 2 and updates its projection.
fn camera_scenario<C: RenderCamera>(mut camera: C, zoom: impl FnOnce(&mut C)) -> Value {
    let root = transformed_root();
    camera.update_matrix_world();
    let helper = CameraHelper::new(&camera);
    root.add(&helper.node);
    root.update_matrix_world(false);
    let built = dump(&helper.node);

    zoom(&mut camera);
    helper.update(&camera);
    helper.set_colors(
        hex(0x112233),
        hex(0x445566),
        hex(0x778899),
        hex(0xaabbcc),
        hex(0xddeeff),
    );

    stages(vec![("built", built), ("updated", dump(&helper.node))])
}

fn camera_perspective() -> Value {
    let mut camera = PerspectiveCamera::new(60.0, 1.5, 0.5, 20.0);
    camera.node.borrow_mut().position.set(1.0, 2.0, 3.0);
    camera.look_at(&Vector3::ZERO);
    camera_scenario(camera, |camera| {
        camera.zoom = 2.0;
        camera.update_projection_matrix();
    })
}

fn camera_orthographic() -> Value {
    let mut camera = OrthographicCamera::new(-2.0, 3.0, 1.5, -1.0, 0.5, 20.0);
    camera.object.position.set(1.0, 2.0, 3.0);
    camera.look_at(&Vector3::ZERO);
    camera_scenario(camera, |camera| {
        camera.zoom = 2.0;
        camera.update_projection_matrix();
    })
}

/// The mesh of `vertexHelper()` in the script, under a transformed root.
/// The root comes along: a child does not keep its parent alive.
fn vertex_mesh() -> (ObjectRef, ObjectRef) {
    let root = transformed_root();
    let mut geometry = box_geometry(1.0, 2.0, 3.0, 1, 1, 1);
    // The port has no `computeTangents()`; any vectors do.
    let tangents = (0..24).flat_map(|i| [(i % 3) as f32 - 1.0, (i % 5) as f32 * 0.25, 0.5, 1.0]);
    geometry.set_attribute("tangent", BufferAttribute::new(tangents.collect(), 4));
    let mesh = Mesh::new(std::rc::Rc::new(geometry), MeshBasicNodeMaterial::new());
    {
        let mut object = mesh.borrow_mut();
        object.position.set(1.0, 2.0, 3.0);
        object.set_rotation(0.3, 0.4, 0.5);
        object.scale.set(1.0, 2.0, 0.5);
    }
    root.add(&mesh);
    root.update_matrix_world(false);
    (root, mesh)
}

fn move_vertex_mesh(mesh: &ObjectRef) {
    let mut object = mesh.borrow_mut();
    object.position.set(-2.0, 0.0, 1.0);
    object.scale.set(-1.0, 1.0, 3.0);
}

fn vertex_normals_scenario(size: f64, color: Color) -> Value {
    let (_root, mesh) = vertex_mesh();
    let mut helper = VertexNormalsHelper::new(&mesh, size, color);
    helper.node.update_matrix_world(false);
    let built = dump(&helper.node);

    move_vertex_mesh(&mesh);
    helper.size = 0.5;
    helper.update();

    stages(vec![("built", built), ("moved", dump(&helper.node))])
}

fn vertex_normals() -> Value {
    vertex_normals_scenario(1.0, hex(0xff0000))
}

fn vertex_normals_colored() -> Value {
    vertex_normals_scenario(2.5, hex(0x3366ff))
}

fn vertex_tangents_scenario(size: f64, color: Color) -> Value {
    let (_root, mesh) = vertex_mesh();
    let mut helper = VertexTangentsHelper::new(&mesh, size, color);
    helper.node.update_matrix_world(false);
    let built = dump(&helper.node);

    move_vertex_mesh(&mesh);
    helper.size = 0.5;
    helper.update();

    stages(vec![("built", built), ("moved", dump(&helper.node))])
}

fn vertex_tangents() -> Value {
    vertex_tangents_scenario(1.0, hex(0x00ffff))
}

fn vertex_tangents_colored() -> Value {
    vertex_tangents_scenario(2.5, hex(0x3366ff))
}

/// `animatedObject( interpolation )` in the script: root, parent, object and
/// clip. The track is named for the object's name here, its uuid there.
fn animated_object(
    interpolation: Option<InterpolationMode>,
) -> (ObjectRef, ObjectRef, ObjectRef, AnimationClip) {
    let root = transformed_root();
    let parent = Group::new();
    {
        let mut group = parent.borrow_mut();
        group.position.set(0.0, 1.0, 0.0);
        group.set_rotation(0.0, 0.5, 0.0);
    }
    let object = Object3D::new_node();
    object.borrow_mut().name = "mover".to_owned();
    parent.add(&object);
    root.add(&parent);

    let scale = KeyframeTrack::vector("mover.scale", vec![0.0], vec![1.0; 3], None);
    let position = KeyframeTrack::vector(
        "mover.position",
        vec![0.0, 0.5, 2.0],
        vec![0.0, 0.0, 0.0, 1.0, 2.0, 3.0, -1.0, 4.0, 0.5],
        interpolation,
    );
    let clip = AnimationClip::from_tracks("move", vec![scale.unwrap(), position.unwrap()]);
    (root, parent, object, clip)
}

fn animation_path() -> Value {
    let (root, parent, object, clip) = animated_object(None);
    let helper = AnimationPathHelper::new(&clip, &object, &AnimationPathHelperOptions::default());
    root.add(&helper.node);
    root.update_matrix_world(false);
    helper.update_matrix_world(false);
    let built = dump(&helper.node);

    parent.borrow_mut().position.set(2.0, 0.0, -1.0);
    helper.set_color(hex(0x123456));
    helper.set_marker_color(hex(0xabcdef));
    helper.update_matrix_world(false);
    // The renderer's own update comes after, and must leave the matrices be.
    root.update_matrix_world(true);

    stages(vec![("built", built), ("moved", dump(&helper.node))])
}

fn animation_path_options() -> Value {
    let (_root, _parent, object, clip) = animated_object(Some(InterpolationMode::Smooth));

    let mut options = AnimationPathHelperOptions::default();
    options.color = hex(0x0000ff);
    options.marker_color = hex(0xffff00);
    options.divisions = 7;
    options.marker_size = 9.0;
    let markers = AnimationPathHelper::new(&clip, &object, &options);

    let mut options = AnimationPathHelperOptions::default();
    options.divisions = 3;
    options.show_markers = false;
    let line = AnimationPathHelper::new(&clip, &object, &options);
    assert!(line.points.is_none());

    stages(vec![
        ("markers", dump(&markers.node)),
        ("line", dump(&line.node)),
    ])
}

fn animation_path_no_track() -> Value {
    let (root, _parent, _object, clip) = animated_object(None);
    let other = Object3D::new_node();
    let helper = AnimationPathHelper::new(&clip, &other, &AnimationPathHelperOptions::default());
    root.add(&helper.node);
    helper.update_matrix_world(false);
    root.update_matrix_world(false);

    stages(vec![("built", dump(&helper.node))])
}

fn rapier() -> Value {
    let helper = RapierHelper::new();
    helper.update(DebugRenderBuffers {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0, 2.0, 3.0, -1.0, 0.0, 0.5],
        colors: vec![
            1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.5, 0.0, 1.0, 0.0, 0.5,
        ],
    });

    stages(vec![("updated", dump(&helper.node))])
}

fn octree() -> Value {
    // A shape pushed off one edge just touches the next triangle on it, and the
    // last bit decides whether that is another hit. A quaternion keeps `sin()`
    // and `cos()`, which differ there between node and Rust, out of the pose.
    let root = Object3D::new_node();
    {
        let mut object = root.borrow_mut();
        object.position.set(0.25, -1.0, 2.0);
        object.set_rotation_from_quaternion(&Quaternion::new(0.1, 0.7, 0.1, 0.7));
        object.scale.set(1.5, 1.5, 1.5);
    }
    let mesh = |geometry| Mesh::new(std::rc::Rc::new(geometry), MeshBasicNodeMaterial::new());
    let floor = mesh(box_geometry(6.0, 1.0, 6.0, 3, 1, 3));
    floor.borrow_mut().position.set(0.0, -1.0, 0.0);
    let ball = mesh(sphere_geometry(1.5, 12, 8).to_non_indexed());
    ball.borrow_mut().position.set(1.0, 1.0, 0.0);
    let hidden = mesh(sphere_geometry(20.0, 32, 16));
    hidden.borrow_mut().layers.set(3);
    for mesh in [&floor, &ball, &hidden] {
        root.add(mesh);
    }

    let mut octree = Octree::new();
    octree.from_graph_node(&root);
    let helper = OctreeHelper::new(&octree, hex(0xffff00));
    let built = dump(&helper.node);

    let at = |x: f64, y: f64, z: f64| {
        let mut v = Vector3::new(x, y, z);
        v.apply_matrix4(&root.borrow().matrix_world);
        v
    };
    let contact = |hit: Option<OctreeCollision>| {
        hit.map_or(
            Value::Null,
            |hit| json!({ "normal": vector3(hit.normal), "depth": hit.depth }),
        )
    };

    let (mut rays, mut spheres, mut boxes, mut capsules) = (vec![], vec![], vec![], vec![]);
    for [x, y, z] in [
        [0.0, 0.0, 0.0],
        [1.0, 2.2, 0.3],
        [-2.0, -0.4, 1.0],
        [2.9, -0.6, -2.8],
        [-1.0, 9.0, 0.0],
        [2.0, 1.0, 0.7],
    ] {
        let ray = Ray::new(at(x, y + 5.0, z), normalized(0.05, -1.0, 0.1));
        rays.push(octree.ray_intersect(&ray).map_or(Value::Null, |hit| {
            let t = hit.triangle;
            json!({
                "distance": hit.distance,
                "position": vector3(hit.position),
                "triangle": floats([t.a, t.b, t.c].into_iter().flat_map(|v| v.to_array())),
            })
        }));
        spheres.push(contact(
            octree.sphere_intersect(&Sphere::new(at(x, y, z), 0.6)),
        ));
        let min = at(x, y, z);
        let mut max = min;
        max.add_scalar(0.7);
        boxes.push(contact(octree.box_intersect(&Box3::new(min, max))));
        capsules.push(contact(octree.capsule_intersect(&Capsule::new(
            at(x, y, z),
            at(x, y + 1.0, z),
            0.35,
        ))));
    }

    let mut coarse = Octree::new();
    coarse.max_level = 1;
    coarse.triangles_per_leaf = 20;
    coarse.from_graph_node(&ball);
    helper.update(&coarse);

    stages(vec![
        ("built", built),
        ("updated", dump(&helper.node)),
        ("rays", Value::Array(rays)),
        ("spheres", Value::Array(spheres)),
        ("boxes", Value::Array(boxes)),
        ("capsules", Value::Array(capsules)),
    ])
}

fn view() -> Value {
    let mut camera = PerspectiveCamera::new(50.0, 1.0, 0.1, 2000.0);
    let reset = |camera: &mut PerspectiveCamera| {
        camera.node.borrow_mut().position.set(3.0, 4.0, 5.0);
        camera.look_at(&Vector3::new(1.0, 0.0, 0.0));
    };
    reset(&mut camera);

    let mut helper = ViewHelper::new(800.0, 500.0);
    helper.center.set(1.0, 0.0, 0.0);
    let viewport = |helper: &ViewHelper| {
        let Vector4 { x, y, z, w } = helper.viewport();
        floats([x, y, z, w])
    };

    let corner = viewport(&helper);
    helper.update_matrix_world(&camera.node.borrow());
    let built = dump(&helper.node);
    helper.location.right = 10.0;
    helper.location.bottom = 20.0;
    let inset = viewport(&helper);
    helper.location.left = Some(30.0);
    helper.location.top = Some(40.0);
    let top_left = viewport(&helper);
    helper.location.left = None;
    helper.location.top = None;

    let pose = |camera: &PerspectiveCamera, helper: &ViewHelper| {
        let object = camera.node.borrow();
        let (p, q) = (object.position, object.quaternion);
        let animating = if helper.animating() { 1.0 } else { 0.0 };
        floats([p.x, p.y, p.z, q.x, q.y, q.z, q.w, animating])
    };
    let mut clicks = Vec::new();
    for y in (0..=128).step_by(8) {
        for x in (0..=128).step_by(8) {
            reset(&mut camera);
            helper.update_matrix_world(&camera.node.borrow());
            let event = PointerEvent {
                client_x: 662.0 + f64::from(x),
                client_y: 352.0 + f64::from(y),
                ..PointerEvent::default()
            };
            if !helper.handle_click(&event, &camera.node.borrow()) {
                clicks.push(Value::Null);
                continue;
            }
            assert!(
                !helper.handle_click(&event, &camera.node.borrow()),
                "a click during a turn is ignored"
            );

            helper.update(0.05, &mut camera.node.borrow_mut());
            let turning = pose(&camera, &helper);
            for _ in 0..20 {
                helper.update(0.1, &mut camera.node.borrow_mut());
            }
            clicks.push(json!({ "turning": turning, "turned": pose(&camera, &helper) }));
        }
    }

    stages(vec![
        ("built", built),
        ("corner", corner),
        ("inset", inset),
        ("top_left", top_left),
        ("clicks", Value::Array(clicks)),
    ])
}

/// Builds one scenario's stages, as the script's function of the same name.
type Scenario = fn() -> Value;

#[test]
fn helpers_match_three() {
    let reference = reference();
    let reference = reference.as_object().expect("the reference is an object");

    let scenarios: Vec<(&str, Scenario)> = vec![
        ("axes_default", axes_default),
        ("axes_colors", axes_colors),
        ("arrow_default", arrow_default),
        ("arrow_full", arrow_full),
        ("arrow_up", arrow_up),
        ("arrow_down", arrow_down),
        ("box_helper", box_helper),
        ("box_helper_no_object", box_helper_no_object),
        ("box3_helper", box3_helper),
        ("plane_helper", plane_helper),
        ("polar_default", polar_default),
        ("polar_custom", polar_custom),
        ("polar_one_sector", polar_one_sector),
        ("directional", directional),
        ("directional_colored", directional_colored),
        ("hemisphere", hemisphere),
        ("hemisphere_colored", hemisphere_colored),
        ("point", point),
        ("point_colored", point_colored),
        ("spot", spot),
        ("spot_colored", spot_colored),
        ("skeleton", skeleton_scenario),
        ("skeleton_bone_root", skeleton_bone_root),
        ("skeleton_skinned", skeleton_skinned),
        ("camera_perspective", camera_perspective),
        ("camera_orthographic", camera_orthographic),
        ("vertex_normals", vertex_normals),
        ("vertex_normals_colored", vertex_normals_colored),
        ("vertex_tangents", vertex_tangents),
        ("vertex_tangents_colored", vertex_tangents_colored),
        ("animation_path", animation_path),
        ("animation_path_options", animation_path_options),
        ("animation_path_no_track", animation_path_no_track),
        ("rapier", rapier),
        ("octree", octree),
        ("view", view),
    ];

    // Every scenario the script runs is checked here, and the other way round.
    let mut names: Vec<&str> = scenarios.iter().map(|(name, _)| *name).collect();
    let mut reference_names: Vec<&str> = reference.keys().map(String::as_str).collect();
    names.sort_unstable();
    reference_names.sort_unstable();
    assert_eq!(
        names, reference_names,
        "the scenario lists have drifted apart"
    );

    let mut failures = Vec::new();
    for (name, build) in scenarios {
        compare(name, &reference[name], &build(), &mut failures);
    }

    assert!(
        failures.is_empty(),
        "{} differences from three.js:\n{}",
        failures.len(),
        failures
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
