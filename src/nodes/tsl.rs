//! Port of `three.js/src/nodes/tsl/` plus the accessor modules TSL re-exports
//! (`Position`, `Normal`, `Camera`, `Object3DNode`, `MaterialNode`, `UV`,
//! `TextureNode`, `Oscillators`, `ColorAdjustment`, …).
//!
//! JS property access becomes a method call (`.rgb()`, `.x()`), and the
//! accessor singletons become zero-argument functions, so ported example code
//! still reads like the original:
//!
//! ```ignore
//! hue(saturation(tex.rgb(), mouse.x().one_minus()), mouse.y())
//! ```

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::builder::{current_context, push_context};
use super::node::{
    promoted_component_type, BufferNode, BufferSource, Builtin, ContextValue, CustomNode, FnDef,
    InstanceBuffer, Lazy, LiveValue, LoopUpdate, Node, NodeRef, Object3DScope, Origin, SampleMode,
    SettableValue, TextureReference, Type, UniformGroup, UniformNode, UniformSource, VarDef,
    VaryingDef,
};
use crate::cameras::RenderCamera;
use crate::materials::{MeshBasicNodeMaterial, Side};
use crate::math::{Color, Matrix3};
use crate::textures::{
    CubeDepthTexture, CubeTexture, DataArrayTexture, DataTexture, DepthTexture, Texture,
};

pub use super::node::{Interpolation, TextureSource};

mod depth_aware_blur;
mod gpgpu;
mod hierarchical_hashed_weyl;
mod lighting;
mod lod_transition;
mod rnoise;
mod soft_particles;
mod specular_helpers;
mod utils;
mod wrappers;
pub use depth_aware_blur::depth_aware_blur;
pub use gpgpu::*;
pub use hierarchical_hashed_weyl::*;
pub use lighting::*;
pub use lod_transition::*;
pub use rnoise::*;
pub use soft_particles::{soft_particles, SoftParticlesOptions};
pub use specular_helpers::*;
pub use utils::*;
pub use wrappers::*;

// ---------------------------------------------------------------------------
// sub-builds and the build context (`docs/nodes.md` §7)
// ---------------------------------------------------------------------------

/// Cache key shared by every cache below that holds a node reading
/// `normalView`: `(sub_build_layer, normal_value_id, flat_shading,
/// material_side)`. The flat-shading flag belongs in it because
/// `normalViewGeometry` reads it and `negateOnBackSide()` is skipped when it
/// is set, so two materials that differ only there must not share a cached
/// node; the side is there for the same reason. The fifth flag is
/// `builder.geometry.hasAttribute( 'tangent' )`, which picks the attribute
/// tangent frame over the derivative one.
type NormalViewKey = (
    Option<&'static str>,
    Option<usize>,
    bool,
    Side,
    bool,
    Option<usize>,
);

/// `overrideNodes( [ [ target, value ], … ] )` — `OverrideContextNode.js`.
///
/// Three keys the overrides on the *node objects* `positionView`,
/// `positionViewDirection` and `normalView`, and `Node.getShared()` swaps the
/// replacement in the first time the build reaches one, so every later use is
/// the replacement inlined. This port's TSL is eager and those three accessors
/// are functions, so the map is a struct of the three the ladder needs and the
/// accessors read it directly. See `docs/nodes.md` §27.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct OverrideNodes {
    /// Replaces `positionView` for the material's whole setup.
    pub position_view: Option<NodeRef>,
    /// Replaces `positionViewDirection` for the material's whole setup.
    pub position_view_direction: Option<NodeRef>,
    /// Replaces `normalView` for the material's whole setup.
    pub normal_view: Option<NodeRef>,
}

impl std::hash::Hash for OverrideNodes {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for node in [
            &self.position_view,
            &self.position_view_direction,
            &self.normal_view,
        ] {
            node.as_ref().map(|n| n.key()).hash(state);
        }
    }
}

/// Install an [`OverrideNodes`] for the duration of one material's setup —
/// `renderer.contextNode` / `material.contextNode` in three, which live for
/// exactly that long.
///
/// `NodeBuilder.mergeContext()`: overrides already in force stay in force, the
/// inner entry winning for a node both replace; no overrides leaves the outer
/// ones alone.
pub(crate) fn with_override_nodes<R>(
    overrides: Option<&OverrideNodes>,
    f: impl FnOnce() -> R,
) -> R {
    let _overrides = push_context(|cx| {
        if let Some(inner) = overrides {
            let merged = cx.override_nodes.get_or_insert_default();
            for (slot, node) in [
                (&mut merged.position_view, &inner.position_view),
                (
                    &mut merged.position_view_direction,
                    &inner.position_view_direction,
                ),
                (&mut merged.normal_view, &inner.normal_view),
            ] {
                if node.is_some() {
                    slot.clone_from(node);
                }
            }
        }
    });
    f()
}

/// The override for one of the three accessors, or `None` outside an override
/// context.
fn override_node(pick: fn(&OverrideNodes) -> &Option<NodeRef>) -> Option<NodeRef> {
    current_context(|cx| cx.override_nodes.as_ref().and_then(|o| pick(o).clone()))
}

thread_local! {
    /// `normalViewGeometry`'s node per flat-shading flag — the stand-in for
    /// three.js' per-build `nodeData`, which gives the two forms of the
    /// accessor's `Fn( … ).once()` separate cache entries.
    static NORMAL_VIEW_GEOMETRY: RefCell<HashMap<bool, NodeRef>> = RefCell::new(HashMap::new());
    /// `normalView`'s node per (layer, normal value) — the stand-in for
    /// three.js' per-build `nodeData` plus its `subBuildsCache`.
    static NORMAL_VIEW: RefCell<HashMap<NormalViewKey, NodeRef>> =
        RefCell::new(HashMap::new());
    /// `tangentView` / `bitangentView`, keyed the same way.
    static TANGENT_VIEW: RefCell<HashMap<NormalViewKey, (NodeRef, NodeRef)>> =
        RefCell::new(HashMap::new());
    /// `normalWorld`, keyed the same way: it reads `normalView`, so a plain
    /// singleton would bake in whichever material was built first and then
    /// re-assign `normalView` from the geometric normal in every later one.
    static NORMAL_WORLD: RefCell<HashMap<NormalViewKey, NodeRef>> =
        RefCell::new(HashMap::new());
    /// `positionView` / `modelViewProjection` per context value — three.js' own
    /// `Fn( … ).once()` cache is per build, so a second material in the same
    /// process must not inherit the first one's node.
    static POSITION_VIEW: RefCell<HashMap<Option<usize>, (NodeRef, NodeRef, NodeRef)>> =
        RefCell::new(HashMap::new());
}

/// `NodeBuilder.getSubBuildProperty( name )`: inside a layer a var's name is
/// prefixed with the layer's, which is where `NORMAL_normalView` comes from.
fn sub_build_name(name: &str) -> String {
    match current_context(|cx| cx.sub_build) {
        Some(layer) => format!("{layer}_{name}"),
        None => name.to_string(),
    }
}

/// `context( node, { … } )` — `ContextNode.js`. `node` is built with
/// `value`'s keys merged into `builder.context`, and the keys in force before
/// are restored after it.
///
/// What reads the keys is whatever is *set up* while `node` is being built: an
/// inlined `Fn()`'s body ([`range_fog_factor`] reads `getViewZ`) or a
/// [`CustomNode::setup`]. A node already built when `context` is called was
/// set up under the context of its own construction, as a JS node that has
/// already been built once keeps its `nodeData`. See `docs/nodes.md` §45.
pub fn context(node: impl Into<NodeRef>, value: ContextValue) -> NodeRef {
    NodeRef::new(Node::Context {
        node: node.into(),
        value: Rc::new(value),
    })
}

/// `replaceDefaultUV( callback, node )` — `ContextNode.js`: `node` built with
/// `getUV` in the context, so that every texture tap in it that has no uv of
/// its own reads `uv` instead of `uv()`.
///
/// The taps that honour it are the ones whose uv is decided when they are
/// built, not when they are made: a [`CustomNode`] that asks
/// `builder.context( "getUV" )` — the
/// [`RetroPassNode`](crate::nodes::display::RetroPassNode)'s texture, which is
/// what `webgpu_postprocessing_retro` wraps — and a [`texture`] call made
/// inside one's `setup`. A tap already made, `pass( … )`'s among them, has its
/// uv. Three's `callback` may be a function of the texture node; the port
/// takes the uv itself, which is what `() => uv` amounts to. See
/// `docs/nodes.md` §79.
pub fn replace_default_uv(uv: impl Into<NodeRef>, node: impl Into<NodeRef>) -> NodeRef {
    context(node, ContextValue::new().set("getUV", uv))
}

/// `isolate( node )` — `IsolateNode.js`: `node` is built in a `NodeCache` of
/// its own whose parent is the current one. A node that the subgraph reaches
/// for the first time is counted, set up and declared there, so the same node
/// reached again outside is a stranger to it; a node already known outside
/// is shared. `cache( node, false )`, the deprecated parentless form, is not
/// ported.
pub fn isolate(node: impl Into<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Isolate { node: node.into() })
}

/// `new MyNode( … )` for a [`CustomNode`] defined outside the crate.
pub fn custom(node: impl CustomNode + 'static) -> NodeRef {
    NodeRef::new(Node::Custom(Rc::new(node)))
}

/// `subBuild( node, name )` — build `f`'s nodes inside the named layer.
fn in_sub_build<R>(layer: &'static str, f: impl FnOnce() -> R) -> R {
    let _layer = push_context(|cx| cx.sub_build = Some(layer));
    f()
}

/// Install the material's `normalNode` as `builder.context.setupNormal` for the
/// duration of `f` — `NodeMaterial.setup()` does exactly this before flowing
/// either stage. Returns what `f` returns.
pub(crate) fn with_material_normal<R>(
    normal: Option<NodeRef>,
    flat_shading: bool,
    side: Side,
    f: impl FnOnce() -> R,
) -> R {
    let _material = push_context(|cx| {
        cx.setup_normal = normal;
        cx.flat_shading = flat_shading;
        cx.material_side = side;
        cx.in_material = true;
    });
    f()
}

/// `builder.geometry.hasAttribute( 'tangent' )` for the whole of one
/// material's setup — installed at the top of `NodeMaterial.setup()`, because
/// the material's own normal node is built before the flow starts and already
/// reads the TBN frame.
pub(crate) fn with_tangent_attribute<R>(has_tangent: bool, f: impl FnOnce() -> R) -> R {
    let _tangent = push_context(|cx| cx.has_tangent = has_tangent);
    f()
}

/// `builder.camera.isOrthographicCamera` for the whole of one material's
/// setup. Three reads `builder.camera` directly; the port's flow is built
/// before the builder exists, so the renderer hands the camera's kind down
/// through `SetupContext::orthographic` and this installs it.
pub(crate) fn with_orthographic_camera<R>(orthographic: bool, f: impl FnOnce() -> R) -> R {
    let _camera = push_context(|cx| cx.orthographic_camera = orthographic);
    f()
}

/// `builder.material.side` alone, for the window in which
/// `NodeMaterial.setupNormal()` builds the material's normal node. three.js
/// calls `setupNormal()` lazily from inside the build, so the side is already
/// in scope there; the port builds the node up front and so has to open the
/// scope explicitly, or a `DoubleSide` material's TBN frame would be built
/// front-sided and then cached.
///
/// Public for a page's own `normalNode`, which is built before any material:
/// `material.normalNode = bumpMap( height )` on a double-sided material is
/// `with_material_side(Side::Double, || bump_map_with(…))`, which perturbs the
/// normal that faces the viewer (`docs/nodes.md` §68.3).
pub fn with_material_side<R>(side: Side, f: impl FnOnce() -> R) -> R {
    let _side = push_context(|cx| {
        cx.material_side = side;
        cx.in_material = true;
    });
    f()
}

/// `negateOnBackSide( vector )` — `FrontFacingNode.js`. A back-sided material
/// inverts the vector outright; a double-sided one scales it by
/// `faceDirection`, so only the back-facing fragments flip. `normalView` and
/// the tangent frame both go through it, which is why a `DoubleSide` material's
/// dump multiplies three vectors by the same `( f32( isFront ) * 2 - 1 )`.
fn negate_on_back_side(vector: NodeRef) -> NodeRef {
    match current_context(|cx| cx.material_side) {
        Side::Front => vector,
        Side::Back => vector.mul(float(-1.0)),
        Side::Double => vector.mul(face_direction()),
    }
}

/// `directionToFaceDirection( vector )` — `FrontFacingNode.js`, the r185
/// deprecated name of `negateOnBackSide()`: `vector` as is for a front-sided
/// material, negated for a back-sided one, and scaled by `faceDirection` for
/// a double-sided one.
///
/// Three reads `builder.material.side` while it builds; the port builds the
/// node before any material is in scope, so the caller passes the side
/// (`docs/nodes.md` §68.3).
pub fn direction_to_face_direction(vector: NodeRef, side: Side) -> NodeRef {
    match side {
        Side::Front => vector,
        Side::Back => vector.mul(float(-1.0)),
        Side::Double => vector.mul(face_direction()),
    }
}

/// `builder.context.setupPositionView = () => this.setupPositionView( builder )`
/// (`NodeMaterial.js:472`), installed for the whole of the material's setup.
/// `SpriteNodeMaterial` is the only override the ladder needs, and it returns a
/// **`vec4`** rather than the base class' `vec3`, which is why `v_positionView`
/// is `vec4<f32>` in the galaxy dump.
pub(crate) fn with_material_position_view<R>(value: Option<NodeRef>, f: impl FnOnce() -> R) -> R {
    let _position_view = push_context(|cx| cx.setup_position_view = value);
    f()
}

/// `positionView`, `modelViewProjection` and the `v_positionView` varying
/// behind the first, built together because all hang off the same
/// `builder.context` entry.
fn position_view_nodes() -> (NodeRef, NodeRef, NodeRef) {
    let value = current_context(|cx| cx.setup_position_view.clone());
    let key = value.as_ref().map(|v| v.key());
    if let Some(nodes) = POSITION_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return nodes;
    }
    // `NodeMaterial.setupPositionView()`: `modelViewMatrix.mul( positionLocal ).xyz`.
    let view = value.unwrap_or_else(|| {
        model_view_matrix()
            .mul(vec4_join(vec![position_local(), float(1.0)]))
            .xyz()
    });
    let view = to_varying(Some("v_positionView"), view);
    // `NodeMaterial.setupModelViewProjection()`.
    let mvp = to_varying(
        Some("v_modelViewProjection"),
        camera_projection_matrix().mul(view.clone()),
    );
    let nodes = (custom(PositionViewFn(view.clone())), mvp, view);
    POSITION_VIEW.with(|m| m.borrow_mut().insert(key, nodes.clone()));
    nodes
}

// ---------------------------------------------------------------------------
// constructors
// ---------------------------------------------------------------------------

fn constant(ty: Type, values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::Const {
        ty,
        values,
        weak: false,
    })
}

/// `float( x )`.
pub fn float(v: impl Into<f64>) -> NodeRef {
    constant(Type::F32, vec![v.into()])
}

/// `int( x )`.
pub fn int(v: i64) -> NodeRef {
    constant(Type::I32, vec![v as f64])
}

/// `bool( v )` — a `true` / `false` literal.
pub fn boolean(v: bool) -> NodeRef {
    constant(Type::Bool, vec![f64::from(u8::from(v))])
}

/// `vec2( x, y )`.
pub fn vec2(x: impl Into<f64>, y: impl Into<f64>) -> NodeRef {
    constant(Type::Vec2, vec![x.into(), y.into()])
}

/// `vec3( x, y, z )`.
pub fn vec3(x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>) -> NodeRef {
    constant(Type::Vec3, vec![x.into(), y.into(), z.into()])
}

/// `vec3( x )` — the splat form.
pub fn vec3s(x: impl Into<f64>) -> NodeRef {
    let x = x.into();
    constant(Type::Vec3, vec![x, x, x])
}

/// `vec4( x, y, z, w )`.
pub fn vec4(x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>, w: impl Into<f64>) -> NodeRef {
    constant(Type::Vec4, vec![x.into(), y.into(), z.into(), w.into()])
}

/// `vec4( node, w )` — `JoinNode`.
pub fn join(ty: Type, args: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Join { args, ty })
}

/// `vec2( a, b )` — `JoinNode` into a `vec2`.
pub fn vec2_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec2, args)
}

/// `vec3( a, b )` where the components add up: `vec3<f32>( x, yz )`.
pub fn vec3_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec3, args)
}

/// `vec4( vec3Node, w )`.
pub fn vec4_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec4, args)
}

/// `array( […] ).element( i )`'s array half — `QuadMesh`'s `vertexNode`.
pub fn const_array(values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::ConstArray {
        element_ty: Type::F32,
        values,
    })
}

/// `array( [ vec2( … ), … ] )` — a literal array of vectors, `values` holding
/// each element's components in turn. `depthAwareBlend`'s Poisson disk is the
/// one user: `array< vec2<f32>, 8 >( vec2<f32>( 0.493393, 0.394269 ), … )`,
/// indexed by a loop's `i` through [`NodeRef::element_node`].
pub fn const_array_of(element_ty: Type, values: Vec<f64>) -> NodeRef {
    assert_eq!(
        values.len() % element_ty.components().max(1),
        0,
        "three-rs: const_array_of takes whole elements"
    );
    NodeRef::new(Node::ConstArray { element_ty, values })
}

/// `array( [ node, … ] )` — `ArrayNode` over computed elements, each of the
/// first one's type. Index it with [`NodeRef::element`] or
/// [`NodeRef::element_node`]; read more than once it is one `let`.
///
/// # Panics
///
/// If `elements` is empty.
pub fn array(elements: Vec<NodeRef>) -> NodeRef {
    let element_ty = elements
        .first()
        .expect("three-rs: array() takes at least one element")
        .ty();
    NodeRef::new(Node::Array {
        element_ty,
        elements,
    })
}

/// `array( [ … ] )` held in a `var<private> nodeVarN : array< f32, N >`.
///
/// Three emits the same literal as [`const_array`] does, but a `TempNode` the
/// flow reads more than once is promoted to a var, and `BloomNode`'s composite
/// reads its five bloom factors five times (`dump/m11`). `Node::ArrayVar` is
/// not a kind the builder promotes on its own, so — as with `radial_blur`'s
/// result — the caller asks for the var.
pub fn array_var(values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::ArrayVar {
        element_ty: Type::F32,
        values,
    })
}

/// `attribute( name, type )`.
///
/// Every call with the same arguments returns the same node.
/// `AttributeNode.getHash()` is the attribute's name, so three's builder takes
/// all the nodes that read one attribute for one node, with one varying.
pub fn attribute(name: &'static str, ty: Type) -> NodeRef {
    thread_local! {
        static NODES: RefCell<HashMap<(&'static str, Type), NodeRef>> =
            RefCell::new(HashMap::new());
    }
    NODES.with(|nodes| {
        nodes
            .borrow_mut()
            .entry((name, ty))
            .or_insert_with(|| NodeRef::new(Node::Attribute { name, ty }))
            .clone()
    })
}

/// `uniform( value )` — a plain value uniform in the object group.
pub fn uniform_value(ty: Type, values: Vec<f64>) -> NodeRef {
    uniform(UniformSource::Value(values), ty, UniformGroup::Object, None)
}

/// `uniform( value )` whose value can be written between draws:
/// `SSAAPassNode`'s `this.sampleWeight.value = …`. The returned cell is the
/// handle; the node is the graph's view of it and never changes identity, so
/// the eight accumulation draws of a frame share one program.
pub fn uniform_settable(ty: Type, values: Vec<f64>) -> (NodeRef, SettableValue) {
    let cell = SettableValue::new(values);
    let node = uniform(
        UniformSource::Settable(cell.clone()),
        ty,
        UniformGroup::Object,
        None,
    );
    (node, cell)
}

/// A `uniform()` whose value is recomputed from the render object it is about
/// to be drawn for — the whole of a `Node` with `updateType =
/// NodeUpdateType.OBJECT` wrapping a `uniform()`, which is what
/// `webgpu_instance_uniform`'s `InstanceUniformNode` is.
///
/// The callback is three's `update( frame )` with `frame.object`. It runs once
/// per draw, just before the object group's bytes are written, so twelve meshes
/// sharing one material still get twelve different values out of one program.
pub fn uniform_object(
    ty: Type,
    update: impl Fn(&crate::core::Object3D) -> Vec<f64> + 'static,
) -> NodeRef {
    uniform(
        UniformSource::ObjectUpdate(crate::nodes::node::ObjectUpdate::new(update)),
        ty,
        UniformGroup::Object,
        None,
    )
}

/// `uniform( … ).onRenderUpdate( … )` with no `setGroup()`, so an object-group
/// member, reading the camera or the viewport of the render it is drawn in.
pub(crate) fn uniform_render(source: UniformSource, ty: Type) -> NodeRef {
    uniform(source, ty, UniformGroup::Object, None)
}

/// [`uniform_object`] for a node whose `update( frame )` reads more than
/// `frame.object` — `webgpu_occlusion`'s `OcclusionNode`, which asks
/// `frame.renderer.isOccluded( testObject )`. See [`NodeFrame`].
///
/// [`NodeFrame`]: crate::nodes::NodeFrame
pub fn uniform_frame(
    ty: Type,
    update: impl Fn(&crate::nodes::NodeFrame) -> Vec<f64> + 'static,
) -> NodeRef {
    uniform(
        UniformSource::ObjectUpdate(crate::nodes::node::ObjectUpdate::with_frame(update)),
        ty,
        UniformGroup::Object,
        None,
    )
}

/// `userData( name, inputType )` — `UserDataNode`, a `ReferenceNode` on the
/// render object's own `userData`: an object-group `uniform()` whose value is
/// `object.userData[ name ]`, re-read before every draw
/// (`NodeUpdateType.OBJECT`), so every object sharing the material gets its
/// own value out of one program. `webgpu_sprites` drives each sprite's
/// `rotationNode` with it.
///
/// three's `ReferenceNode` walks a dotted `name` (`'a.b'`) and also accepts an
/// explicit `userData` object in place of the render object's; the ladder uses
/// neither, so the port takes a flat key on the render object. A number or a
/// numeric array is read as the uniform's components; a missing key or any
/// other value reads as zero, where three would write `undefined` and trip
/// over it.
pub fn user_data(name: &str, ty: Type) -> NodeRef {
    let name = name.to_owned();
    let length = ty.components();
    uniform_object(ty, move |object| {
        let mut values = match object.user_data.get(&name) {
            Some(serde_json::Value::Number(n)) => vec![n.as_f64().unwrap_or(0.0)],
            Some(serde_json::Value::Array(items)) => {
                items.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect()
            }
            _ => Vec::new(),
        };
        values.resize(length, 0.0);
        values
    })
}

/// `materialReference( name, type )` — `MaterialReferenceNode`: an object-group
/// `uniform()` whose value is that property of the material being drawn, read
/// again before every draw. It is how the materials made with
/// [`MeshBasicNodeMaterial::instance`] give one shared graph their own values.
///
/// `name` is an entry of the material's
/// [`properties`](crate::materials::MeshBasicNodeMaterial::properties)
/// (`myColor`), `userData.` and an entry of its
/// [`user_data`](crate::materials::MeshBasicNodeMaterial::user_data)
/// (`userData.phase`), or a number or colour of the material itself by three's
/// name for it (`emissiveIntensity`). A missing one reads as zero, as
/// [`user_data`]'s does. In a shadow pass the material being drawn is the
/// shadow's, in three too.
///
/// Three can leave `type` out and take it from the value; here it is given.
/// Three's `material` argument and its array and texture types are not ported.
///
/// [`MeshBasicNodeMaterial::instance`]: crate::materials::MeshBasicNodeMaterial::instance
pub fn material_reference(name: &str, ty: Type) -> NodeRef {
    let name = name.to_owned();
    let length = ty.components();
    uniform_frame(ty, move |frame| {
        let value = frame
            .material
            .and_then(|material| material.reference(&name));
        let mut values = value.map_or_else(Vec::new, |value| value.components());
        values.resize(length, 0.0);
        values
    })
}

/// `uniform( value, type )` — the low-level constructor every uniform
/// accessor in this module builds on; `source` says where the renderer reads
/// the value from.
pub fn uniform(
    source: UniformSource,
    ty: Type,
    group: UniformGroup,
    name: Option<&'static str>,
) -> NodeRef {
    NodeRef::new(Node::Uniform(Rc::new(UniformNode {
        source,
        ty,
        group,
        name: std::cell::Cell::new(name),
    })))
}

/// `node.toVar( name )`. The name passes through `sub_build_name()`, so a var
/// declared while a sub-build layer is open takes the layer's prefix.
pub fn to_var(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Var(Rc::new(VarDef {
        name: name.map(sub_build_name),
        value,
        ty,
        private: false,
        origin: Origin::now(),
    })))
}

/// `node.toVar( name, 'private' )`: a variable in the private address space.
/// It is declared in module scope, so every `Fn()` with a layout can read and
/// assign it, and an unnamed one is `privateVarN`. Any other variable is moved
/// there when a function uses it without declaring it; this asks for it.
pub fn to_private_var(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Var(Rc::new(VarDef {
        name: name.map(sub_build_name),
        value,
        ty,
        private: true,
        origin: Origin::now(),
    })))
}

/// A node that is no variable in three, but which three's analysis gives a
/// `let` because it is read more than once (`TempNode`). The port's operators
/// have no such analysis, so the place asks for it. Unlike a
/// [`to_const`], it is computed where it is first read, also in a loop.
pub(crate) fn to_temp(value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Let(Rc::new(VarDef {
        name: None,
        value,
        ty,
        private: false,
        origin: Origin::nowhere(),
    })))
}

/// `node.toConst( name )` — a WGSL `let`. Same shape as [`to_var`], but the
/// value is written once where it is declared, so it takes its own
/// `nodeConstN` counter and no `var<private>` declaration.
pub fn to_const(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Let(Rc::new(VarDef {
        name: name.map(sub_build_name),
        value,
        ty,
        private: false,
        origin: Origin::now(),
    })))
}

/// `node.toAssignable()` — what `pow()`, `mix()` and the other
/// `nodeProxyAssignable` functions return — for a node that is then assigned
/// to.
///
/// Three's assignable node is an expression until an `assign()` targets it, at
/// which point it is declared as a function-scope `var nodeVarN : T = …;`. The
/// port decides at construction rather than at build, so this is the second
/// form only, and a caller uses it where the JS goes on to `.mulAssign()` (or
/// any other assign) the result of one of those functions. Everywhere else the
/// plain node already is three's output.
pub fn to_assignable(value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Assignable(Rc::new(VarDef {
        name: None,
        value,
        ty,
        private: false,
        origin: Origin::now(),
    })))
}

/// The name [`to_assignable`] had before three.js r188.
#[deprecated(note = "renamed `to_assignable`, as three.js r188 renamed `toVarIntent()`")]
pub fn to_var_intent(value: NodeRef) -> NodeRef {
    to_assignable(value)
}

/// `toVar( name )` for a var that keeps its name inside a sub-build layer.
/// Three prefixes only the nodes a layer is *tagged on* — the accessors that
/// declare the layer and their ancestors — so a var built inside one of those
/// accessors, like `tangentViewFrame`, stays unprefixed.
fn to_var_untagged(name: &'static str, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Var(Rc::new(VarDef {
        name: Some(name.to_string()),
        value,
        ty,
        private: false,
        origin: Origin::now(),
    })))
}

/// `node.toVarying( name )`.
pub fn to_varying(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    to_varying_with_interpolation(name, value, Interpolation::Default)
}

/// `varying( value, name ).setInterpolation( type, sampling )`. The choice
/// belongs to this varying, so another use of the same input can sample it
/// differently. Perspective interpolation requires floating-point values.
pub fn to_varying_with_interpolation(
    name: Option<&'static str>,
    value: NodeRef,
    interpolation: Interpolation,
) -> NodeRef {
    let ty = value.ty();
    if matches!(
        interpolation,
        Interpolation::PerspectiveCentroid | Interpolation::PerspectiveSample
    ) {
        assert!(
            matches!(ty, Type::F32 | Type::Vec2 | Type::Vec3 | Type::Vec4),
            "three-rs: perspective interpolation requires float scalars or vectors"
        );
    }
    let varying = Rc::new(VaryingDef {
        name,
        value,
        ty,
        flat: matches!(ty, Type::U32 | Type::I32),
    });
    NodeRef::new(match interpolation {
        Interpolation::Default => Node::Varying(varying),
        mode => Node::InterpolatedVarying(varying, mode),
    })
}

/// `outputStruct( ...members )` — `OutputStructNode`, for a material's
/// `outputNode` or `fragmentNode`: the fragment stage writes `members[ i ]` to `@location( i )`,
/// each as its own type. See [`Node::OutputStruct`].
pub fn output_struct(members: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::OutputStruct { members })
}

/// `property( type, name )`.
pub fn property(name: &'static str, ty: Type) -> NodeRef {
    NodeRef::new(Node::Property { name, ty })
}

// ---------------------------------------------------------------------------
// operators
// ---------------------------------------------------------------------------

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];

/// `&&` / `||` — `OperatorNode` gives them a `bool` result without padding
/// either operand.
const LOGICAL: [&str; 2] = ["&&", "||"];

/// `~`, `&`, `|`, `^` and the shifts take the integer type of the *left* operand.
const INTEGER: [&str; 5] = ["&", "|", "^", ">>", "<<"];

/// `OperatorNode.getNodeType()`. The operands are converted when the node is
/// generated (`generate_op`).
fn binary(op: &'static str, a: NodeRef, b: NodeRef) -> NodeRef {
    let (ta, tb) = (a.ty(), b.ty());
    let ty = if LOGICAL.contains(&op) {
        Type::Bool
    } else if COMPARISONS.contains(&op) {
        match ta.components().max(tb.components()) {
            0 | 1 => Type::Bool,
            n => Type::vector_of(Type::Bool, n),
        }
    } else if INTEGER.contains(&op) {
        ta.integer()
    } else if ta.is_matrix() {
        if tb.is_matrix() || tb.components() <= 1 {
            ta
        } else {
            ta.vector_from_matrix()
        }
    } else if tb.is_matrix() {
        if ta.components() <= 1 {
            tb
        } else {
            tb.vector_from_matrix()
        }
    } else {
        let longer = if tb.components() > ta.components() {
            tb
        } else {
            ta
        };
        longer.with_component(promoted_component_type(&[&a, &b]))
    };

    // `getOperatorMethod()`: WGSL's `%` truncates where GLSL's `mod()` floors,
    // so a float remainder is a polyfill; integers use the operator.
    if op == "%" {
        let name = match ty {
            Type::F32 => Some("tsl_mod_float"),
            Type::Vec2 => Some("tsl_mod_vec2"),
            Type::Vec3 => Some("tsl_mod_vec3"),
            Type::Vec4 => Some("tsl_mod_vec4"),
            _ => None,
        };
        if let Some(name) = name {
            return math(name, vec![a, b], ty);
        }
    }

    NodeRef::new(Node::Op { op, a, b, ty })
}

/// `MathNode._floatMethods`, by the names the methods have in WGSL: the ones
/// only defined for floating-point types, whose integer operands are converted.
const FLOAT_METHODS: [&str; 41] = [
    "radians",
    "degrees",
    "exp",
    "exp2",
    "log",
    "log2",
    "sqrt",
    "inverseSqrt",
    "floor",
    "ceil",
    "normalize",
    "fract",
    "sin",
    "sinh",
    "cos",
    "cosh",
    "tan",
    "tanh",
    "asin",
    "asinh",
    "acos",
    "acosh",
    "atan",
    "atan2",
    "atanh",
    "length",
    "dpdx",
    "- dpdy",
    "round",
    "trunc",
    "fwidth",
    "step",
    "reflect",
    "distance",
    "dot",
    "cross",
    "pow",
    "mix",
    "refract",
    "smoothstep",
    "faceForward",
];

/// `MathNode.getInputType()`: the longest operand's width, a matrix counting as
/// zero, over the promoted component type — `float` for [`FLOAT_METHODS`].
pub(crate) fn math_input_type(name: &str, args: &[NodeRef]) -> Type {
    let ty = |i: usize| args.get(i).map_or(Type::Void, |n| n.ty());
    let len = |i: usize| match ty(i) {
        t if t.is_matrix() => 0,
        t => t.components(),
    };
    let (a, b, c) = (len(0), len(1), len(2));
    let longest = if a > b && a > c {
        ty(0)
    } else if b > c {
        ty(1)
    } else if c > a {
        ty(2)
    } else {
        ty(0)
    };
    if longest.is_matrix() {
        return longest;
    }
    let component = if FLOAT_METHODS.contains(&name) {
        Type::F32
    } else {
        promoted_component_type(&args.iter().collect::<Vec<_>>())
    };
    longest.with_component(component)
}

/// A `MathNode`, typed by `MathNode.getNodeType()`.
fn math_node(name: &'static str, args: Vec<NodeRef>) -> NodeRef {
    let ty = match name {
        "length" | "distance" | "dot" | "determinant" => Type::F32,
        "cross" => Type::Vec3,
        "all" | "any" => Type::Bool,
        _ => math_input_type(name, &args),
    };
    math(name, args, ty)
}

/// A node whose result type its method fixes: packing, bitcasts, polyfills.
fn math(name: &'static str, args: Vec<NodeRef>, ty: Type) -> NodeRef {
    NodeRef::new(Node::Math { name, args, ty })
}

/// `all( x )` — whether every component of a boolean vector is true.
pub fn all(x: impl Into<NodeRef>) -> NodeRef {
    math_node("all", vec![x.into()])
}

/// `mix( a, b, t )`.
pub fn mix(a: impl Into<NodeRef>, b: impl Into<NodeRef>, t: impl Into<NodeRef>) -> NodeRef {
    math_node("mix", vec![a.into(), b.into(), t.into()])
}

/// `dot( a, b )`.
pub fn dot(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math_node("dot", vec![a.into(), b.into()])
}

/// `cross( a, b )`.
pub fn cross(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math_node("cross", vec![a.into(), b.into()])
}

/// `refract( i, n, eta )`.
pub fn refract(i: impl Into<NodeRef>, n: impl Into<NodeRef>, eta: impl Into<NodeRef>) -> NodeRef {
    math_node("refract", vec![i.into(), n.into(), eta.into()])
}

/// `ceil( x )`.
pub fn ceil(x: impl Into<NodeRef>) -> NodeRef {
    math_node("ceil", vec![x.into()])
}

/// `reflect( i, n )`.
pub fn reflect(i: impl Into<NodeRef>, n: impl Into<NodeRef>) -> NodeRef {
    math_node("reflect", vec![i.into(), n.into()])
}

/// `floor( x )`.
pub fn floor(x: impl Into<NodeRef>) -> NodeRef {
    math_node("floor", vec![x.into()])
}

/// `fract( x )`.
pub fn fract(x: impl Into<NodeRef>) -> NodeRef {
    math_node("fract", vec![x.into()])
}

/// `sign( x )`.
pub fn sign(x: impl Into<NodeRef>) -> NodeRef {
    math_node("sign", vec![x.into()])
}

/// `exp2( x )`.
pub fn exp2(x: impl Into<NodeRef>) -> NodeRef {
    math_node("exp2", vec![x.into()])
}

/// `log2( x )` — `MathNode.LOG2`.
pub fn log2(x: impl Into<NodeRef>) -> NodeRef {
    math_node("log2", vec![x.into()])
}

/// `log( x )` — the natural logarithm, `MathNode.LOG`.
pub fn log(x: impl Into<NodeRef>) -> NodeRef {
    math_node("log", vec![x.into()])
}

/// `exp( x )` — `MathNode.EXP`.
pub fn exp(x: impl Into<NodeRef>) -> NodeRef {
    math_node("exp", vec![x.into()])
}

/// `min( a, b )` as a free function, to match [`max`].
pub fn min_of(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math_node("min", vec![a.into(), b.into()])
}

/// `length( v )` — a scalar out of any vector.
pub fn length(v: impl Into<NodeRef>) -> NodeRef {
    math_node("length", vec![v.into()])
}

/// `a.distance( b )` — `MathNode.DISTANCE`, a scalar out of two vectors.
///
/// Both operands are widened to the wider of the two, not to the `f32` result:
/// `screenUV.distance( 0.5 )` is `distance( uv, vec2<f32>( 0.5 ) )`, and the
/// splat of the scalar is what the builder's `distance` arm is for.
pub fn distance(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math_node("distance", vec![a.into(), b.into()])
}

/// `TWO_PI` — `three.js/src/nodes/math/MathUtils.js`. A `float` const node, so
/// `TWO_PI.div( 3 )` is emitted as the division, never folded.
pub fn two_pi() -> NodeRef {
    float(std::f64::consts::TAU)
}

/// `rotate( position, rotation )` — `RotateNode.setup()`
/// (`src/nodes/utils/RotateNode.js`), with its default `'XYZ'` order.
///
/// The `vec2` branch:
///
/// ```ignore
/// mat2( cos, sin, sin.negate(), cos ).mul( position )
/// ```
///
/// `cos`/`sin` are one node each, used twice, so both become `nodeVarN` temps.
///
/// The `vec3` branch builds one `mat4` per axis and chains them in the
/// order's letters, `X.mul( Y ).mul( Z ).mul( vec4( position, 1 ) ).xyz`.
/// Every `rotation.x` / `cos( rotation.x )` there is a fresh node in three,
/// so each is emitted inline; only `rotation` itself is shared (twelve uses),
/// which is what makes the builder hoist it into a temp.
pub fn rotate(position: impl Into<NodeRef>, rotation: impl Into<NodeRef>) -> NodeRef {
    let (position, rotation) = (position.into(), rotation.into());
    match position.ty() {
        Type::Vec2 => {
            let cos_angle = rotation.cos();
            let sin_angle = rotation.sin();
            join(
                Type::Mat2,
                vec![
                    cos_angle.clone(),
                    sin_angle.clone(),
                    sin_angle.negate(),
                    cos_angle,
                ],
            )
            .mul(position)
        }
        Type::Vec3 => {
            let r = &rotation;
            let row = |args: Vec<NodeRef>| join(Type::Vec4, args);
            let mat4 = |rows: Vec<NodeRef>| join(Type::Mat4, rows);
            let zero = || float(0.0);
            let rotation_x = mat4(vec![
                vec4(1.0, 0.0, 0.0, 0.0),
                row(vec![zero(), r.x().cos(), r.x().sin(), zero()]),
                row(vec![zero(), r.x().sin().negate(), r.x().cos(), zero()]),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            let rotation_y = mat4(vec![
                row(vec![r.y().cos(), zero(), r.y().sin().negate(), zero()]),
                vec4(0.0, 1.0, 0.0, 0.0),
                row(vec![r.y().sin(), zero(), r.y().cos(), zero()]),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            let rotation_z = mat4(vec![
                row(vec![r.z().cos(), r.z().sin(), zero(), zero()]),
                row(vec![r.z().sin().negate(), r.z().cos(), zero(), zero()]),
                vec4(0.0, 0.0, 1.0, 0.0),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            rotation_x
                .mul(rotation_y)
                .mul(rotation_z)
                .mul(vec4_join(vec![position, float(1.0)]))
                .xyz()
        }
        ty => panic!("three-rs: rotate() of a {ty:?}"),
    }
}

/// `abs( x )`.
pub fn abs(x: impl Into<NodeRef>) -> NodeRef {
    math_node("abs", vec![x.into()])
}

/// `fwidth( x )`. `WGSLNodeBuilder`'s method table maps `dFdx`/`dFdy` but not
/// `fwidth`, so `MathNode.FWIDTH` reaches WGSL as the builtin of the same name.
pub fn fwidth(x: impl Into<NodeRef>) -> NodeRef {
    math_node("fwidth", vec![x.into()])
}

/// `x.mod( y )` — the same node as [`NodeRef::modulo`], which lowers to a helper
/// on floats; see `wgsl::MOD_FLOAT_SNIPPET`.
pub fn mod_float(x: impl Into<NodeRef>, y: impl Into<NodeRef>) -> NodeRef {
    binary("%", x.into(), y.into())
}

/// `smoothstep( low, high, x )` — `MathNode.SMOOTHSTEP`, typed (and its
/// operands built) as `MathNode.getInputType()`: `smoothstep( 0, 1, uv )` is
/// `smoothstep( vec2<f32>( 0.0 ), vec2<f32>( 1.0 ), uv )`.
pub fn smoothstep(
    low: impl Into<NodeRef>,
    high: impl Into<NodeRef>,
    x: impl Into<NodeRef>,
) -> NodeRef {
    math_node("smoothstep", vec![low.into(), high.into(), x.into()])
}

/// `dFdx( x )` — WGSL `dpdx`.
pub fn dpdx(x: impl Into<NodeRef>) -> NodeRef {
    math_node("dpdx", vec![x.into()])
}

/// `dFdy( x )`. `WGSLNodeBuilder`'s method table maps `dFdy` to the string
/// `'- dpdy'`, so the emitted call carries the sign flip that takes WGSL's
/// framebuffer-down derivative back to GLSL's up convention.
pub fn dpdy(x: impl Into<NodeRef>) -> NodeRef {
    math_node("- dpdy", vec![x.into()])
}

/// Port of `three.js/src/nodes/procedural/Checker.js`:
/// `sign( mod( floor( uv.x * 2 ) + floor( uv.y * 2 ), 2 ) )`. A `Fn()` with a
/// layout, so it is a WGSL function. Three's `coord` defaults to `uv()`.
pub fn checker(coord: impl Into<NodeRef>) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("coord", Type::Vec2)], Type::F32, |args| {
                let uv = args[0].mul(2.0);
                let cx = floor(uv.x());
                let cy = floor(uv.y());
                sign(mod_float(cx.add(cy), 2.0))
            })
        })
    });
    call(&def, vec![coord.into()])
}

/// Port of `three.js/src/nodes/display/ViewportDepthNode.js`'
/// `perspectiveDepthToViewZ( depth, near, far )`: `near * far / ( ( far - near
/// ) * depth - far )`, or `near * far / ( ( near - far ) * depth - near )` with
/// a reversed depth buffer. Which it is, is the building renderer's.
pub fn perspective_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (depth, near, far) = (depth.into(), near.into(), far.into());
    by_depth_direction(Type::F32, move |reversed| {
        let (from, to) = if reversed {
            (near.clone(), far.clone())
        } else {
            (far.clone(), near.clone())
        };
        near.clone()
            .mul(far.clone())
            .div(from.clone().sub(to).mul(depth.clone()).sub(from))
    })
}

/// Port of `ViewportDepthNode.js`' `viewZToPerspectiveDepth( viewZ, near,
/// far )`: `( near + viewZ ) * far / ( ( far - near ) * viewZ )`. The depth of
/// a reversed depth buffer is [`view_z_to_reversed_perspective_depth`]'s.
pub fn view_z_to_perspective_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (view_z, near, far) = (view_z.into(), near.into(), far.into());
    near.clone()
        .add(view_z.clone())
        .mul(far.clone())
        .div(far.sub(near).mul(view_z))
}

/// Port of `PostProcessingUtils.js`' `getViewPosition( screenPosition,
/// depth, projectionMatrixInverse )` for the WebGPU coordinate system: the
/// view-space position a screen uv and its depth unproject to.
pub fn get_view_position(
    screen_position: NodeRef,
    depth: NodeRef,
    projection_matrix_inverse: NodeRef,
) -> NodeRef {
    let screen_position = vec2_join(vec![screen_position.x(), screen_position.y().one_minus()])
        .mul(2.0)
        .sub(1.0);
    let clip_space_position = vec4_join(vec![vec3_join(vec![screen_position, depth]), float(1.0)]);
    let view_space_position = projection_matrix_inverse.mul(clip_space_position);
    view_space_position.xyz().div(view_space_position.w())
}

/// `getScreenPositionFromClip( clipPosition )` — `PostProcessingUtils.js`: a
/// clip-space position's screen uv, y down. A `Fn()` with a layout, so it
/// is a WGSL function.
pub fn get_screen_position_from_clip(clip_position: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("clipPosition", Type::Vec4)],
                Type::Vec2,
                |args| {
                    let clip = &args[0];
                    let screen = to_var(None, clip.xy().div(clip.w()).mul(0.5).add(0.5));
                    block(
                        vec![screen.clone()],
                        vec2_join(vec![screen.x(), screen.y().one_minus()]),
                    )
                },
            )
        })
    });
    call(&def, vec![clip_position])
}

/// `getScreenPosition( viewPosition, projectionMatrix )` —
/// `PostProcessingUtils.js`: the screen uv a view-space position projects
/// to, `y` flipped (three flips it unconditionally, on every backend). The
/// uv before the flip is a `toVar()`. A `Fn()` with a layout, so it is a
/// WGSL function.
pub fn get_screen_position(view_position: NodeRef, projection_matrix: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![
                    ("viewPosition", Type::Vec3),
                    ("projectionMatrix", Type::Mat4),
                ],
                Type::Vec2,
                |args| {
                    let sample_clip_pos = args[1].mul(vec4_join(vec![args[0].clone(), float(1.0)]));
                    let sample_uv = to_var(
                        None,
                        sample_clip_pos
                            .xy()
                            .div(sample_clip_pos.w())
                            .mul(0.5)
                            .add(0.5),
                    );
                    block(
                        vec![sample_uv.clone()],
                        vec2_join(vec![sample_uv.x(), sample_uv.y().one_minus()]),
                    )
                },
            )
        })
    });
    call(&def, vec![view_position, projection_matrix])
}

/// `getScreenPositionAndDepth( viewPosition, projectionMatrix )` —
/// `PostProcessingUtils.js`: the screen uv a view-space position projects to,
/// y down, and its depth there. A `Fn()` with a layout, so it is a WGSL
/// function. The depth is clip space's own, three's
/// `WebGPUCoordinateSystem` branch.
pub fn get_screen_position_and_depth(
    view_position: NodeRef,
    projection_matrix: NodeRef,
) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![
                    ("viewPosition", Type::Vec3),
                    ("projectionMatrix", Type::Mat4),
                ],
                Type::Vec3,
                |args| {
                    let (view_position, projection_matrix) = (args[0].clone(), args[1].clone());
                    let clip = to_const(
                        None,
                        projection_matrix.mul(vec4_join(vec![view_position, float(1.0)])),
                    );
                    let depth = clip.z().div(clip.w());
                    block(
                        vec![clip.clone()],
                        vec3_join(vec![get_screen_position_from_clip(clip), depth]),
                    )
                },
            )
        })
    });
    call(&def, vec![view_position, projection_matrix])
}

/// `isBackgroundDepth( depth )` — `PostProcessingUtils.js`: whether a depth
/// buffer value is the cleared far plane, `depth >= 1.0`, or `depth <= 0.0`
/// with a reversed depth buffer. No layout in three, so it inlines.
pub fn is_background_depth(depth: NodeRef) -> NodeRef {
    by_depth_direction(Type::Bool, move |reversed| {
        if reversed {
            depth.less_than_equal(float(0.0))
        } else {
            depth.greater_than_equal(float(1.0))
        }
    })
}

/// A node that depends on `builder.renderer.reversedDepthBuffer`, which only
/// the build knows: `node` gets it and is inlined there.
pub(crate) fn by_depth_direction(ty: Type, node: impl Fn(bool) -> NodeRef + 'static) -> NodeRef {
    call(
        &inline_fn(0, ty, move |_| {
            node(current_context(|cx| cx.reversed_depth_buffer))
        }),
        Vec::new(),
    )
}

/// `isDepthInFront( depth, referenceDepth )` — `PostProcessingUtils.js`:
/// whether `depth` is nearer the camera than `referenceDepth`, `depth <
/// referenceDepth`, or `>` with a reversed depth buffer. A `Fn()` with a
/// layout, so it is a WGSL function.
pub fn is_depth_in_front(depth: NodeRef, reference_depth: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("depth", Type::F32), ("referenceDepth", Type::F32)],
                Type::Bool,
                |args| {
                    if current_context(|cx| cx.reversed_depth_buffer) {
                        args[0].greater_than(args[1].clone())
                    } else {
                        args[0].less_than(args[1].clone())
                    }
                },
            )
        })
    });
    call(&def, vec![depth, reference_depth])
}

/// `safeHalfFloat( color )` — `PostProcessingUtils.js`: a `vec4` made safe to
/// store in, and blend or blur from, a half-float target. Negative and NaN
/// components become 0 and the rest are capped at 65504, the largest finite
/// half. The comparison is what drops NaN; `clamp()` is not guaranteed to. A
/// `Fn()` with a layout, so it is a WGSL function.
pub fn safe_half_float(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec4)], Type::Vec4, |args| {
                let color = args[0].clone();
                color
                    .greater_than(float(0.0))
                    .select(color.min(float(65504.0)), float(0.0))
            })
        })
    });
    call(&def, vec![color])
}

/// `getNormalFromDepth( uv, depthTexture, projectionMatrixInverse )` —
/// `PostProcessingUtils.js`: a view-space normal reconstructed from a depth
/// texture, each axis' derivative taken from whichever neighbour pair is the
/// more continuous (the 2-tap extrapolation test of
/// `https://atyuwen.github.io/posts/normal-reconstruction/`).
pub fn get_normal_from_depth(
    uv: NodeRef,
    depth_texture: &DepthTexture,
    projection_matrix_inverse: NodeRef,
) -> NodeRef {
    let size = texture_size(TextureSource::Depth(depth_texture.clone()), int(0));
    let p = to_var(None, uv.clone().mul(size.clone()).to(Type::IVec2));
    let load = |coord: NodeRef| to_var(None, depth_texture_load(depth_texture, coord));
    let c0 = load(p.clone());
    let l2 = load(p.clone().sub(ivec2(2, 0)));
    let l1 = load(p.clone().sub(ivec2(1, 0)));
    let r1 = load(p.clone().add(ivec2(1, 0)));
    let r2 = load(p.clone().add(ivec2(2, 0)));
    let b2 = load(p.clone().add(ivec2(0, 2)));
    let b1 = load(p.clone().add(ivec2(0, 1)));
    let t1 = load(p.clone().sub(ivec2(0, 1)));
    let t2 = load(p.sub(ivec2(0, 2)));
    let delta = |near: &NodeRef, far: NodeRef| {
        to_var(
            None,
            abs(float(2.0).mul(near.clone()).sub(far).sub(c0.clone())),
        )
    };
    let dl = delta(&l1, l2.clone());
    let dr = delta(&r1, r2.clone());
    let db = delta(&b1, b2.clone());
    let dt = delta(&t1, t2.clone());
    let ce = to_var(
        None,
        get_view_position(uv.clone(), c0.clone(), projection_matrix_inverse.clone()),
    );
    let at = |coord: NodeRef, depth: NodeRef| {
        get_view_position(coord, depth, projection_matrix_inverse.clone())
    };
    let texel_x = || vec2_join(vec![float(1.0).div(size.x()), float(0.0)]);
    let texel_y = || vec2_join(vec![float(0.0), float(1.0).div(size.y())]);
    let dpdx = dl.clone().less_than(dr.clone()).select(
        ce.clone().sub(at(uv.clone().sub(texel_x()), l1.clone())),
        ce.clone()
            .negate()
            .add(at(uv.clone().add(texel_x()), r1.clone())),
    );
    let dpdy = db.clone().less_than(dt.clone()).select(
        ce.clone().sub(at(uv.clone().add(texel_y()), b1.clone())),
        ce.clone().negate().add(at(uv.sub(texel_y()), t1.clone())),
    );
    // The `toVar()`s are declared in the JS order, not at first read.
    block(
        vec![p, c0, l2, l1, r1, r2, b2, b1, t1, t2, dl, dr, db, dt, ce],
        cross(dpdx, dpdy).normalize(),
    )
}

/// `getParallaxCorrectNormal( normal, cubeSize, cubePos )` —
/// `getParallaxCorrectNormal.js`, box-projected cube mapping: `normal` bent
/// so that a cube map captured at `cubePos` reads as the inside of a box of
/// `cubeSize` around it, from `positionWorld`.
pub fn get_parallax_correct_normal(
    normal: NodeRef,
    cube_size: NodeRef,
    cube_pos: NodeRef,
) -> NodeRef {
    // `EPSILON`.
    const EPSILON: f64 = 1e-6;
    let n_dir = to_const(None, normal.normalize());
    let positive = n_dir.greater_than_equal(float(0.0));

    // Axis-aligned directions are kept away from zero so the distances stay
    // finite.
    let safe_dir = positive.select(n_dir.max(EPSILON), n_dir.min(float(EPSILON).negate()));
    let extent = to_const(None, cube_size.mul(0.5));
    let distances = to_const(
        None,
        positive
            .select(extent.clone(), extent.negate())
            .add(cube_pos.clone())
            .sub(position_world())
            .div(safe_dir),
    );
    let correction = to_const(None, distances.x().min(distances.y()).min(distances.z()));

    position_world().add(n_dir.mul(correction)).sub(cube_pos)
}

/// `viewZToOrthographicDepth( viewZ, near, far )` — `ViewportDepthNode.js`:
/// `( viewZ + near ) / ( near - far )`, the view-space z mapped to `[0,1]`
/// between the clip planes.
pub fn view_z_to_orthographic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    view_z.into().add(near.clone()).div(near.sub(far))
}

/// `viewZToReversedOrthographicDepth( viewZ, near, far )` —
/// `ViewportDepthNode.js`: `( viewZ + far ) / ( far - near )`, the
/// orthographic depth for a reversed depth buffer.
pub fn view_z_to_reversed_orthographic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    view_z.into().add(far.clone()).div(far.sub(near))
}

/// `orthographicDepthToViewZ( depth, near, far )` — `ViewportDepthNode.js`:
/// `( near - far ) * depth - near`, or `( far - near ) * depth - far` with a
/// reversed depth buffer. Which it is, is the building renderer's.
pub fn orthographic_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (depth, near, far) = (depth.into(), near.into(), far.into());
    by_depth_direction(Type::F32, move |reversed| {
        let (from, to) = if reversed {
            (far.clone(), near.clone())
        } else {
            (near.clone(), far.clone())
        };
        from.clone().sub(to).mul(depth.clone()).sub(from)
    })
}

/// `viewZToReversedPerspectiveDepth( viewZ, near, far )` —
/// `ViewportDepthNode.js`: `near * ( viewZ + far ) / ( viewZ * ( near - far
/// ) )`.
pub fn view_z_to_reversed_perspective_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (view_z, near, far) = (view_z.into(), near.into(), far.into());
    near.clone()
        .mul(view_z.clone().add(far.clone()))
        .div(view_z.mul(near.sub(far)))
}

/// `viewZToLogarithmicDepth( viewZ, near, far )` — `ViewportDepthNode.js`:
/// Ulrich's logarithmic depth with `K = 1`, `log2( -viewZ / near ) / log2(
/// far / near )`, `near` clamped to `1e-6` in a `toVar()`.
pub fn view_z_to_logarithmic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let near = to_var(None, near.into().max(1e-6));
    let numerator = log2(view_z.into().negate().div(near.clone()));
    let denominator = log2(far.into().div(near));
    numerator.div(denominator)
}

/// `logarithmicDepthToViewZ( depth, near, far )` — `ViewportDepthNode.js`:
/// the inverse of [`view_z_to_logarithmic_depth`], `-( e ^ ( depth * log(
/// far / near ) ) * near )`.
pub fn logarithmic_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let near = near.into();
    let exponent = depth.into().mul(log(far.into().div(near.clone())));
    float(std::f64::consts::E).pow(exponent).mul(near).negate()
}

/// `depth` — `ViewportDepthNode.DEPTH`: the fragment's own depth, as the camera
/// the building material is drawn with (`builder.camera`) writes it. It is
/// linear under an orthographic one.
pub fn depth() -> NodeRef {
    call(
        &inline_fn(0, Type::F32, move |_| {
            let view_z = position_view().z();
            if current_context(|cx| cx.orthographic_camera) {
                view_z_to_orthographic_depth(view_z, camera_near(), camera_far())
            } else {
                view_z_to_perspective_depth(view_z, camera_near(), camera_far())
            }
        }),
        Vec::new(),
    )
}

/// `linearDepth()` — `ViewportDepthNode.LINEAR_DEPTH` with no value: the
/// fragment's own depth, `viewZToOrthographicDepth( positionView.z,
/// cameraNear, cameraFar )`.
pub fn linear_depth() -> NodeRef {
    view_z_to_orthographic_depth(position_view().z(), camera_near(), camera_far())
}

/// `projectionDepth( depth, near, far )` — `ViewportDepthNode.js`: a depth
/// buffer value as `camera.projectionMatrix` would have produced it. Only a
/// logarithmic depth buffer makes the two differ; without one this is `depth`
/// itself. Which it is, is the building renderer's, so it is read then.
pub fn projection_depth(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (depth, near, far) = (depth.into(), near.into(), far.into());
    call(
        &inline_fn(0, Type::F32, move |_| {
            if !current_context(|cx| cx.logarithmic_depth_buffer) {
                return depth.clone();
            }
            let view_z = logarithmic_depth_to_view_z(depth.clone(), near.clone(), far.clone());
            view_z_to_perspective_depth(view_z, near.clone(), far.clone())
        }),
        Vec::new(),
    )
}

/// `depthToViewZ( depth, near, far, camera )` — `ViewportDepthNode.js`: a
/// depth buffer value as a view-space z, by the kind of `camera` that wrote
/// it: [`orthographic_depth_to_view_z`], or [`logarithmic_depth_to_view_z`]
/// with a logarithmic depth buffer, or [`perspective_depth_to_view_z`].
///
/// The camera's kind is read here, when the graph is made; [`linear_depth_of`]
/// is the form that asks the building material's camera. The renderer's kind
/// of depth buffer is read when a material is built.
pub fn depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
    camera: &(impl RenderCamera + ?Sized),
) -> NodeRef {
    let orthographic = camera.is_orthographic_camera();
    if orthographic {
        return orthographic_depth_to_view_z(depth, near, far);
    }
    depth_to_view_z_deferred(depth.into(), near.into(), far.into(), || false)
}

fn depth_to_view_z_by_kind(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
    orthographic: bool,
) -> NodeRef {
    if orthographic {
        orthographic_depth_to_view_z(depth, near, far)
    } else if current_context(|cx| cx.logarithmic_depth_buffer) {
        logarithmic_depth_to_view_z(depth, near, far)
    } else {
        perspective_depth_to_view_z(depth, near, far)
    }
}

/// [`depth_to_view_z`] for a camera that is only known once a material is
/// built: `orthographic` runs then, beside the read of
/// `renderer.logarithmicDepthBuffer`. A `Fn()` without a layout, so it inlines
/// and leaves no trace in the shader.
pub(crate) fn depth_to_view_z_deferred(
    depth: NodeRef,
    near: NodeRef,
    far: NodeRef,
    orthographic: impl Fn() -> bool + 'static,
) -> NodeRef {
    call(
        &inline_fn(0, Type::F32, move |_| {
            depth_to_view_z_by_kind(depth.clone(), near.clone(), far.clone(), orthographic())
        }),
        Vec::new(),
    )
}

/// `linearDepth( value )` — a depth-buffer value made linear:
/// `viewZToOrthographicDepth( depthToViewZ( value, cameraNear, cameraFar,
/// camera ), cameraNear, cameraFar )`, `camera` being the one the building
/// material is drawn with (`builder.camera`).
///
/// Before r188 an orthographic camera returned `value` untouched. It is the
/// same number, but now goes through both conversions like any other.
pub fn linear_depth_of(value: impl Into<NodeRef>) -> NodeRef {
    let view_z = depth_to_view_z_deferred(value.into(), camera_near(), camera_far(), || {
        current_context(|cx| cx.orthographic_camera)
    });
    view_z_to_orthographic_depth(view_z, camera_near(), camera_far())
}

/// `Fog.js`' `getViewZNode( builder )`: `builder.context.getViewZ` if an
/// enclosing [`context`] installed one, else `positionView.z`. Read inside a
/// fog factor's deferred body (see [`fog_factor_fn`]), so `positionView` is
/// the building material's own and the context is the one the builder has
/// pushed by then.
fn fog_view_z() -> NodeRef {
    current_context(|cx| cx.extra.get("getViewZ").cloned()).unwrap_or_else(|| position_view().z())
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `rangeFogFactor( near, far )`:
/// `smoothstep( near, far, viewZ.negate() )`, where `viewZ` is
/// `builder.context.getViewZ` or `positionView.z` (three's `getViewZNode`). So
/// `range_fog_factor( 2.7, 4.0 ).context( ContextValue::new().set(
/// "getViewZ", scene_pass_view_z ) )` is the page's own spelling
/// (`docs/nodes.md` §45).
///
/// Like three's, the factor reads `positionView` when the *material* is built,
/// not when the fog is made: it is an inline `Fn()` whose body
/// `resolve_fog_factor` runs inside the material's setup, so a
/// `SpriteNodeMaterial` fogs by its billboarded `v_positionView`
/// (`docs/nodes.md` §41).
pub fn range_fog_factor(near: impl Into<NodeRef>, far: impl Into<NodeRef>) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    fog_factor_fn(move || range_fog_factor_with_view_z(near.clone(), far.clone(), fog_view_z()))
}

/// `Fog.js`' factors are `Fn()`s whose `getViewZNode( builder )` runs during
/// the material's build, when `builder.context.setupPositionView` is the
/// material's own. The port's graph is eager, so the body is held in an
/// inline, argument-less call and run by [`resolve_fog_factor`] inside
/// `NodeMaterial` setup's position-view scope. A factor that reaches the
/// builder unresolved (used outside `scene.fogNode`, or wrapped in a
/// [`context`]) is inlined there, with the base class' `positionView`, which
/// is what it read before.
fn fog_factor_fn(body: impl Fn() -> NodeRef + 'static) -> NodeRef {
    call(&inline_fn(0, Type::F32, move |_| body()), Vec::new())
}

/// Runs a fog factor's deferred body (see [`range_fog_factor`]) in the
/// current material's context. Any other node is returned as it is.
pub(crate) fn resolve_fog_factor(factor: &NodeRef) -> NodeRef {
    resolve_fn_call(factor)
}

/// Runs an argument-less inline `Fn()` call's body in the current material's
/// context; any other node is returned as it is.
///
/// three.js runs every `Fn` body lazily, inside the build of the material that
/// uses it, so `normalWorld` in a `material.outputNode = Fn( … )( output )`
/// reads *that* material's `normalView` — normal-mapped and `DoubleSide`-
/// negated for a GLTF body. The port's graph is eager: built at the call site,
/// with no material in scope, `normal_world()` keys on the bare geometric
/// normal and the fragment re-assigns `normalView = normalViewGeometry` just
/// ahead of it. Holding the body in an argument-less call and resolving it here,
/// inside `NodeMaterial` setup, is the same deferral [`resolve_fog_factor`]
/// already gives `scene.fogNode`.
pub(crate) fn resolve_fn_call(node: &NodeRef) -> NodeRef {
    match node.node() {
        Node::Call { def, args } if !def.layout && args.is_empty() => (def.body)(&[]),
        _ => node.clone(),
    }
}

/// `rangeFogFactor( near, far ).context( { getViewZ: () => viewZ } )`, with
/// the override passed as an argument.
///
/// The form the port had before [`context`] existed (`docs/nodes.md` §24.3);
/// the generated WGSL is the same as the context form's.
pub fn range_fog_factor_with_view_z(
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    smoothstep(near, far, view_z.into().negate())
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `densityFogFactor( density )`,
/// the exponential squared fog `FogExp2` builds:
/// `density.mul( density, viewZ, viewZ ).negate().exp().oneMinus()`.
///
/// `viewZ` is `positionView.z.negate()` (or `builder.context.getViewZ`, as
/// in [`range_fog_factor`]), read twice. three.js' usage count turns it into a
/// `let nodeConstN`; the port's builder does not promote a negation on usage
/// (`docs/nodes.md` §8, "`toConst` on the shadow filter"), so the const is
/// taken here by hand and the WGSL is the same.
///
/// Deferred to the material's build as [`range_fog_factor`] is.
pub fn density_fog_factor(density: impl Into<NodeRef>) -> NodeRef {
    let density = density.into();
    fog_factor_fn(move || density_fog_factor_with_view_z(density.clone(), fog_view_z()))
}

/// [`density_fog_factor`] over an explicit view-space z, the
/// `.context( { getViewZ } )` form [`range_fog_factor_with_view_z`] documents.
pub fn density_fog_factor_with_view_z(
    density: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    let density = density.into();
    let view_z = to_const(None, view_z.into().negate());
    exp(density
        .clone()
        .mul(density)
        .mul(view_z.clone())
        .mul(view_z)
        .negate())
    .one_minus()
}

/// Port of `three.js/src/nodes/fog/Fog.js`'
/// `exponentialHeightFogFactor( density, height )`: fog only below the world
/// height `height`, thickening with the depth below it times the view distance.
///
/// ```js
/// const distance = height.sub( positionWorld.y ).max( 0 ).toConst();
/// const m = distance.mul( viewZ ).toConst();
/// return density.mul( density, m, m ).negate().exp().oneMinus();
/// ```
pub fn exponential_height_fog_factor(
    density: impl Into<NodeRef>,
    height: impl Into<NodeRef>,
) -> NodeRef {
    let (density, height) = (density.into(), height.into());
    fog_factor_fn(move || {
        exponential_height_fog_factor_with_view_z(density.clone(), height.clone(), fog_view_z())
    })
}

/// [`exponential_height_fog_factor`] over an explicit view-space z.
pub fn exponential_height_fog_factor_with_view_z(
    density: impl Into<NodeRef>,
    height: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    let density = density.into();
    let view_z = view_z.into().negate();
    let distance = to_const(None, height.into().sub(position_world().y()).max(0.0));
    let m = to_const(None, distance.mul(view_z));
    exp(density.clone().mul(density).mul(m.clone()).mul(m).negate()).one_minus()
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `fog( color, factor )`. The node it
/// mixes into is the material's output, supplied at setup time, so the pair is
/// carried as a `FogNode` and unpacked by `NodeMaterial::setup_output()`:
/// `vec4( mix( output.rgb, fogColor, factor ), output.a )`.
pub fn fog(color: impl Into<NodeRef>, factor: impl Into<NodeRef>) -> FogNode {
    FogNode {
        color: color.into(),
        factor: factor.into(),
    }
}

/// `scene.fogNode = fog( color, factor )`.
#[derive(Clone)]
pub struct FogNode {
    /// The fog color the output is mixed towards.
    pub color: NodeRef,
    /// How much fog to mix in, 0 (none) to 1 (fully fogged).
    pub factor: NodeRef,
}

/// By node identity — `fogNode.getCacheKey()`'s share of the render object's
/// dynamic cache key. A new `fog( … )` is a new program, as in three.js; a
/// uniform inside the same one is not.
impl std::hash::Hash for FogNode {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.color.key().hash(state);
        self.factor.key().hash(state);
    }
}

/// `LightsNode`'s four render-group uniforms for the point light at `index` of
/// the renderer's light list. Creating them here rather than inside
/// `phong.rs` keeps every `UniformSource` in one module.
pub(crate) fn light_color_intensity(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightColorIntensity(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn light_cutoff_distance(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightCutoffDistance(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn light_decay(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightDecay(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// The point light at `index` of the renderer's light list's **view-space**
/// position render-group uniform — `LightsNode`'s per-light view position.
pub fn light_view_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightViewPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `HemisphereLightNode`'s two extra render-group uniforms: the ground colour
/// (already multiplied by the light's intensity) and the light's **world**
/// position, which `lightPosition( light )` resolves to.
pub(crate) fn light_ground_color(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightGroundColor(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `lightPosition( light )` — `light.matrixWorld`'s translation.
pub fn light_world_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightWorldPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `lightTargetPosition( light )` — `light.target.matrixWorld`'s translation.
pub fn light_target_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightTargetPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `SpotLightNode.coneCosNode`.
pub(crate) fn light_cone_cos(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightConeCos(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `SpotLightNode.penumbraCosNode`.
pub(crate) fn light_penumbra_cos(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightPenumbraCos(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `RectAreaLightNode.halfWidth` — a `vec3` in world space.
pub(crate) fn light_half_width(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightHalfWidth(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `RectAreaLightNode.halfHeight` — a `vec3` in world space.
pub(crate) fn light_half_height(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightHalfHeight(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `lightShadowMatrix( light )`.
///
/// One node per light, as three caches it in `light.userData.shadowMatrix`:
/// two reads of the same light's matrix in one shader share a uniform.
pub fn shadow_matrix(index: usize) -> NodeRef {
    thread_local! {
        static CACHE: RefCell<HashMap<usize, NodeRef>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(index)
            .or_insert_with(|| {
                outside_sub_build(|| {
                    uniform(
                        UniformSource::ShadowMatrix(index),
                        Type::Mat4,
                        UniformGroup::Render,
                        None,
                    )
                })
            })
            .clone()
    })
}

/// `lightProjectionUV( light, position )` — `Lights.js`: `position` through
/// the light's shadow matrix, perspective-divided. Three's `position`
/// defaults to `positionWorld`; pass it. The light is named by its index,
/// as for [`shadow_matrix`].
pub fn light_projection_uv(light: usize, position: NodeRef) -> NodeRef {
    let position = if position.ty() == Type::Vec3 {
        vec4_join(vec![position, float(1.0)])
    } else {
        position
    };
    let spot_light_coord = shadow_matrix(light).mul(position);
    spot_light_coord.xyz().div(spot_light_coord.w())
}

/// `directPointLight( { color, lightVector, cutoffDistance, decayExponent } )`
/// — `PointLightNode.js`: the `( lightDirection, lightColor )` pair a point
/// light contributes, `lightColor` attenuated by
/// `getDistanceAttenuation()`.
pub fn direct_point_light(
    color: NodeRef,
    light_vector: NodeRef,
    cutoff_distance: NodeRef,
    decay_exponent: NodeRef,
) -> (NodeRef, NodeRef) {
    let attenuation = crate::materials::phong::distance_attenuation(
        length(light_vector.clone()),
        cutoff_distance,
        decay_exponent,
    );
    (light_vector.normalize(), color.mul(attenuation))
}

/// `PointShadowNode`'s shadow camera clipping planes —
/// `uniform( 'float' ).onRenderUpdate( () => shadow.camera.near / far )`.
pub(crate) fn shadow_camera_near(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCameraNear(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn shadow_camera_far(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCameraFar(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'bias', 'float', shadow )`.
pub(crate) fn shadow_bias(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowBias(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'normalBias', 'float', shadow )`.
pub(crate) fn shadow_normal_bias(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowNormalBias(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'radius', 'float', shadow )`.
pub(crate) fn shadow_radius(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowRadius(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'blurSamples', 'float', shadow )` — read by the two VSM blur
/// passes only.
pub(crate) fn shadow_blur_samples(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowBlurSamples(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'mapSize', 'vec2', shadow )`.
pub(crate) fn shadow_map_size(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowMapSize(index),
        Type::Vec2,
        UniformGroup::Render,
        None,
    )
}

/// `SunShadowNode`'s `uniform( 'mat4' ).onRenderUpdate( () =>
/// shadow.getMatrix( i ) )`.
pub(crate) fn shadow_cascade_matrix(index: usize, cascade: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCascadeMatrix(index, cascade),
        Type::Mat4,
        UniformGroup::Render,
        None,
    )
}

/// `SunShadowNode`'s `uniform( 'vec4' ).onRenderUpdate( () =>
/// shadow._cascadeData[ i ] )`: the cascade's `( begin, end, fade start )`
/// view depths. A page reaches the same values with `reference( '_cascadeData',
/// 'vec4', sunLight.shadow ).element( cascade )`; here `index` names the light,
/// its place among the visible lights of the scene being drawn.
pub fn shadow_cascade_data(index: usize, cascade: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCascadeData(index, cascade),
        Type::Vec4,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'intensity', 'float', shadow )`.
pub(crate) fn shadow_intensity(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowIntensity(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `materialMetalness` / `materialRoughness`.
pub fn material_metalness() -> NodeRef {
    uniform(
        UniformSource::MaterialMetalness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIOR` / `materialSpecularIntensity` / `materialSpecularColor` —
/// `MeshPhysicalNodeMaterial.setupSpecular()`'s three uniforms.
pub fn material_ior() -> NodeRef {
    uniform(
        UniformSource::MaterialIor,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialSpecularIntensity`.
pub fn material_specular_intensity() -> NodeRef {
    uniform(
        UniformSource::MaterialSpecularIntensity,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialSpecularColor`.
pub fn material_specular_color() -> NodeRef {
    uniform(
        UniformSource::MaterialSpecularColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialSheen` — `MaterialNode.SHEEN`'s two halves. Three multiplies them
/// in the shader (`sheenColor.mul( sheen )`, with its own "Move this mul() to
/// CPU" note beside it), and the dumps carry both uniforms, so the port does
/// the same.
pub fn material_sheen() -> NodeRef {
    uniform(
        UniformSource::MaterialSheen,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

pub(crate) fn material_sheen_color() -> NodeRef {
    uniform(
        UniformSource::MaterialSheenColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialSheenRoughness` — the raw uniform. `MaterialNode.SHEEN_ROUGHNESS`
/// clamps it to `[ 0.0001, 1 ]`; see [`crate::materials::setup`].
pub fn material_sheen_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialSheenRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIridescence` — `MaterialNode.IRIDESCENCE`, the bare uniform:
/// three gives it no map branch (glTF's `iridescenceTexture` reaches
/// `material.iridescenceMap` and is then never read).
pub fn material_iridescence() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescence,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIridescenceIOR` — `MaterialNode.IRIDESCENCE_IOR`.
pub fn material_iridescence_ior() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceIor,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialReference( 'iridescenceThicknessMaximum', 'float' )`, which `MaterialNode.IRIDESCENCE_THICKNESS` builds
/// first and, with no thickness map, reads alone.
pub fn material_iridescence_thickness_max() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceThicknessMax,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialReference( 'iridescenceThicknessMinimum', 'float' )`, read only
/// with a thickness map.
pub fn material_iridescence_thickness_min() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceThicknessMin,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialDispersion` — `MaterialNode.DISPERSION`.
pub fn material_dispersion() -> NodeRef {
    uniform(
        UniformSource::MaterialDispersion,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialRetroreflectivity` — `MaterialNode.RETROREFLECTIVITY`, the raw
/// uniform; the lighting model clamps it where it reads it.
pub fn material_retroreflectivity() -> NodeRef {
    uniform(
        UniformSource::MaterialRetroreflectivity,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialDiffuseRoughness` — `MaterialNode.DIFFUSE_ROUGHNESS` without a
/// map, the raw uniform. `setupVariants()` clamps it into `DiffuseRoughness`.
pub fn material_diffuse_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialDiffuseRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialNormalScale` — a `vec2`.
/// `materialAnisotropyVector` — `vec2( anisotropy * cos( anisotropyRotation ),
/// anisotropy * sin( anisotropyRotation ) )`, which three keeps as one uniform
/// (`MaterialProperties.js` updates it from the two material fields).
pub fn material_anisotropy_vector() -> NodeRef {
    uniform(
        UniformSource::MaterialAnisotropyVector,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoat`.
pub fn material_clearcoat() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoat,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoatRoughness`.
pub fn material_clearcoat_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoatRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialTransmission`.
pub fn material_transmission() -> NodeRef {
    uniform(
        UniformSource::MaterialTransmission,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialThickness`.
pub fn material_thickness() -> NodeRef {
    uniform(
        UniformSource::MaterialThickness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialAttenuationDistance`.
pub fn material_attenuation_distance() -> NodeRef {
    uniform(
        UniformSource::MaterialAttenuationDistance,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialAttenuationColor`.
pub fn material_attenuation_color() -> NodeRef {
    uniform(
        UniformSource::MaterialAttenuationColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoatNormalScale`.
pub(crate) fn material_clearcoat_normal_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoatNormalScale,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

pub(crate) fn material_normal_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialNormalScale,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

/// `materialRoughness`.
pub fn material_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialMetalness` as `MaterialNode.setup()` builds it for the material
/// being set up: `material.metalness`, times `metalnessMap.b` when the
/// material has a map (glTF packs metalness in blue).
///
/// [`material_metalness`] is the uniform alone. This is the node three's
/// `materialMetalness` stands for in a graph, and the one a deferred MRT
/// output reads, as `webgpu_postprocessing_ssr_denoise`'s `vec4(
/// diffuseColor.rgb, materialMetalness )` does. Within one material setup
/// every call returns the same node, which the material's own `Metalness`
/// also reads, so the map is sampled once. Outside a material setup it is
/// the uniform.
pub fn material_metalness_value() -> NodeRef {
    current_context(|cx| cx.material_metalness.clone()).unwrap_or_else(material_metalness)
}

/// `materialRoughness` as `MaterialNode.setup()` builds it for the material
/// being set up: `material.roughness`, times `roughnessMap.g` when the
/// material has a map. The unclamped value, before `getRoughness()` adds the
/// geometry term; see [`material_metalness_value`] for when to use it.
pub fn material_roughness_value() -> NodeRef {
    current_context(|cx| cx.material_roughness.clone()).unwrap_or_else(material_roughness)
}

/// Install the material's `materialMetalness` / `materialRoughness` nodes for
/// the duration of `f`.
pub(crate) fn with_material_values<R>(
    metalness: NodeRef,
    roughness: NodeRef,
    f: impl FnOnce() -> R,
) -> R {
    let _values = push_context(|cx| {
        cx.material_metalness = Some(metalness);
        cx.material_roughness = Some(roughness);
    });
    f()
}

/// `materialBumpScale`.
pub(crate) fn material_bump_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialBumpScale,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialReference( 'displacementScale', 'float' )`.
pub(crate) fn material_displacement_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialDisplacementScale,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialReference( 'displacementBias', 'float' )`.
pub(crate) fn material_displacement_bias() -> NodeRef {
    uniform(
        UniformSource::MaterialDisplacementBias,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `toneMappingExposure` — `RenderOutputNode`'s render-group `f32`.
pub fn tone_mapping_exposure() -> NodeRef {
    uniform(
        UniformSource::ToneMappingExposure,
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `inverseSqrt( x )`.
pub fn inverse_sqrt(x: impl Into<NodeRef>) -> NodeRef {
    math_node("inverseSqrt", vec![x.into()])
}

/// `AccessorsUtils.js`' `TBNViewMatrix` — `mat3( tangentView, bitangentView,
/// normalView ).toVar( 'TBNViewMatrix' )`. Three tags it with whichever
/// sub-build layers its descendants declare, which is why the centre teapot's
/// dump calls it `NORMAL_TBNViewMatrix`; here the layer is simply still open.
pub fn tbn_view_matrix() -> NodeRef {
    // Keyed like `tangentView` and `normalWorld`, and for the same reason: the
    // frame it joins depends on the material's side, so a singleton would bake
    // in whichever material was built first.
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    let key = normal_key();
    if let Some(node) = CELL.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("TBNViewMatrix"),
        join(
            Type::Mat3,
            vec![tangent_view(), bitangent_view(), normal_view()],
        ),
    );
    CELL.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// Port of `NormalMapNode` for `TangentSpaceNormalMap` with no scale:
/// `normalize( TBNViewMatrix * ( texel * 2 - 1 ).xyz )`.
///
/// The whole expression is built inside the `NORMAL` sub-build layer, the way
/// `NodeMaterial.setup()` wraps `setupNormal()` in `subBuild( …, 'NORMAL' )`:
/// that is what stops `normalView` inside the TBN frame from recursing into
/// this node, and what prefixes the four vars the layer names.
pub fn normal_map(node: impl Into<NodeRef>) -> NodeRef {
    let texel = node.into();
    in_sub_build("NORMAL", || {
        tbn_view_matrix()
            .mul(texel.mul(2.0).sub(1.0).xyz())
            .normalize()
    })
}

/// `normalMap( node, scale )` — the `scaleNode` branch of `NormalMapNode`:
/// `vec3( ( texel * 2 - 1 ).xy * scale, ( texel * 2 - 1 ).z )` through the TBN.
///
/// The unpacked texel is read twice, so it lands in a var of its own; the
/// no-scale [`normal_map`] reads it once and does not.
pub fn normal_map_scaled(node: impl Into<NodeRef>, scale: NodeRef) -> NodeRef {
    let texel = node.into();
    in_sub_build("NORMAL", || normal_map_scaled_unlayered(texel, scale))
}

/// [`normal_map_scaled`] outside the `NORMAL` layer — `NormalMapNode` as it
/// builds in a graph `setupNormal()` does not wrap, such as a
/// `fragmentNode`'s [`material_normal`].
fn normal_map_scaled_unlayered(texel: NodeRef, scale: NodeRef) -> NodeRef {
    let unpacked = to_var(None, texel.mul(2.0).sub(1.0));
    tbn_view_matrix()
        .mul(vec3_join(vec![unpacked.xy().mul(scale), unpacked.z()]))
        .normalize()
}

/// `sqrt( x )`.
pub fn sqrt(x: impl Into<NodeRef>) -> NodeRef {
    math_node("sqrt", vec![x.into()])
}

/// `atan( x )` — `MathNode.ATAN` with one argument; [`NodeRef::atan2`] is the
/// one with two.
pub fn atan(x: impl Into<NodeRef>) -> NodeRef {
    math_node("atan", vec![x.into()])
}

/// `max( a, b )`.
pub fn max(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math_node("max", vec![a.into(), b.into()])
}

// ---------------------------------------------------------------------------
// the fluent surface
// ---------------------------------------------------------------------------

/// The canonical swizzle for a whole value of this type — `SplitNode` collapses
/// `.rgb` on a `vec3` to nothing, which is why the dumped shaders read
/// `dot( nodeVar0.xyz, … )` and not `nodeVar0.xyz.xyz`.
fn whole(ty: Type) -> &'static str {
    match ty.components() {
        1 => "x",
        2 => "xy",
        3 => "xyz",
        _ => "xyzw",
    }
}

fn swizzle(node: NodeRef, components: &'static str) -> NodeRef {
    if components == whole(node.ty()) {
        return node;
    }
    // `.y` on a scalar is the scalar itself; `.xyz` on one is a `SplitNode`
    // that `generate_swizzle` splats.
    if node.ty().components() == 1 && components.len() == 1 {
        return node;
    }
    let ty = Type::vector_of(node.ty().component_type(), components.len());
    NodeRef::new(Node::Swizzle {
        node,
        components,
        ty,
    })
}

impl NodeRef {
    // --- arithmetic ---
    /// `a.add( b )` — `a + b`.
    pub fn add(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("+", self.clone(), other.into())
    }
    /// `a.sub( b )` — `a - b`.
    pub fn sub(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("-", self.clone(), other.into())
    }
    /// `a.mul( b )` — `a * b`.
    pub fn mul(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("*", self.clone(), other.into())
    }
    /// `a.div( b )` — `a / b`.
    pub fn div(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("/", self.clone(), other.into())
    }
    /// `OperatorNode( '%' )` — `( a % b )` on integers, and the floored
    /// `tsl_mod_*` helper on floats.
    pub fn modulo(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("%", self.clone(), other.into())
    }
    /// `a.equal( b )` — `a == b`.
    pub fn equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("==", self.clone(), other.into())
    }
    /// `a.notEqual( b )` — `a != b`.
    pub fn not_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("!=", self.clone(), other.into())
    }
    /// `a.lessThanEqual( b )` — `a <= b`.
    pub fn less_than_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<=", self.clone(), other.into())
    }
    /// `a.greaterThan( b )` — `a > b`.
    pub fn greater_than(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">", self.clone(), other.into())
    }
    /// `a.greaterThanEqual( b )` — `a >= b`.
    pub fn greater_than_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">=", self.clone(), other.into())
    }
    /// `a.lessThan( b )` — `a < b`.
    pub fn less_than(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<", self.clone(), other.into())
    }
    /// `a.and( b )` — `a && b`.
    pub fn and(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("&&", self.clone(), other.into())
    }
    /// `a.or( b )` — `a || b`.
    pub fn or(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("||", self.clone(), other.into())
    }
    /// `x.not()` — `( ! x )`.
    pub fn not(&self) -> NodeRef {
        NodeRef::new(Node::Not { node: self.clone() })
    }
    // --- bitwise (the MaterialX integer hashes) ---
    /// `a.shiftLeft( b )` — `a << b`.
    pub fn shift_left(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<<", self.clone(), other.into())
    }
    /// `a.shiftRight( b )` — `a >> b`.
    pub fn shift_right(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">>", self.clone(), other.into())
    }
    /// `a.bitAnd( b )` — `a & b`.
    pub fn bit_and(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("&", self.clone(), other.into())
    }
    /// `a.bitOr( b )` — `a | b`.
    pub fn bit_or(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("|", self.clone(), other.into())
    }
    /// `a.bitXor( b )` — `a ^ b`.
    pub fn bit_xor(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("^", self.clone(), other.into())
    }

    /// `oneMinus()` — `1.0 - x`, emitted in that order.
    pub fn one_minus(&self) -> NodeRef {
        binary("-", 1.0.into(), self.clone())
    }

    /// `x.negate()` — `-x`.
    pub fn negate(&self) -> NodeRef {
        NodeRef::new(Node::Neg {
            node: self.clone(),
            ty: math_input_type("negate", std::slice::from_ref(self)),
        })
    }

    // --- builtins ---
    /// `x.normalize()` — `MathNode.NORMALIZE`.
    pub fn normalize(&self) -> NodeRef {
        math_node("normalize", vec![self.clone()])
    }
    /// `x.cos()` — `MathNode.COS`.
    pub fn cos(&self) -> NodeRef {
        math_node("cos", vec![self.clone()])
    }
    /// `x.sin()` — `MathNode.SIN`.
    pub fn sin(&self) -> NodeRef {
        math_node("sin", vec![self.clone()])
    }
    /// `x.asin()` — `MathNode.ASIN`.
    pub fn asin(&self) -> NodeRef {
        math_node("asin", vec![self.clone()])
    }
    /// `y.atan( x )` — `MathNode.ATAN` with two arguments, which WGSL spells
    /// `atan2( y, x )`. The receiver is the numerator, as in TSL.
    pub fn atan2(&self, x: impl Into<NodeRef>) -> NodeRef {
        math_node("atan2", vec![self.clone(), x.into()])
    }
    /// `x.floor()` — `MathNode.FLOOR`.
    pub fn floor(&self) -> NodeRef {
        math_node("floor", vec![self.clone()])
    }
    /// `x.fract()` — `MathNode.FRACT`.
    pub fn fract(&self) -> NodeRef {
        math_node("fract", vec![self.clone()])
    }
    /// `x.sqrt()` — `MathNode.SQRT`.
    pub fn sqrt(&self) -> NodeRef {
        math_node("sqrt", vec![self.clone()])
    }
    /// `x.abs()` — `MathNode.ABS`.
    pub fn abs(&self) -> NodeRef {
        math_node("abs", vec![self.clone()])
    }
    /// `saturate()` — `clamp( x, 0, 1 )`.
    pub fn saturate(&self) -> NodeRef {
        self.clamp(0.0, 1.0)
    }
    /// `x.pow( y )` — `MathNode.POW`.
    pub fn pow(&self, other: impl Into<NodeRef>) -> NodeRef {
        math_node("pow", vec![self.clone(), other.into()])
    }
    /// `pow3( x )` — `MathNode`'s `POW3` is the multiplication chain
    /// `x * x * x`, not a `pow()` call.
    pub fn pow3(&self) -> NodeRef {
        self.mul(self.clone()).mul(self.clone())
    }

    /// `node.reciprocal()` — `1.0 / node`, which is how `OperatorNode` prints it.
    pub fn reciprocal(&self) -> NodeRef {
        float(1.0).div(self.clone())
    }

    /// `x.exp2()` — see [`exp2`].
    pub fn exp2(&self) -> NodeRef {
        exp2(self.clone())
    }
    /// `x.max( y )` — `MathNode.MAX`.
    pub fn max(&self, other: impl Into<NodeRef>) -> NodeRef {
        math_node("max", vec![self.clone(), other.into()])
    }
    /// `x.min( y )` — `MathNode.MIN`.
    pub fn min(&self, other: impl Into<NodeRef>) -> NodeRef {
        math_node("min", vec![self.clone(), other.into()])
    }
    /// `x.clamp( lo, hi )` — `MathNode.CLAMP`.
    pub fn clamp(&self, lo: impl Into<NodeRef>, hi: impl Into<NodeRef>) -> NodeRef {
        math_node("clamp", vec![self.clone(), lo.into(), hi.into()])
    }
    /// `a.dot( b )` — see [`dot`].
    pub fn dot(&self, other: impl Into<NodeRef>) -> NodeRef {
        dot(self.clone(), other)
    }
    /// `a.cross( b )` — see [`cross`].
    pub fn cross(&self, other: impl Into<NodeRef>) -> NodeRef {
        cross(self.clone(), other)
    }
    /// `adjustment.mix( a, b )` — see [`mix`].
    pub fn mix(&self, a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
        // `adjustment.mix( a, b )` in TSL means `mix( a, b, adjustment )`.
        mix(a, b, self.clone())
    }

    // --- swizzles ---
    /// `node[ components ]` — the general form of `.x` / `.xy` / `.rgb`, for
    /// when the component is chosen at build time.
    pub fn swizzle(&self, components: &'static str) -> NodeRef {
        swizzle(self.clone(), components)
    }

    /// `node.x` — the first component.
    pub fn x(&self) -> NodeRef {
        swizzle(self.clone(), "x")
    }
    /// `node.y` — the second component.
    pub fn y(&self) -> NodeRef {
        swizzle(self.clone(), "y")
    }
    /// `node.z` — the third component.
    pub fn z(&self) -> NodeRef {
        swizzle(self.clone(), "z")
    }
    /// `node.w` — the fourth component.
    pub fn w(&self) -> NodeRef {
        swizzle(self.clone(), "w")
    }
    /// `node.xy` — the first two components.
    pub fn xy(&self) -> NodeRef {
        swizzle(self.clone(), "xy")
    }
    /// `node.yz` — the second and third components.
    pub fn yz(&self) -> NodeRef {
        swizzle(self.clone(), "yz")
    }
    /// `node.zw` — the third and fourth components.
    pub fn zw(&self) -> NodeRef {
        swizzle(self.clone(), "zw")
    }
    /// `node.zx` — the third and first components.
    pub fn zx(&self) -> NodeRef {
        swizzle(self.clone(), "zx")
    }
    /// `node.xyz` — the first three components.
    pub fn xyz(&self) -> NodeRef {
        swizzle(self.clone(), "xyz")
    }
    /// `node.xz` — the first and third components.
    pub fn xz(&self) -> NodeRef {
        swizzle(self.clone(), "xz")
    }
    /// `node.zzz` — the third component broadcast to a `vec3`.
    pub fn zzz(&self) -> NodeRef {
        swizzle(self.clone(), "zzz")
    }
    /// `node.rgb` — the first three components, spelled for a color.
    pub fn rgb(&self) -> NodeRef {
        swizzle(self.clone(), "xyz")
    }
    /// `node.a` — the fourth component, spelled for a color's alpha.
    pub fn a(&self) -> NodeRef {
        swizzle(self.clone(), "w")
    }

    /// `vec4( node.x, node.y, z, node.w )` — `SetNode` for `.setZ()`.
    pub fn set_z(&self, z: impl Into<NodeRef>) -> NodeRef {
        join(Type::Vec4, vec![self.x(), self.y(), z.into(), self.w()])
    }

    // --- conversion ---
    /// `type( node )` — cast to another type, a no-op if `node` is already `ty`.
    pub fn to(&self, ty: Type) -> NodeRef {
        if self.ty() == ty {
            return self.clone();
        }
        NodeRef::new(Node::Cast {
            node: self.clone(),
            ty,
        })
    }

    /// `m.element( i )` — a matrix column, a vector component, or an element
    /// of an `array( … )`.
    pub fn element(&self, index: usize) -> NodeRef {
        self.element_node(constant(Type::U32, vec![index as f64]))
    }

    /// Whether this is an `array< T, N >`, itself or in a var or a `let`:
    /// [`ty`](Self::ty) is then the element's type.
    fn is_array(&self) -> bool {
        match self.node() {
            Node::ConstArray { .. } | Node::ArrayVar { .. } | Node::Array { .. } => true,
            Node::Var(v) | Node::Let(v) => v.value.is_array(),
            _ => false,
        }
    }

    /// `array( … ).element( node )`.
    pub fn element_node(&self, index: NodeRef) -> NodeRef {
        let ty = match self.ty() {
            Type::Mat4 => Type::Vec4,
            Type::Mat3 => Type::Vec3,
            Type::Mat2 => Type::Vec2,
            // An `array< T, N >`'s element is a whole `T`; indexing anything
            // else is a *vector component*, so it is one scalar
            // (`ArrayElementNode.getNodeType()` over `getElementType()`).
            // Without the distinction a `vec2`'s `[ 0 ]` claims to be a
            // `vec2`, which `NodeBuilder.format()` then swizzles down —
            // `nodeVar1[ 0 ].x`, which three does not emit.
            other if self.is_array() => other,
            other => other.component_type(),
        };
        NodeRef::new(Node::Element {
            node: self.clone(),
            index,
            ty,
        })
    }

    /// `cond.select( a, b )`.
    pub fn select(&self, a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
        let a = a.into();
        let ty = a.ty();
        NodeRef::new(Node::Select {
            cond: self.clone(),
            a,
            b: b.into(),
            ty,
        })
    }

    /// `.flipY()` — `FlipNode` over the y component: `vec2( v.x, 1.0 - v.y )`.
    ///
    /// `FlipNode.generate()` does not ask the usage counter for a temp, it
    /// takes one unconditionally (`builder.getVarFromNode( this )`) and assigns
    /// the *source* snippet into it, because it has to read two components of
    /// the source and will not evaluate it twice. So the var here is explicit
    /// rather than a `needs_var` promotion, and it is the flip's var, not the
    /// source's.
    ///
    /// **Divergence, cosmetic** (`docs/nodes.md` §8): three writes the flipped
    /// component as the bare string `1.0 - v.y`; the port builds it out of
    /// `sub`, so it comes out parenthesised as `( 1.0 - v.y )`. Same value,
    /// two characters more.
    pub fn flip_y(&self) -> NodeRef {
        let source = to_var(None, self.clone());
        match self.ty() {
            Type::Vec2 => vec2_join(vec![source.x(), float(1.0).sub(source.y())]),
            Type::Vec3 => vec3_join(vec![source.x(), float(1.0).sub(source.y()), source.z()]),
            Type::Vec4 => vec4_join(vec![
                source.x(),
                float(1.0).sub(source.y()),
                source.z(),
                source.w(),
            ]),
            ty => panic!("flipY() on a {ty:?}"),
        }
    }

    /// `.flipX()` — `FlipNode` over the x component: `vec2( 1.0 - v.x, v.y )`.
    /// Same var and same cosmetic parenthesisation as [`flip_y`](Self::flip_y);
    /// `ReflectorNode`'s default uv, `screenUV.flipX()`, is the caller.
    pub fn flip_x(&self) -> NodeRef {
        let source = to_var(None, self.clone());
        match self.ty() {
            Type::Vec2 => vec2_join(vec![float(1.0).sub(source.x()), source.y()]),
            Type::Vec3 => vec3_join(vec![float(1.0).sub(source.x()), source.y(), source.z()]),
            Type::Vec4 => vec4_join(vec![
                float(1.0).sub(source.x()),
                source.y(),
                source.z(),
                source.w(),
            ]),
            ty => panic!("flipX() on a {ty:?}"),
        }
    }

    /// `node.toVar( name )` — see [`to_var`].
    pub fn to_var(&self, name: &'static str) -> NodeRef {
        to_var(Some(name), self.clone())
    }

    /// `node.context( { … } )` — see [`context`].
    pub fn context(&self, value: ContextValue) -> NodeRef {
        context(self.clone(), value)
    }

    /// `node.isolate()` — see [`isolate`].
    pub fn isolate(&self) -> NodeRef {
        isolate(self.clone())
    }

    /// `node.toVarying( name )` — see [`to_varying`].
    pub fn to_varying(&self, name: &'static str) -> NodeRef {
        to_varying(Some(name), self.clone())
    }

    /// `target.addAssign( value )` — `target = ( target + value )`.
    pub fn add_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.add(value))
    }

    /// `target.subAssign( value )` — `target = ( target - value )`.
    pub fn sub_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.sub(value))
    }

    /// `target.mulAssign( value )` — `target = ( target * value )`.
    pub fn mul_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.mul(value))
    }

    /// `target.divAssign( value )` — `target = ( target / value )`.
    pub fn div_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.div(value))
    }

    /// `target.assign( value )` — a statement.
    pub fn assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Assign {
            target: self.clone(),
            value: value.into(),
        })
    }
}

// ---------------------------------------------------------------------------
// accessors (`three.js/src/nodes/accessors/`)
// ---------------------------------------------------------------------------

/// A module-level TSL constant: one node per thread, built on first use.
///
/// The body is built with no sub-build layer open, whoever asks first. Three's
/// constants are created at import, outside any layer, so `modelViewMatrix`
/// stays `modelViewMatrix` even when the `VERTEX` layer of [`tangent_world`]
/// is the first to reach it.
macro_rules! accessor {
    ($(#[$m:meta])* pub(crate) $name:ident, $body:expr) => {
        $(#[$m])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! {
                static CELL: Lazy<NodeRef> = const { Lazy::new() };
            }
            CELL.with(|c| c.get(|| outside_sub_build(|| $body)))
        }
    };
    ($(#[$m:meta])* $name:ident, $body:expr) => {
        $(#[$m])*
        pub fn $name() -> NodeRef {
            thread_local! {
                static CELL: Lazy<NodeRef> = const { Lazy::new() };
            }
            CELL.with(|c| c.get(|| outside_sub_build(|| $body)))
        }
    };
}

/// Run `f` with no sub-build layer open — see [`accessor!`].
fn outside_sub_build<R>(f: impl FnOnce() -> R) -> R {
    let _top = push_context(|cx| cx.sub_build = None);
    f()
}

accessor!(
    /// `positionGeometry` — the `position` attribute.
    position_geometry,
    attribute("position", Type::Vec3)
);
accessor!(
    /// `normalGeometry` — the `normal` attribute.
    normal_geometry,
    attribute("normal", Type::Vec3)
);
accessor!(
    /// `uv()` — the `uv` attribute, interpolated.
    uv,
    to_varying(None, attribute("uv", Type::Vec2))
);
accessor!(
    /// `uv( 1 )` — the `uv1` attribute (glTF's `TEXCOORD_1`), interpolated.
    /// `TextureNode.getDefaultUV()` picks between this and [`uv`] by the
    /// texture's [`channel`](crate::textures::Texture::channel).
    uv1,
    to_varying(None, attribute("uv1", Type::Vec2))
);
accessor!(
    /// `vertexColor()` over a three-component `color` attribute, widened to a
    /// `vec4` with an alpha of 1. See [`vertex_color`].
    pub(crate) vertex_color_rgb,
    to_varying(
        None,
        vec4_join(vec![attribute("color", Type::Vec3), float(1.0)])
    )
);
accessor!(
    /// `vertexColor()` over a four-component `color` attribute — three's
    /// `vertexAlphas`. See [`vertex_color`].
    pub(crate) vertex_color_rgba,
    to_varying(None, attribute("color", Type::Vec4))
);

/// `vertexColor()` — `VertexColorNode`, the `color` attribute interpolated.
///
/// `VertexColorNode.generate()` declares the node as `vec4` and takes the
/// attribute's own type from the geometry
/// (`builder.getTypeFromAttribute( geometryAttribute )`), so a three-component
/// attribute is widened with an alpha of 1 and a four-component one is read
/// whole. glTF `COLOR_0` is either; `PrimaryIonDrive.glb`'s is `VEC4`, which is
/// the `float32x4` at location 0 in three's dump of
/// `webgpu_postprocessing_bloom`. The widening happens *before* the varying, so
/// the interpolated value is a `vec4` both ways and the fragment stage reads it
/// whole.
///
/// **Divergence, deliberate** (`docs/nodes.md` §10): three's
/// `VertexColorNode.generate()` falls back to a white constant when the
/// geometry has no `color` attribute at all. The port decides on
/// `material.vertex_colors`, and the attribute has to be there.
pub fn vertex_color(item_size: usize) -> NodeRef {
    match item_size {
        4 => vertex_color_rgba(),
        _ => vertex_color_rgb(),
    }
}
accessor!(
    /// `vertexIndex`.
    vertex_index,
    NodeRef::new(Node::Builtin(Builtin::VertexIndex))
);
accessor!(
    /// `instanceIndex`.
    instance_index,
    NodeRef::new(Node::Builtin(Builtin::InstanceIndex))
);
accessor!(
    /// `invocationLocalIndex` — `@builtin( local_invocation_index )`, compute
    /// only; the entry point declares it only when a kernel reads it.
    invocation_local_index,
    NodeRef::new(Node::Builtin(Builtin::InvocationLocalIndex))
);
accessor!(
    /// `workgroupId` — `@builtin( workgroup_id )`, compute only.
    workgroup_id,
    NodeRef::new(Node::Builtin(Builtin::WorkgroupId))
);
accessor!(
    /// `localId` — `@builtin( local_invocation_id )`, compute only.
    local_id,
    NodeRef::new(Node::Builtin(Builtin::LocalId))
);
accessor!(
    /// `globalId` — `@builtin( global_invocation_id )`, compute only.
    global_id,
    NodeRef::new(Node::Builtin(Builtin::GlobalId))
);
accessor!(
    /// `numWorkgroups` — `@builtin( num_workgroups )`, compute only.
    num_workgroups,
    NodeRef::new(Node::Builtin(Builtin::NumWorkgroups))
);
accessor!(
    /// `subgroupSize` — `@builtin( subgroup_size )`, the number of invocations
    /// in a subgroup (`src/nodes/gpgpu/ComputeBuiltinNode.js:232`). Compute
    /// only, as in three; read in another stage it is three's warning and
    /// `0u`. A kernel that reads it gets `enable subgroups;` and needs a device
    /// with `wgpu::Features::SUBGROUP` — see [`subgroup_add`].
    subgroup_size,
    NodeRef::new(Node::Builtin(Builtin::SubgroupSize))
);
accessor!(
    /// `subgroupIndex` — `@builtin( subgroup_id )`, the index of the
    /// invocation's subgroup within its workgroup
    /// (`src/nodes/core/IndexNode.js:184`). Compute only: three reads it as an
    /// attribute builtin in the vertex stage and through a varying in the
    /// fragment stage, neither of which WGSL allows, so the port refuses both.
    subgroup_index,
    NodeRef::new(Node::Builtin(Builtin::SubgroupIndex))
);
accessor!(
    /// `invocationSubgroupIndex` — `@builtin( subgroup_invocation_id )`, the
    /// invocation's lane within its subgroup
    /// (`src/nodes/core/IndexNode.js:206`). Compute only, like
    /// [`subgroup_index`].
    invocation_subgroup_index,
    NodeRef::new(Node::Builtin(Builtin::InvocationSubgroupIndex))
);
accessor!(
    /// `frontFacing` — `@builtin( front_facing )`, fragment stage only.
    front_facing,
    NodeRef::new(Node::Builtin(Builtin::FrontFacing))
);
accessor!(
    /// `faceDirection` — `float( frontFacing ).mul( 2 ).sub( 1 )`: `1` on a
    /// front face, `-1` on a back face.
    face_direction,
    front_facing().to(Type::F32).mul(2.0).sub(1.0)
);
accessor!(
    /// `screenCoordinate`'s raw source: `@builtin( position )`.
    frag_coord,
    NodeRef::new(Node::Builtin(Builtin::FragCoord))
);

accessor!(
    /// `cameraProjectionMatrix`.
    camera_projection_matrix,
    uniform(
        UniformSource::CameraProjectionMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraProjectionMatrix")
    )
);
accessor!(
    /// `cameraViewMatrix`.
    camera_view_matrix,
    uniform(
        UniformSource::CameraViewMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraViewMatrix")
    )
);
accessor!(
    /// `cameraWorldMatrix`.
    camera_world_matrix,
    uniform(
        UniformSource::CameraWorldMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraWorldMatrix")
    )
);
accessor!(
    /// `cameraPosition` — the camera's world position, a `vec3` of its own
    /// rather than a column of `cameraWorldMatrix`, because that is the
    /// uniform three declares and names.
    camera_position,
    uniform(
        UniformSource::CameraPosition,
        Type::Vec3,
        UniformGroup::Render,
        Some("cameraPosition")
    )
);
accessor!(
    /// `modelWorldMatrix`.
    model_world_matrix,
    uniform(
        UniformSource::ModelWorldMatrix,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `modelNormalMatrix`.
    model_normal_matrix,
    uniform(
        UniformSource::ModelNormalMatrix,
        Type::Mat3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialColor`.
    material_color,
    uniform(
        UniformSource::MaterialColor,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialOpacity`.
    material_opacity,
    uniform(
        UniformSource::MaterialOpacity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialAlphaTest`.
    material_alpha_test,
    uniform(
        UniformSource::MaterialAlphaTest,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialRotation` — `SpriteMaterial.rotation`, the angle
    /// `SpriteNodeMaterial.setupPositionView()` rotates the quad by when the
    /// material sets no `rotationNode`.
    material_rotation,
    uniform(
        UniformSource::MaterialRotation,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialShininess`.
    material_shininess,
    uniform(
        UniformSource::MaterialShininess,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialSpecular`.
    material_specular,
    uniform(
        UniformSource::MaterialSpecular,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEmissive`.
    material_emissive,
    uniform(
        UniformSource::MaterialEmissive,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEmissiveIntensity`.
    pub(crate) material_emissive_intensity,
    uniform(
        UniformSource::MaterialEmissiveIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialAOMapIntensity` — the `getFloat( 'aoMapIntensity' )` inside
    /// `MaterialNode.AO`.
    pub(crate) material_ao_map_intensity,
    uniform(
        UniformSource::MaterialAoMapIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLightMapIntensity` — the `getFloat( 'lightMapIntensity' )`
    /// inside `MaterialNode.LIGHT_MAP`.
    pub(crate) material_light_map_intensity,
    uniform(
        UniformSource::MaterialLightMapIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialPointSize` — `PointsMaterial.size`, read from
    /// [`MeshBasicNodeMaterial::size`].
    material_point_size,
    uniform(
        UniformSource::MaterialPointSize,
        Type::F32,
        UniformGroup::Object,
        None
    )
);

// `MaterialNode`'s map-dependent scopes. Three resolves them against
// `builder.material` while the graph builds; the port builds a graph before
// it knows its material, so these take the material and read its maps then.
// Build the node from the material it is set on.

/// `builder.material.side` and `.flatShading` for the window in which a
/// [`material_normal`] / [`material_clearcoat_normal`] is built, which is
/// what three's build reads them from: the side for `negateOnBackSide()` in
/// the TBN frame and `normalView`, flat shading for `normalViewGeometry`.
/// `builder.geometry.hasAttribute( 'tangent' )` is not known until a mesh
/// draws the material, so it stays whatever the enclosing scope says —
/// outside a material setup, no tangent attribute (the derivative frame).
/// See `docs/nodes.md` §68.4.
fn with_material_normal_scope<R>(material: &MeshBasicNodeMaterial, f: impl FnOnce() -> R) -> R {
    let _material = push_context(|cx| {
        cx.material_side = material.side;
        cx.flat_shading = material.flat_shading;
        cx.in_material = true;
    });
    f()
}

/// `materialNormal` — `MaterialNode.NORMAL`: the material's `normalMap`
/// (scaled by `normalScale`), else its `bumpMap`, else `normalView`.
///
/// Built as three builds it in a `fragmentNode`: outside the `NORMAL`
/// sub-build `setupNormal()` opens, so the TBN frame's vars are unprefixed.
/// The material's `side` and `flat_shading` are read here, as three reads
/// them while it builds; a tangent attribute is not (`docs/nodes.md` §68.4).
pub fn material_normal(material: &MeshBasicNodeMaterial) -> NodeRef {
    with_material_normal_scope(material, || {
        match (&material.normal_map, &material.bump_map) {
            (Some(map), _) => normal_map_scaled_unlayered(
                material_texture("normalMap", map),
                material_normal_scale(),
            ),
            (None, Some(bump)) if !material.wireframe => bump_map_unlayered(
                |texture| texture(bump).x(),
                material_bump_scale(),
                normal_view(),
                Some(TextureReference::Material("bumpMap")),
            ),
            (None, _) => normal_view(),
        }
    })
}

/// `materialClearcoatNormal` — `MaterialNode.CLEARCOAT_NORMAL`: the
/// material's `clearcoatNormalMap` (scaled by `clearcoatNormalScale`), else
/// `normalView`. Side and flat shading as for [`material_normal`].
pub fn material_clearcoat_normal(material: &MeshBasicNodeMaterial) -> NodeRef {
    with_material_normal_scope(material, || match &material.clearcoat_normal_map {
        Some(map) => normal_map_scaled_unlayered(
            material_texture("clearcoatNormalMap", map),
            material_clearcoat_normal_scale(),
        ),
        None => normal_view(),
    })
}

/// `materialSpecularStrength` — `MaterialNode.SPECULAR_STRENGTH`: the
/// `specularMap`'s red channel, else `1`.
pub fn material_specular_strength(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.specular_map {
        Some(map) => material_texture("specularMap", map).x(),
        None => float(1.0),
    }
}

/// `materialLightMap` — `MaterialNode.LIGHT_MAP`: the `lightMap`'s colour
/// times `lightMapIntensity`, else black.
pub fn material_light_map(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.light_map {
        Some(map) => material_texture("lightMap", map)
            .rgb()
            .mul(material_light_map_intensity()),
        None => vec3(0.0, 0.0, 0.0),
    }
}

/// `materialAO` — `MaterialNode.AO`: `( aoMap.r - 1 ) * aoMapIntensity + 1`,
/// else `1`.
pub fn material_ao(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.ao_map {
        Some(map) => material_texture("aoMap", map)
            .x()
            .sub(float(1.0))
            .mul(material_ao_map_intensity())
            .add(float(1.0)),
        None => float(1.0),
    }
}

accessor!(
    /// `materialEnvIntensity` — `MeshStandardMaterial.envMapIntensity`.
    material_env_intensity,
    uniform(
        UniformSource::MaterialEnvIntensity,
        Type::F32,
        UniformGroup::Object,
        None,
    )
);
accessor!(
    /// `materialReflectivity`.
    material_reflectivity,
    uniform(
        UniformSource::MaterialReflectivity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialRefractionRatio` — `uniform( 0 ).onObjectUpdate( ( { material
    /// } ) => material.refractionRatio )`: the material's
    /// [`refraction_ratio`](crate::materials::MeshBasicNodeMaterial::refraction_ratio),
    /// per object.
    material_refraction_ratio,
    uniform(
        UniformSource::MaterialRefractionRatio,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEnvRotation` — the env map's rotation matrix.
    material_env_rotation,
    uniform(
        UniformSource::EnvRotationMatrix,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `backgroundRotation`.
    background_rotation,
    uniform(
        UniformSource::BackgroundRotation,
        Type::Mat4,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `backgroundBlurriness`, reused by `Background` as the texture LOD.
    background_blurriness,
    uniform(
        UniformSource::BackgroundBlurriness,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `backgroundIntensity`.
    background_intensity,
    uniform(
        UniformSource::BackgroundIntensity,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `time` — `TimerNode`, seconds since the renderer started.
    time,
    uniform(UniformSource::Time, Type::F32, UniformGroup::Render, None)
);
accessor!(
    /// `screenSize` in `ScreenNode.js`, the bound target's dimensions.
    viewport_size,
    uniform(
        UniformSource::ViewportSize,
        Type::Vec2,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `viewport` in `ScreenNode.js`, `( x, y, width, height )` in
    /// physical pixels. `.zw` is the pair a screen-space line width divides by.
    viewport,
    uniform(
        UniformSource::Viewport,
        Type::Vec4,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `screenDPR` — `renderer.getPixelRatio()`.
    screen_dpr,
    uniform(
        UniformSource::ScreenDpr,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `screenSize` in `ScreenNode.js`, the bound target's dimensions in
    /// physical pixels. The same node as [`viewport_size`]: three's
    /// `viewportSize` is the viewport rectangle's `.zw`, and the two only
    /// differ under a viewport smaller than the target, which no page that
    /// reads either sets.
    screen_size,
    viewport_size()
);
accessor!(
    /// `screenCoordinate` in `ScreenNode.js`, the fragment's position in
    /// physical pixels: `fragCoord.xy`, y down, as WebGPU has it.
    screen_coordinate,
    frag_coord().xy()
);
accessor!(
    /// `viewportCoordinate` — `ScreenNode.js`: `screenCoordinate.sub(
    /// viewport.xy )`, the fragment's position in physical pixels relative
    /// to the viewport rectangle's corner.
    viewport_coordinate,
    screen_coordinate().sub(viewport().xy())
);
accessor!(
    /// `viewportUV` — `ScreenNode.js`: `viewportCoordinate.div( viewportSize
    /// )`, normalised into `[0,1]` over the viewport rectangle. Three's
    /// `viewportSize` is `viewport.zw`, which is what this divides by
    /// (the port's [`viewport_size`] is the target's size).
    viewport_uv,
    viewport_coordinate().div(viewport().zw())
);
accessor!(
    /// `cameraNear` — `uniform( 'float' ).setName( 'cameraNear' )`, in the
    /// render group: the rendering camera's `near`.
    camera_near,
    uniform(
        UniformSource::CameraNear,
        Type::F32,
        UniformGroup::Render,
        Some("cameraNear")
    )
);
accessor!(
    /// `cameraFar` — as [`camera_near`], from `camera.far`.
    camera_far,
    uniform(
        UniformSource::CameraFar,
        Type::F32,
        UniformGroup::Render,
        Some("cameraFar")
    )
);
accessor!(
    /// `cameraNormalMatrix` — `uniform( camera.normalMatrix ).setName(
    /// 'cameraNormalMatrix' )`, in the render group.
    ///
    /// `WebGPURenderer` never updates a camera's `normalMatrix`, so the value
    /// three uploads is the identity the camera was constructed with; the port
    /// uploads the same (see [`UniformSource::CameraNormalMatrix`]). Under an
    /// `ArrayCamera` three switches to a per-sub-camera array; the port keeps
    /// the one uniform, as it does for [`camera_world_matrix`].
    camera_normal_matrix,
    uniform(
        UniformSource::CameraNormalMatrix,
        Type::Mat3,
        UniformGroup::Render,
        Some("cameraNormalMatrix")
    )
);
accessor!(
    /// `cameraProjectionMatrixInverse`. Named, like the other camera matrices:
    /// `uniform( camera.projectionMatrixInverse ).setName(
    /// 'cameraProjectionMatrixInverse' )`.
    camera_projection_matrix_inverse,
    uniform(
        UniformSource::CameraProjectionMatrixInverse,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraProjectionMatrixInverse")
    )
);
accessor!(
    /// `modelWorldMatrixInverse` — `object.matrixWorld` inverted, per object.
    /// Unnamed, so it takes a `nodeUniformN` slot.
    model_world_matrix_inverse,
    uniform(
        UniformSource::ModelWorldMatrixInverse,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineWidth` — `material.linewidth`.
    material_line_width,
    uniform(
        UniformSource::MaterialLineWidth,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineScale` — `material.scale`, the factor a dashed line puts
    /// on its `lineDistance` ahead of the dash test.
    material_line_scale,
    uniform(
        UniformSource::MaterialLineScale,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineDashSize` — `material.dashSize`.
    material_line_dash_size,
    uniform(
        UniformSource::MaterialLineDashSize,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineGapSize` — `material.gapSize`.
    material_line_gap_size,
    uniform(
        UniformSource::MaterialLineGapSize,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineDashOffset` — `material.dashOffset`.
    ///
    /// Three's `MaterialNode` reads the material when the program is built
    /// and writes `float( 0 )` instead of a uniform while `dashOffset` is 0.
    /// This accessor has no material in hand, so it is always the uniform;
    /// the two dashed materials make three's choice themselves
    /// (`crate::materials::line_dashed`). The value is the same either way.
    material_line_dash_offset,
    uniform(
        UniformSource::MaterialLineDashOffset,
        Type::F32,
        UniformGroup::Object,
        None
    )
);

accessor!(
    /// `screenUV` in `ScreenNode.js`: `screenCoordinate.div( screenSize )`, the fragment's position normalised into `[0,1]`.
    ///
    /// No Y flip, so y points *down*: `screenCoordinate` flips only under
    /// WebGL (`builder.isFlipY()`), and `webgpu_skinning`'s
    /// dumped background shader reads `( fragCoord.xy / render.nodeUniform0 ).y`
    /// straight.
    screen_uv,
    screen_coordinate().div(screen_size())
);

accessor!(
    /// `positionLocal` — `positionGeometry.toVarying( 'positionLocal' )`, so
    /// that instancing, morphing and skinning can reassign it and so that a
    /// fragment-stage read (the torus knot's `maskNode`) carries it across as a
    /// varying. A varying nothing in the fragment stage asks for stays a plain
    /// `var<private>` in the vertex shader, which is every other material.
    position_local,
    to_varying(Some("positionLocal"), position_geometry())
);
accessor!(
    /// `positionPrevious` — `positionGeometry.toVarying( 'positionPrevious' )`:
    /// the vertex's local position *last frame*, for
    /// [`velocity`](crate::nodes::velocity::velocity). Skinning reassigns it
    /// to the position under last frame's bones when the pass's MRT has a
    /// `velocity` output (`builder.needsPreviousData()`); everything else
    /// leaves it the geometry's position, which is right for a rigid mesh —
    /// its motion is all in the previous model matrix.
    position_previous,
    to_varying(Some("positionPrevious"), position_geometry())
);
accessor!(
    /// `normalLocal`.
    normal_local,
    to_var(Some("normalLocal"), normal_geometry())
);
accessor!(
    /// `modelViewMatrix` — [`mediump_model_view_matrix`] in a var.
    model_view_matrix,
    to_var(Some("modelViewMatrix"), mediump_model_view_matrix())
);
/// `mediumpModelViewMatrix` — `cameraViewMatrix.mul( modelWorldMatrix )`,
/// multiplied on the GPU. No var of its own: [`model_view_matrix`] is this
/// product `toVar`'d.
///
/// Three's is one shared node; this builds a fresh product per call. The
/// vertex stage always reaches the product through `modelViewMatrix`, and the
/// port counts a node's uses across both stages where three counts them per
/// stage, so a shared node read once in a fragment would be promoted to a var
/// there that three writes inline.
pub fn mediump_model_view_matrix() -> NodeRef {
    camera_view_matrix().mul(model_world_matrix())
}
accessor!(
    /// `highpModelViewMatrix` — `uniform( 'mat4' ).onObjectUpdate( … )
    /// .toVar( 'highpModelViewMatrix' )`: `camera.matrixWorldInverse *
    /// object.matrixWorld`, multiplied on the CPU in double precision and
    /// uploaded per object.
    ///
    /// Three's `ArrayCamera` branch (a `uniformArray` indexed by
    /// `cameraIndex`) is not ported; under an `ArrayCamera` the product is the
    /// array camera's own view matrix, as for [`camera_world_matrix`].
    highp_model_view_matrix,
    to_var(
        Some("highpModelViewMatrix"),
        uniform(
            UniformSource::HighpModelViewMatrix,
            Type::Mat4,
            UniformGroup::Object,
            None
        )
    )
);
accessor!(
    /// `highpModelNormalViewMatrix` — `uniform( 'mat3' ).onObjectUpdate( … )
    /// .toVar( 'highpModelNormalViewMatrix' )`: the normal matrix of
    /// [`highp_model_view_matrix`]'s product, per object. Same `ArrayCamera`
    /// caveat.
    highp_model_normal_view_matrix,
    to_var(
        Some("highpModelNormalViewMatrix"),
        uniform(
            UniformSource::HighpModelNormalViewMatrix,
            Type::Mat3,
            UniformGroup::Object,
            None
        )
    )
);

/// `Object3DNode( scope )`'s uniform: unnamed, in the object group, so it
/// takes a `nodeUniformN` slot, as three's does.
fn object_3d_uniform(scope: Object3DScope, object: Option<LiveValue>) -> NodeRef {
    let ty = match scope {
        Object3DScope::Radius => Type::F32,
        _ => Type::Vec3,
    };
    uniform(
        UniformSource::Object3D { scope, object },
        ty,
        UniformGroup::Object,
        None,
    )
}
accessor!(
    /// `modelDirection` — `ModelNode( DIRECTION )`: the drawn object's world
    /// direction (`object.getWorldDirection()`), per object.
    model_direction,
    object_3d_uniform(Object3DScope::Direction, None)
);
accessor!(
    /// `modelPosition` — `ModelNode( POSITION )`: the drawn object's world
    /// position, per object.
    model_position,
    object_3d_uniform(Object3DScope::Position, None)
);
accessor!(
    /// `modelScale` — `ModelNode( SCALE )`: the drawn object's world scale,
    /// per object.
    model_scale,
    object_3d_uniform(Object3DScope::Scale, None)
);
accessor!(
    /// `modelViewPosition` — `ModelNode( VIEW_POSITION )`: the drawn object's
    /// world position in the rendering camera's view space, per object.
    model_view_position,
    object_3d_uniform(Object3DScope::ViewPosition, None)
);
accessor!(
    /// `modelRadius` — `ModelNode( RADIUS )`: the radius of the drawn object's
    /// geometry's bounding sphere in world space, per object.
    model_radius,
    object_3d_uniform(Object3DScope::Radius, None)
);
/// `clipSpace` — `Position.js`' `Fn( builder => builder.context.clipSpace
/// .toVarying( 'v_clipSpace' ) ).once()()`: the material's clip-space vertex
/// output (its `vertexNode`, else `modelViewProjection`), carried into the
/// fragment stage. Fragment stage only, as in three: set up from a
/// vertex-stage node it warns once and yields `vec4()`, where reading the
/// varying would feed the vertex output back into itself.
///
/// The vertex output is not known when the node is made — a material's
/// `vertex_node` is set independently of its `fragment_node` — so the varying
/// wraps a [`CustomNode`] that reads `builder.context.clipSpace` at build
/// time, which [`NodeBuilder::build`](crate::nodes::NodeBuilder::build)
/// installs from the flow's position, as `NodeMaterial.setup()` does.
///
/// Cached in a plain cell, and not filled outside the sub-build layers as an
/// `accessor!` is: nothing in it can take a layer prefix (it holds no var,
/// and the port never prefixes a varying's name), and the stage test runs
/// at build time, not here.
pub fn clip_space() -> NodeRef {
    /// `builder.context.clipSpace`, the varying's value.
    struct ClipSpace;
    impl CustomNode for ClipSpace {
        fn type_name(&self) -> &'static str {
            "ClipSpace"
        }
        fn node_type(&self) -> Type {
            Type::Vec4
        }
        fn setup(&self, builder: &crate::nodes::NodeBuilder) -> NodeRef {
            builder
                .context("clipSpace")
                .unwrap_or_else(|| vec4(0.0, 0.0, 0.0, 0.0))
        }
    }
    /// The `Fn`'s stage test, around the varying.
    struct ClipSpaceFn(NodeRef);
    impl CustomNode for ClipSpaceFn {
        fn type_name(&self) -> &'static str {
            "ClipSpaceFn"
        }
        fn node_type(&self) -> Type {
            Type::Vec4
        }
        // An inlined `Fn()` call: `ShaderCallNodeInternal` is never cached in
        // a var of its own, so `clipSpace` read twice is the varying twice.
        fn is_cacheable(&self) -> bool {
            false
        }
        fn setup(&self, builder: &crate::nodes::NodeBuilder) -> NodeRef {
            if builder.is_fragment_stage() {
                return self.0.clone();
            }
            thread_local! { static WARNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
            if !WARNED.with(|w| w.replace(true)) {
                eprintln!("three-rs: TSL: `clipSpace` is only available in fragment stage.");
            }
            vec4(0.0, 0.0, 0.0, 0.0)
        }
    }
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| {
        c.get(|| {
            custom(ClipSpaceFn(to_varying(
                Some("v_clipSpace"),
                custom(ClipSpace),
            )))
        })
    })
}
/// `positionView` — `Position.js`' `Fn( builder => { … } ).once( [
/// 'POSITION', 'VERTEX' ] )`: `builder.context.setupPositionView()` carried in
/// `v_positionView`, except in the fragment stage of a material with a
/// `vertexNode`. That node replaces the position the varying is computed
/// from, so there it is recovered from the clip-space output instead:
/// `cameraProjectionMatrixInverse.mul( clipSpace )`, divided by its `w`.
pub fn position_view() -> NodeRef {
    if let Some(node) = override_node(|o| &o.position_view) {
        return node;
    }
    position_view_nodes().0
}

/// [`position_view`] as a varying's value reads it. Three builds that value in
/// the vertex stage, where `positionView` is always the varying. The port sets
/// a [`CustomNode`] up once, in the stage that reaches it first, so the
/// varying is named here instead of left to [`PositionViewFn`].
fn position_view_in_varying() -> NodeRef {
    override_node(|o| &o.position_view).unwrap_or_else(|| position_view_nodes().2)
}

/// The `Fn` behind [`position_view`], around the varying. Which arm it takes
/// is read from the build, as three reads `builder.material.vertexNode`: a
/// graph is made before the material it goes into.
struct PositionViewFn(NodeRef);

impl CustomNode for PositionViewFn {
    fn type_name(&self) -> &'static str {
        "PositionViewFn"
    }
    fn node_type(&self) -> Type {
        self.0.ty()
    }
    // An inlined `Fn()` call, as `clipSpace`'s is.
    fn is_cacheable(&self) -> bool {
        false
    }
    fn setup(&self, builder: &crate::nodes::NodeBuilder) -> NodeRef {
        if builder.is_fragment_stage() && current_context(|cx| cx.has_vertex_node) {
            position_view_from_clip_space()
        } else {
            self.0.clone()
        }
    }
}

/// `viewPos.xyz.div( viewPos.w ).toVar( 'positionView' )`.
fn position_view_from_clip_space() -> NodeRef {
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| {
        c.get(|| {
            outside_sub_build(|| {
                let view = camera_projection_matrix_inverse().mul(clip_space());
                to_var(Some("positionView"), view.xyz().div(view.w()))
            })
        })
    })
}
accessor!(
    /// `positionWorld` — `modelWorldMatrix * vec4( positionLocal, 1 )`, carried
    /// to the fragment stage as `v_positionWorld`.
    position_world,
    to_varying(
        Some("v_positionWorld"),
        model_world_matrix()
            .mul(vec4_join(vec![position_local(), float(1.0)]))
            .xyz()
    )
);
accessor!(
    /// `positionWorldDirection` — `positionLocal.transformDirection(
    /// modelWorldMatrix ).toVarying( 'v_positionWorldDirection' )
    /// .normalize().toVar( 'positionWorldDirection' )`.
    ///
    /// `transformDirection( m )` is `normalize( ( m * vec4( v, 0 ) ).xyz )`, so
    /// the direction is normalised twice: once in the vertex stage before it
    /// becomes a varying and once after the interpolation, which is what
    /// `CubeRenderTarget.fromEquirectangularTexture`'s box shader shows.
    position_world_direction,
    to_var(
        Some("positionWorldDirection"),
        to_varying(
            Some("v_positionWorldDirection"),
            model_world_matrix()
                .mul(vec4_join(vec![position_local(), float(0.0)]))
                .xyz()
                .normalize()
        )
        .normalize()
    )
);
/// `positionViewDirection`.
///
/// `vec3( 0, 0, 1 )` when `builder.camera.isOrthographicCamera` — every view
/// ray of an orthographic camera is parallel to its axis — and
/// `positionView.negate().toVarying( 'v_positionViewDirection' ).normalize()`
/// otherwise (`Position.js`). The camera's kind comes from the build context
/// (`SetupContext::orthographic`), so the two forms get separate cells.
///
/// Not an `accessor!`: `overrideNodes` can replace it wholesale (§27), and a
/// singleton cell would hand the replacement to the next material too. The
/// cell is still filled outside any sub-build layer, as an `accessor!` is,
/// so the first caller's layer (`reflect_view` in the `NORMAL` layer, say)
/// does not prefix the var for every later one.
pub fn position_view_direction() -> NodeRef {
    if let Some(node) = override_node(|o| &o.position_view_direction) {
        return node;
    }
    thread_local! {
        static PERSPECTIVE: Lazy<NodeRef> = const { Lazy::new() };
        static ORTHOGRAPHIC: Lazy<NodeRef> = const { Lazy::new() };
    }
    if current_context(|cx| cx.orthographic_camera) {
        ORTHOGRAPHIC.with(|c| {
            c.get(|| {
                outside_sub_build(|| to_var(Some("positionViewDirection"), vec3(0.0, 0.0, 1.0)))
            })
        })
    } else {
        PERSPECTIVE.with(|c| {
            c.get(|| {
                outside_sub_build(|| {
                    to_var(
                        Some("positionViewDirection"),
                        to_varying(
                            Some("v_positionViewDirection"),
                            position_view_in_varying().negate(),
                        )
                        .normalize(),
                    )
                })
            })
        })
    }
}
accessor!(
    /// `normalFlat` — `positionView.dFdx().cross( positionView.dFdy() )
    /// .normalize().toVar( 'normalFlat' )`. `dpdy()` carries WGSL's sign
    /// flip, so this prints as `normalize( cross( dpdx( v_positionView ), -
    /// dpdy( v_positionView ) ) )`.
    normal_flat,
    to_var(
        Some("normalFlat"),
        cross(dpdx(position_view()), dpdy(position_view())).normalize()
    )
);

/// `normalViewGeometry` — `Fn( builder => builder.isFlatShading() ? normalFlat :
/// transformNormalToView( normalLocal ).toVarying( 'v_normalViewGeometry'
/// ).normalize() ).once()().toVar( 'normalViewGeometry' )`.
pub fn normal_view_geometry() -> NodeRef {
    let flat = current_context(|cx| cx.flat_shading);
    if let Some(node) = NORMAL_VIEW_GEOMETRY.with(|m| m.borrow().get(&flat).cloned()) {
        return node;
    }
    let value = if flat {
        normal_flat()
    } else {
        to_varying(
            Some("v_normalViewGeometry"),
            camera_view_matrix()
                .mul(vec4_join(vec![
                    model_normal_matrix().mul(normal_local()),
                    float(0.0),
                ]))
                .xyz()
                .normalize(),
        )
        .normalize()
    };
    // `.once()` with no layer named, so its var never takes a layer's prefix,
    // whichever layer reaches it first.
    let node = outside_sub_build(|| to_var(Some("normalViewGeometry"), value));
    NORMAL_VIEW_GEOMETRY.with(|m| m.borrow_mut().insert(flat, node.clone()));
    node
}
/// `normalView` — `Normal.js`' `Fn( … ).once( [ 'NORMAL', 'VERTEX' ] )`.
///
/// Inside the `NORMAL` sub-build layer it is the geometric normal, under the
/// layer-prefixed name `NORMAL_normalView`; outside it, it is the material's
/// `normalNode` (reached through the build context) or, with no normal node,
/// the geometric normal again. Keyed by (layer, normal value) so that two
/// materials in the same process get their own node, which is what three.js'
/// per-build `nodeData` gives it for free.
/// The cache key every node that reads `normalView` shares: the open sub-build
/// layer plus the material's own normal node.
fn normal_key() -> NormalViewKey {
    let layer = current_context(|cx| cx.sub_build);
    let value = if layer.is_some() {
        None
    } else {
        current_context(|cx| cx.setup_normal.clone())
    };
    (
        layer,
        value.as_ref().map(|v| v.key()),
        current_context(|cx| cx.flat_shading),
        current_context(|cx| cx.material_side),
        current_context(|cx| cx.has_tangent),
        // An `overrideNodes( [ [ normalView, … ] ] )` material reads a wholly
        // different `normalView`, so everything cached off it — `normalWorld`,
        // the tangent frame, the TBN matrix — has to be cached separately too.
        override_node(|o| &o.normal_view).map(|n| n.key()),
    )
}

/// The material's normal node for the current build, or `None` inside a
/// sub-build layer, which runs on the geometric normal.
fn normal_value() -> Option<NodeRef> {
    let layer = current_context(|cx| cx.sub_build);
    if layer.is_some() {
        None
    } else {
        current_context(|cx| cx.setup_normal.clone())
    }
}

/// `normalView` — the surface normal in view space, honouring any override
/// installed by [`OverrideNodes::normal_view`].
pub fn normal_view() -> NodeRef {
    // `Node.getShared()`'s override branch: the replacement is returned *as it
    // is*, with no `toVar` of its own, which is why three's deferred resolve
    // shader inlines `nodeVar4.xyz` at every use instead of declaring a
    // `normalView` var.
    if let Some(node) = override_node(|o| &o.normal_view) {
        return node;
    }
    if current_context(|cx| !cx.in_material && cx.sub_build.is_none()) {
        thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
        return CELL.with(|c| c.get(|| custom(NormalViewFn)));
    }
    normal_view_in_material()
}

/// The `Fn` behind a [`normal_view`] made before the material it goes into:
/// three reads `builder.material.side` and `.flatShading` when it builds the
/// node, so this does too. One graph then has the right normal in both draws
/// of a double-sided transmissive material and in their shadow passes. The
/// material's `normalNode` is not reached from here (`docs/nodes.md` §68.9).
struct NormalViewFn;

impl CustomNode for NormalViewFn {
    fn type_name(&self) -> &'static str {
        "NormalViewFn"
    }
    fn node_type(&self) -> Type {
        Type::Vec3
    }
    // An inlined `Fn()` call, as `positionView`'s is.
    fn is_cacheable(&self) -> bool {
        false
    }
    fn setup(&self, _builder: &crate::nodes::NodeBuilder) -> NodeRef {
        normal_view_in_material()
    }
}

/// [`normal_view`] for the material in scope.
fn normal_view_in_material() -> NodeRef {
    let key = normal_key();
    let flat = current_context(|cx| cx.flat_shading);
    if let Some(node) = NORMAL_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    // Inside the `NORMAL` layer the value is the geometric normal, and
    // `negateOnBackSide()` applies unless the material is flat shaded.
    let node = to_var(
        Some("normalView"),
        match normal_value() {
            Some(value) => value,
            None if flat => normal_view_geometry(),
            None => negate_on_back_side(normal_view_geometry()),
        },
    );
    NORMAL_VIEW.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `tangentView` / `bitangentView` for a geometry with no `tangent` attribute:
/// the derivative frame of `TangentUtils.js`, both `.once( [ 'NORMAL',
/// 'VERTEX' ] )` so they take the layer prefix. They are returned as a pair
/// because `tangentViewFrame` and `bitangentViewFrame` share the `scale` temp.
fn tangent_frame() -> (NodeRef, NodeRef) {
    let key = normal_key();
    if let Some(pair) = TANGENT_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return pair;
    }
    // `builder.subBuildFn === 'VERTEX' || builder.geometry.hasAttribute(
    // 'tangent' )`: the vertex layer always takes the attribute, which reads
    // as zero on a geometry that has none.
    if current_context(|cx| cx.has_tangent || cx.sub_build == Some("VERTEX")) {
        let pair = tangent_attribute_frame();
        TANGENT_VIEW.with(|m| m.borrow_mut().insert(key, pair.clone()));
        return pair;
    }
    // `q1perp = dFdy( positionView ).cross( N )`, `q0perp = N.cross( dFdx(
    // positionView ) )`, with `dFdy` carrying the `- dpdy` sign flip.
    let n = normal_view();
    let q1perp = cross(dpdy(position_view()), n.clone());
    let q0perp = cross(n, dpdx(position_view()));
    let st0 = dpdx(uv());
    let st1 = dpdy(uv());

    let t = q1perp
        .clone()
        .mul(st0.clone().x())
        .add(q0perp.clone().mul(st1.clone().x()));
    let b = q1perp.mul(st0.y()).add(q0perp.mul(st1.y()));
    let det = max(t.clone().dot(t.clone()), b.clone().dot(b.clone()));
    // `det.equal( 0 ).select( 0, det.inverseSqrt() )`, which three.js lowers to
    // an if/else over a shared temp — `Node::Select`'s exact shape.
    let scale = det
        .clone()
        .equal(float(0.0))
        .select(float(0.0), inverse_sqrt(det));

    // `tangentView` / `bitangentView` go through `negateOnBackSide()` too,
    // unless the material is flat shaded.
    let flat = current_context(|cx| cx.flat_shading);
    let frame = |name, value| {
        if flat {
            value
        } else {
            let _ = name;
            negate_on_back_side(value)
        }
    };
    let pair = (
        to_var(
            Some("tangentView"),
            frame(
                "tangentView",
                to_var_untagged("tangentViewFrame", t.mul(scale.clone())),
            ),
        ),
        to_var(
            Some("bitangentView"),
            frame(
                "bitangentView",
                to_var_untagged("bitangentViewFrame", b.mul(scale)),
            ),
        ),
    );
    TANGENT_VIEW.with(|m| m.borrow_mut().insert(key, pair.clone()));
    pair
}

/// `tangentView` / `bitangentView` for a geometry that *has* a `tangent`
/// attribute — `Tangent.js` and `Bitangent.js`' first branch:
///
/// ```text
/// tangentView   = normalize( varying( modelViewMatrix * vec4( tangentLocal, 0 ) ).xyz )
/// bitangentView = normalize( cross( normalView, tangentView ) * tangentGeometry.w )
/// ```
///
/// The bitangent's cross product is hoisted into a varying — and so computed
/// per vertex — only inside the `NORMAL` sub-build, which is
/// `getBitangent()`'s `builder.subBuildFn === 'NORMAL'` test. That is why the
/// dump has one `v_tangentView` shared by both layers but a separate
/// `NORMAL_v_bitangentView`: in the main layer the cross is a fragment
/// expression over the *mapped* normal, in the `NORMAL` layer it is a vertex
/// expression over the geometric one.
fn tangent_attribute_frame() -> (NodeRef, NodeRef) {
    let tangent_geometry = tangent_geometry();
    let tangent_local = tangent_local();

    let flat = current_context(|cx| cx.flat_shading);
    let front_side = |value: NodeRef| {
        if flat {
            value
        } else {
            negate_on_back_side(value)
        }
    };

    // One varying for both layers: three creates it in the shared `VERTEX`
    // sub-build, so the `NORMAL` layer reads the same `v_tangentView` rather
    // than declaring a prefixed one of its own. Filled outside any layer, as
    // an `accessor!` is. Nothing in it takes a prefix today (a varying's name
    // never does, and `modelViewMatrix` is an `accessor!`), so this only keeps
    // a future var inside from inheriting the first caller's layer.
    thread_local! { static TANGENT_VARYING: Lazy<NodeRef> = const { Lazy::new() }; }
    let tangent = TANGENT_VARYING
        .with(|c| {
            c.get(|| {
                outside_sub_build(|| {
                    to_varying(
                        Some("v_tangentView"),
                        model_view_matrix()
                            .mul(vec4_join(vec![tangent_local, float(0.0)]))
                            .xyz(),
                    )
                })
            })
        })
        .normalize();
    let tangent_view = to_var(Some("tangentView"), front_side(tangent));

    // `getBitangent( normalView.cross( tangentView ), 'v_bitangentView' )`.
    let cross_normal_tangent = cross(normal_view(), tangent_view.clone()).mul(tangent_geometry.w());
    let in_normal_layer = current_context(|cx| cx.sub_build) == Some("NORMAL");
    let bitangent = if in_normal_layer && !flat {
        // The varying's name goes through `getSubBuildProperty()` here because
        // the node carries the layer; `v_tangentView` above does not, because
        // it is created in the shared `VERTEX` layer first.
        to_varying(Some("NORMAL_v_bitangentView"), cross_normal_tangent)
    } else {
        cross_normal_tangent
    }
    .normalize();
    let bitangent_view = to_var(Some("bitangentView"), front_side(bitangent));

    (tangent_view, bitangent_view)
}

/// `tangentView`.
pub fn tangent_view() -> NodeRef {
    tangent_frame().0
}

/// `bitangentView`.
pub fn bitangent_view() -> NodeRef {
    tangent_frame().1
}

accessor!(
    /// `tangentGeometry` — `attribute( 'tangent', 'vec4' )`: the geometry's
    /// tangent, its handedness in `w`.
    tangent_geometry,
    attribute("tangent", Type::Vec4)
);
accessor!(
    /// `tangentLocal` — `tangentGeometry.xyz.toVar( 'tangentLocal' )`.
    tangent_local,
    to_var(Some("tangentLocal"), tangent_geometry().xyz())
);

/// One node per [`normal_key`]: the stand-in for three's per-build
/// `nodeData` that every accessor reading `normalView`, the sub-build layer or
/// the material's shading flags needs, so a second material in the process
/// does not inherit the first one's node.
fn keyed_by_normal(
    cell: &'static std::thread::LocalKey<RefCell<HashMap<NormalViewKey, NodeRef>>>,
    build: impl FnOnce() -> NodeRef,
) -> NodeRef {
    let key = normal_key();
    if let Some(node) = cell.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = build();
    cell.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `tangentWorld` — `tangentView.transformDirection( cameraWorldMatrix )
/// .toVarying( 'v_tangentWorld' ).normalize().toVar( 'tangentWorld' )`.
///
/// The varying's value is built in the `VERTEX` sub-build, as three builds a
/// varying's node, so its `tangentView` is the tangent attribute's
/// (`VERTEX_tangentView`) whether or not the geometry has one — which is what
/// three's dump shows, a zero tangent included.
pub fn tangent_world() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        let world = in_sub_build("VERTEX", || {
            transform_direction(camera_world_matrix(), tangent_view())
        });
        to_var(
            Some("tangentWorld"),
            to_varying(Some("v_tangentWorld"), world).normalize(),
        )
    })
}

/// `Bitangent.js`' `getBitangent( crossNormalTangent, varyingName )`:
/// `crossNormalTangent.mul( tangentGeometry.w ).xyz`, hoisted into a varying
/// only inside the `NORMAL` sub-build of a smooth-shaded material — three
/// names it through `getSubBuildProperty()`, hence the prefixed name.
///
/// **Divergence:** three's `getBitangent` is `.once( [ 'NORMAL' ] )`, a cache
/// that ignores its arguments, so whichever of `bitangentGeometry`,
/// `bitangentLocal` and `bitangentWorld` a material builds first lends its
/// cross product to the other two. Each one here keeps its own.
fn get_bitangent(cross_normal_tangent: NodeRef, varying_in_normal_layer: &'static str) -> NodeRef {
    let bitangent = cross_normal_tangent.mul(tangent_geometry().w());
    let in_normal_layer = current_context(|cx| cx.sub_build) == Some("NORMAL");
    if in_normal_layer && !current_context(|cx| cx.flat_shading) {
        to_varying(Some(varying_in_normal_layer), bitangent)
    } else {
        bitangent
    }
}

/// `bitangentGeometry` — `getBitangent( normalGeometry.cross( tangentGeometry
/// ), 'v_bitangentGeometry' ).normalize().toVar( 'bitangentGeometry' )`.
pub fn bitangent_geometry() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentGeometry"),
            get_bitangent(
                cross(normal_geometry(), tangent_geometry().xyz()),
                "NORMAL_v_bitangentGeometry",
            )
            .normalize(),
        )
    })
}

/// `bitangentLocal` — `getBitangent( normalLocal.cross( tangentLocal ),
/// 'v_bitangentLocal' ).normalize().toVar( 'bitangentLocal' )`.
pub fn bitangent_local() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentLocal"),
            get_bitangent(
                cross(normal_local(), tangent_local()),
                "NORMAL_v_bitangentLocal",
            )
            .normalize(),
        )
    })
}

/// `bitangentWorld` — `getBitangent( normalWorld.cross( tangentWorld ),
/// 'v_bitangentWorld' ).normalize().toVar( 'bitangentWorld' )`.
pub fn bitangent_world() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentWorld"),
            get_bitangent(
                cross(normal_world(), tangent_world()),
                "NORMAL_v_bitangentWorld",
            )
            .normalize(),
        )
    })
}

/// `parallaxDirection` — `AccessorsUtils.js`' `positionViewDirection.mul(
/// TBNViewMatrix )`: the view direction in tangent space, unnormalised (three
/// leaves its `.normalize()` commented out).
pub fn parallax_direction() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || position_view_direction().mul(tbn_view_matrix()))
}

/// `parallaxUV( uv, scale )` — `uv.sub( parallaxDirection.mul( scale ) )`.
/// The difference is a `vec3`, as three's is: the `vec2` uv is widened to
/// meet the direction, so take `.xy()` for a texture coordinate.
pub fn parallax_uv(uv: impl Into<NodeRef>, scale: impl Into<NodeRef>) -> NodeRef {
    uv.into().sub(parallax_direction().mul(scale.into()))
}

/// Build [parallax_uv] with the same mapped view normal as the material.
/// Three resolves normalView at shader build time. A graph assembled before
/// material setup can supply that normal here for the derivative TBN frame.
pub fn parallax_uv_with_normal(
    uv: impl Into<NodeRef>,
    scale: impl Into<NodeRef>,
    normal: NodeRef,
) -> NodeRef {
    let _normal = push_context(|cx| cx.setup_normal = Some(normal));
    parallax_uv(uv, scale)
}

/// `normalWorld` — `normalView` rotated out of view space.
pub fn normal_world() -> NodeRef {
    let key = normal_key();
    if let Some(node) = NORMAL_WORLD.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("normalWorld"),
        vec4_join(vec![normal_view(), float(0.0)])
            .mul(camera_view_matrix())
            .xyz()
            .normalize(),
    );
    NORMAL_WORLD.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}
accessor!(
    /// `normalWorldGeometry`.
    normal_world_geometry,
    to_var(
        Some("normalWorldGeometry"),
        to_varying(
            Some("v_normalWorldGeometry"),
            vec4_join(vec![normal_view_geometry(), float(0.0)])
                .mul(camera_view_matrix())
                .xyz()
                .normalize()
        )
        .normalize()
    )
);
/// `modelViewProjection` — `builder.context.setupModelViewProjection()`.
pub fn model_view_projection() -> NodeRef {
    position_view_nodes().1
}
/// `reflectView` — `ReflectVector.js`' `positionViewDirection.negate()
/// .reflect( normalView )`: the view ray mirrored about the normal, in view
/// space.
pub fn reflect_view() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        reflect(position_view_direction().negate(), normal_view())
    })
}
/// `refractView` — `positionViewDirection.negate().refract( normalView,
/// materialRefractionRatio )`: the view ray bent by the material's
/// `refraction_ratio`, in view space.
pub fn refract_view() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        refract(
            position_view_direction().negate(),
            normal_view(),
            material_refraction_ratio(),
        )
    })
}
/// `reflectVector` — `reflectView.transformDirection( cameraWorldMatrix )
/// .toVar( 'reflectVector' )`, in world space. Keyed on the normal like
/// [`reflect_view`], which it reads.
pub fn reflect_vector() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("reflectVector"),
            transform_direction(camera_world_matrix(), reflect_view()),
        )
    })
}
/// `refractVector` — `refractView.transformDirection( cameraWorldMatrix )
/// .toVar( 'refractVector' )`, in world space.
pub fn refract_vector() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("refractVector"),
            transform_direction(camera_world_matrix(), refract_view()),
        )
    })
}

// Properties the material setup assigns to explicitly.
/// `diffuseColor` — the `DiffuseColor` property, `NodeMaterial::setup_diffuse_color()`'s output.
pub fn diffuse_color() -> NodeRef {
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| c.get(|| property("DiffuseColor", Type::Vec4)))
}

macro_rules! prop {
    ($(#[$meta:meta])* pub(crate) $name:ident, $wgsl:literal, $ty:expr) => {
        $(#[$meta])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| property($wgsl, $ty)))
        }
    };
    ($(#[$meta:meta])* $name:ident, $wgsl:literal, $ty:expr) => {
        $(#[$meta])*
        pub fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| property($wgsl, $ty)))
        }
    };
}

prop!(
    /// `output` — the fragment output color property, `Output`.
    output_property,
    "Output",
    Type::Vec4
);
prop!(pub(crate) total_diffuse, "totalDiffuse", Type::Vec3);
prop!(pub(crate) total_specular, "totalSpecular", Type::Vec3);
prop!(pub(crate) outgoing_light, "outgoingLight", Type::Vec3);
prop!(
    /// `shininess` — `MeshPhongNodeMaterial`'s specular exponent property.
    shininess,
    "Shininess",
    Type::F32
);
prop!(
    /// `specularColor`.
    specular_color,
    "SpecularColor",
    Type::Vec3
);
prop!(
    /// `emissive` — the `EmissiveColor` property.
    emissive_color,
    "EmissiveColor",
    Type::Vec3
);
prop!(
    /// `pointWidth` — `PropertyNode.js`' `float` property `pointWidth`, a
    /// `var<private>` a graph assigns and reads; nothing in three writes it.
    point_width,
    "pointWidth",
    Type::F32
);
prop!(
    /// `dashSize` — `PropertyNode.js`' `float` property of that name. The two
    /// dashed line materials assign it from `materialLineDashSize` (or their
    /// `dashSizeNode`) and test the line distance against it.
    dash_size,
    "dashSize",
    Type::F32
);
prop!(
    /// `gapSize` — the gap's length, beside [`dash_size`].
    gap_size,
    "gapSize",
    Type::F32
);
/// `PropertyNode`'s `ambientOcclusion` — the **property** three names
/// `AmbientOcclusion`, which `NodeMaterial.setupAmbientOcclusion()` writes from
/// `materialAO` and the lighting model's own `ambientOcclusion` *var* then
/// multiplies itself by. The two are different names in the WGSL and different
/// things here; see [`ambient_occlusion`] for the var.
pub(crate) fn ambient_occlusion_property() -> NodeRef {
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| c.get(|| property("AmbientOcclusion", Type::F32)))
}

/// `LightingContextNode.getContext()`'s accumulators. These are **vars**, not
/// properties: three.js builds them as `vec3().toVar( 'directDiffuse' )` /
/// `float( 1 ).toVar( 'ambientOcclusion' )`, so each one's initialiser is
/// emitted where the flow first reads it rather than up front — which is why the
/// dumps interleave `directSpecular = vec3<f32>( 0.0, 0.0, 0.0 )` with the
/// light's own statements.
macro_rules! lighting_var {
    ($(#[$meta:meta])* pub(crate) $name:ident, $wgsl:literal, $init:expr) => {
        $(#[$meta])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| to_var_untagged($wgsl, $init)))
        }
    };
    ($(#[$meta:meta])* $name:ident, $wgsl:literal, $init:expr) => {
        $(#[$meta])*
        pub fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| to_var_untagged($wgsl, $init)))
        }
    };
}

lighting_var!(pub(crate) direct_diffuse, "directDiffuse", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) direct_specular, "directSpecular", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) indirect_diffuse, "indirectDiffuse", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) indirect_specular, "indirectSpecular", vec3(0.0, 0.0, 0.0));
lighting_var!(
    /// `LightingContextNode.getContext()`'s `irradiance` accumulator.
    irradiance,
    "irradiance",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    /// `LightingContextNode.getContext()`'s `ambientOcclusion` accumulator.
    ambient_occlusion,
    "ambientOcclusion",
    float(1.0)
);
// `radiance` is `vec3().toVar()` on the lighting context too: an ambient or
// hemisphere light adds to it, and an environment node.
lighting_var!(
    /// `LightingContextNode.getContext()`'s `radiance` accumulator.
    radiance,
    "radiance",
    vec3(0.0, 0.0, 0.0)
);

lighting_var!(
    /// `builder.context.lightProbeIrradiance`, `vec3().toVar(
    /// 'lightProbeIrradiance' )`: what the `LightProbeGridNode`s of a material
    /// settle on, added to `irradiance` once after them all.
    pub(crate) light_probe_irradiance,
    "lightProbeIrradiance",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    /// `builder.context.lightProbePriority`, `INFINITY.negate().toVar(
    /// 'lightProbePriority' )`. `INFINITY` is `float( 1e6 )`.
    pub(crate) light_probe_priority,
    "lightProbePriority",
    float(1e6).negate()
);

// `PhysicalLightingModel`'s properties.
prop!(
    /// `metalness` — the `Metalness` property.
    metalness,
    "Metalness",
    Type::F32
);
prop!(
    /// `roughness` — the `Roughness` property.
    roughness,
    "Roughness",
    Type::F32
);
prop!(
    /// `specularColorBlended`.
    specular_color_blended,
    "SpecularColorBlended",
    Type::Vec3
);
prop!(
    /// `specularF90`.
    specular_f90,
    "SpecularF90",
    Type::F32
);
// `MeshPhysicalNodeMaterial.setupSpecular()`'s `ior` property.
prop!(
    /// `ior` — the `IOR` property.
    ior,
    "IOR",
    Type::F32
);
prop!(
    /// `diffuseContribution`.
    diffuse_contribution,
    "DiffuseContribution",
    Type::Vec3
);
// `MeshPhysicalNodeMaterial.setupVariants()`' sheen properties, and the two
// accumulators `PhysicalLightingModel.start()` declares for them. The
// accumulators are `vec3().toVar( 'sheenSpecularDirect' )` in three; they are
// written before anything reads them either way, so a property is the same
// WGSL.
prop!(
    /// `sheen` — the `Sheen` property.
    sheen,
    "Sheen",
    Type::Vec3
);
prop!(
    /// `sheenRoughness`.
    sheen_roughness,
    "SheenRoughness",
    Type::F32
);
prop!(pub(crate) sheen_specular_direct, "sheenSpecularDirect", Type::Vec3);
prop!(pub(crate) sheen_specular_indirect, "sheenSpecularIndirect", Type::Vec3);
// `MeshPhysicalNodeMaterial.setupVariants()`' diffuse-roughness property.
prop!(
    /// `diffuseRoughness`.
    diffuse_roughness,
    "DiffuseRoughness",
    Type::F32
);
// `MeshPhysicalNodeMaterial.setupVariants()`' iridescence properties.
prop!(
    /// `iridescence` — the `Iridescence` property.
    iridescence,
    "Iridescence",
    Type::F32
);
prop!(
    /// `iridescenceIOR` — the `IridescenceIOR` property.
    iridescence_ior,
    "IridescenceIOR",
    Type::F32
);
prop!(
    /// `iridescenceThickness` — the `IridescenceThickness` property, in
    /// nanometres.
    iridescence_thickness,
    "IridescenceThickness",
    Type::F32
);

// `MeshPhysicalNodeMaterial.setupVariants()`' anisotropy and clearcoat
// properties.
prop!(
    /// `anisotropy` — the `Anisotropy` property.
    anisotropy,
    "Anisotropy",
    Type::F32
);
prop!(
    /// `alphaT`.
    alpha_t,
    "AlphaT",
    Type::F32
);
prop!(
    /// `anisotropyT`.
    anisotropy_t,
    "AnisotropyT",
    Type::Vec3
);
prop!(
    /// `anisotropyB`.
    anisotropy_b,
    "AnisotropyB",
    Type::Vec3
);
prop!(
    /// `clearcoat` — the `Clearcoat` property.
    clearcoat,
    "Clearcoat",
    Type::F32
);
prop!(
    /// `clearcoatRoughness`.
    clearcoat_roughness,
    "ClearcoatRoughness",
    Type::F32
);

prop!(
    /// `retroreflectivity` — the `Retroreflectivity` property.
    retroreflectivity,
    "Retroreflectivity",
    Type::F32
);

prop!(
    /// `dispersion` — the `Dispersion` property.
    dispersion,
    "Dispersion",
    Type::F32
);

// ... and its transmission ones.
prop!(
    /// `transmission` — the `Transmission` property.
    transmission,
    "Transmission",
    Type::F32
);
prop!(
    /// `thickness` — the `Thickness` property.
    thickness,
    "Thickness",
    Type::F32
);
prop!(
    /// `attenuationDistance`.
    attenuation_distance,
    "AttenuationDistance",
    Type::F32
);
prop!(
    /// `attenuationColor`.
    attenuation_color,
    "AttenuationColor",
    Type::Vec3
);

// `PhysicalLightingModel.start()`'s clearcoat accumulators — vars, like the
// lighting context's, so their zeros land at the first read.
lighting_var!(pub(crate) clearcoat_radiance, "clearcoatRadiance", vec3(0.0, 0.0, 0.0));
lighting_var!(
    pub(crate) clearcoat_specular_direct,
    "clearcoatSpecularDirect",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    pub(crate) clearcoat_specular_indirect,
    "clearcoatSpecularIndirect",
    vec3(0.0, 0.0, 0.0)
);

thread_local! {
    /// `clearcoatNormalView`'s node per `setupClearcoatNormal` value, the
    /// clearcoat twin of `NORMAL_VIEW`.
    static CLEARCOAT_NORMAL_VIEW: RefCell<HashMap<Option<usize>, NodeRef>> =
        RefCell::new(HashMap::new());
}

/// Install the material's clearcoat normal node for the duration of `f` —
/// `MeshPhysicalNodeMaterial.setup()`'s `builder.context.setupClearcoatNormal`.
pub(crate) fn with_clearcoat_normal<R>(normal: Option<NodeRef>, f: impl FnOnce() -> R) -> R {
    let _clearcoat = push_context(|cx| cx.setup_clearcoat_normal = normal);
    f()
}

/// `clearcoatNormalView` — `Normal.js`' var, whose value is the material's
/// clearcoat normal map through the `NORMAL` sub-build, or — when the material
/// has none — `MaterialNode.CLEARCOAT_NORMAL`'s `normalView` *as read inside
/// that sub-build*: the geometric normal, `NORMAL_normalView`, not the
/// material's normal-mapped one. A coat with no map of its own is smooth over
/// a bumpy base, which is the whole look of `webgpu_clearcoat`'s carbon fibre
/// and car paint.
pub fn clearcoat_normal_view() -> NodeRef {
    let value = current_context(|cx| cx.setup_clearcoat_normal.clone());
    let key = value.as_ref().map(|v| v.key());
    if let Some(node) = CLEARCOAT_NORMAL_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("clearcoatNormalView"),
        value.unwrap_or_else(|| in_sub_build("NORMAL", normal_view)),
    );
    CLEARCOAT_NORMAL_VIEW.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `AccessorsUtils.js`' `bentNormalView` — Filament's anisotropic bent normal,
/// the reflection normal an anisotropic surface uses for IBL radiance:
///
/// ```text
/// bentNormal = normalize( cross( cross( anisotropyB, V ), anisotropyB ) )
/// bentNormal = normalize( mix( bentNormal, normalView,
///                              pow4( 1 - anisotropy * ( 1 - roughness ) ) ) )
/// ```
pub fn bent_normal_view() -> NodeRef {
    let bent = cross(
        cross(anisotropy_b(), position_view_direction()),
        anisotropy_b(),
    )
    .normalize();
    // `anisotropy.mul( roughness.oneMinus() ).oneMinus().pow2().pow2()` — two
    // squarings, so the base is a var read twice and the square again.
    let base = to_var(None, anisotropy().mul(roughness().one_minus()).one_minus());
    let squared = to_var(None, base.clone().mul(base));
    mix(bent, normal_view(), squared.clone().mul(squared)).normalize()
}

// ---------------------------------------------------------------------------
// textures
// ---------------------------------------------------------------------------

pub(crate) fn texture_node(
    source: TextureSource,
    uv: NodeRef,
    mode: SampleMode,
    ty: Type,
) -> NodeRef {
    NodeRef::new(Node::Texture {
        texture: Rc::new(source),
        reference: None,
        uv,
        mode,
        ty,
    })
}

/// `textureMatrix( texture )` — the texture's uv transform as a `mat3`
/// uniform, for applying it to a coordinate of your own:
/// `texture_uv( map, texture_matrix( map ).mul( vec3( uv, 1 ) ).xy )`.
///
/// Since r188 a texture node only applies `texture.matrix` to the *default*
/// uv; this is what [`texture`] multiplies by. There is one uniform per
/// texture, so every tap that goes through the matrix shares one `mat3x3`
/// member (`BumpMapNode` samples its map three times), and it follows the
/// texture: `offset`, `repeat` and the rest are read at every draw.
pub fn texture_matrix(map: &Texture) -> NodeRef {
    texture_matrix_of(map, None)
}

/// `textureMatrix( textureNode )`: a node that does not merge has a matrix of
/// its own, as it has a binding of its own.
fn texture_matrix_of(map: &Texture, reference: Option<TextureReference>) -> NodeRef {
    type Key = (usize, Option<TextureReference>);
    thread_local! {
        static UV_MATRICES: RefCell<HashMap<Key, NodeRef>> = RefCell::new(HashMap::new());
    }
    UV_MATRICES.with(|matrices| {
        matrices
            .borrow_mut()
            .entry((map.id(), reference))
            .or_insert_with(|| {
                uniform(
                    UniformSource::Live(crate::nodes::node::LiveValue::new(map.matrix_reader())),
                    Type::Mat3,
                    UniformGroup::Object,
                    None,
                )
            })
            .clone()
    })
}

/// [`texture_matrix`] of a depth texture. The port's `DepthTexture` has no
/// uv transform, so the matrix is always the identity; three still declares
/// and multiplies by it.
fn depth_texture_matrix(map: &DepthTexture) -> NodeRef {
    thread_local! {
        static UV_MATRICES: RefCell<HashMap<usize, NodeRef>> = RefCell::new(HashMap::new());
    }
    UV_MATRICES.with(|matrices| {
        matrices
            .borrow_mut()
            .entry(map.id())
            .or_insert_with(|| {
                uniform(
                    UniformSource::Value(
                        Matrix3::identity()
                            .to_padded_f32_array()
                            .iter()
                            .map(|&v| v as f64)
                            .collect(),
                    ),
                    Type::Mat3,
                    UniformGroup::Object,
                    None,
                )
            })
            .clone()
    })
}

/// `TextureNode.getTransformedUV( uvNode )` —
/// `textureMatrix( this ).mul( vec3( uvNode, 1 ) ).xy`.
fn transformed_uv(uv: NodeRef, matrix: NodeRef) -> NodeRef {
    matrix.mul(vec3_join(vec![uv, float(1.0)])).xy()
}

/// `TextureNode.getDefaultUV()` — `uv( texture.channel )`.
fn default_uv(map: &Texture) -> NodeRef {
    match map.channel() {
        0 => uv(),
        _ => uv1(),
    }
}

/// `texture( map )`.
///
/// `TextureNode.setup()` asks the builder context before it falls back to
/// the default uv: `builder.context.getUV( this )` replaces `uv()` (and the
/// map's uv matrix is still applied after it), and
/// `builder.context.getTextureLevel( this )` gives the tap a level, which
/// makes a filtered `textureSample` a `textureSampleLevel`. Both keys are
/// read from the context in force when the tap is made — a material's
/// [`context_node`](crate::materials::MeshBasicNodeMaterial::context_node)
/// during its setup, or a [`context`] around an inline body. An unfilterable
/// map keeps its `textureLoad`, which already reads level 0.
pub fn texture(map: &Texture) -> NodeRef {
    texture_reference(map, None)
}

/// `uniformTexture( map )` — [`texture`] with a binding of its own, never
/// shared with another node that reads the same map (`mergeable = false`).
/// Every call is a new node.
pub fn uniform_texture(map: &Texture) -> NodeRef {
    thread_local! {
        static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    let id = NEXT.with(|next| next.replace(next.get() + 1));
    texture_reference(map, Some(TextureReference::Uniform(id)))
}

/// `materialReference( property, 'texture' )` — the map in one of a
/// material's texture slots. `MaterialNode` keeps one node per property, so
/// every read of a slot shares a binding and no two slots do, even with the
/// same image in both.
pub(crate) fn material_texture(property: &'static str, map: &Texture) -> NodeRef {
    texture_reference(map, Some(TextureReference::Material(property)))
}

fn texture_reference(map: &Texture, reference: Option<TextureReference>) -> NodeRef {
    let (get_uv, level) = current_context(|cx| {
        (
            cx.extra.get("getUV").cloned(),
            cx.extra.get("getTextureLevel").cloned(),
        )
    });
    let uv = get_uv.unwrap_or_else(|| default_uv(map));
    let mode = match (sample_mode_for(map), level) {
        (SampleMode::Sample, Some(level)) => SampleMode::Level(level),
        (mode, _) => mode,
    };
    texture_reference_uv(map, reference, uv, mode)
}

/// A texture node without a uv of its own, at the coordinate `getUV` gave it:
/// the map's matrix applies.
fn texture_reference_uv(
    map: &Texture,
    reference: Option<TextureReference>,
    uv: NodeRef,
    mode: SampleMode,
) -> NodeRef {
    NodeRef::new(Node::Texture {
        texture: Rc::new(TextureSource::Texture2D(map.clone())),
        reference,
        uv: transformed_uv(uv, texture_matrix_of(map, reference)),
        mode,
        ty: texture_type_for(map),
    })
}

/// `texture( map ).context( { getUV: () => coord } )` — the map read at a
/// coordinate the *context* supplies. `TextureNode.setup()` takes `getUV()`'s
/// node in place of the default `uv()` and, the node having no uv of its
/// own, still applies `getTransformedUV()`. So unlike [`texture_uv`] the tap
/// goes through [`texture_matrix`], as [`texture`]'s does.
/// `ToonLightingModel`'s gradient lookup is the caller.
pub fn texture_with_uv(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_reference_uv(map, None, coord, sample_mode_for(map))
}

/// `materialReference( property, 'texture' ).context( { getUV: () => coord } )`
/// — a [`material_texture`] at a coordinate the context supplies, still
/// through the texture's own matrix (see [`texture_with_uv`]).
pub(crate) fn material_texture_with_uv(
    property: &'static str,
    map: &Texture,
    coord: NodeRef,
) -> NodeRef {
    texture_reference_uv(
        map,
        Some(TextureReference::Material(property)),
        coord,
        sample_mode_for(map),
    )
}

/// `materialReference( property, 'texture' ).context( { getUV: () => coord,
/// getTextureLevel: () => level } )` — a [`material_texture`] at a coordinate
/// and a mip level the context supplies, for a tap that may sit in
/// non-uniform control flow. An unfilterable map stays a `textureLoad`, which
/// reads level 0.
pub(crate) fn material_texture_with_uv_level(
    property: &'static str,
    map: &Texture,
    coord: NodeRef,
    level: NodeRef,
) -> NodeRef {
    texture_reference_uv(
        map,
        Some(TextureReference::Material(property)),
        coord,
        sample_mode_at_level(map, level),
    )
}

/// `texture3D( texture, null, level )` — `Texture3DNode` with a level, which
/// is how both volume pages read their volume: `textureSampleLevel` at a
/// fixed level, never the implicit-derivative `textureSample` a raymarch loop
/// could not use. The node is a handle for `.sample()` and `.normal()`, the
/// two things a raymarcher calls on it.
///
/// [`texture_3d_sampled`] is `texture3D( texture )`, with no level: the
/// colour lookup of `Lut3DNode`, a plain `textureSample`.
#[derive(Clone, Debug)]
pub struct Texture3DNode {
    source: Rc<TextureSource>,
    level: Option<NodeRef>,
}

/// `texture3D( texture, null, level )`.
pub fn texture_3d(texture: &crate::textures::Data3DTexture, level: NodeRef) -> Texture3DNode {
    Texture3DNode {
        source: Rc::new(TextureSource::Texture3D(texture.clone())),
        level: Some(level),
    }
}

/// `texture3D( texture )` — no level, so `.sample( uvw )` is
/// `textureSample`, with the implicit derivatives only a fragment stage has.
/// `webgpu_postprocessing_3dlut` reads its lookup table through one.
pub fn texture_3d_sampled(texture: &crate::textures::Data3DTexture) -> Texture3DNode {
    Texture3DNode {
        source: Rc::new(TextureSource::Texture3D(texture.clone())),
        level: None,
    }
}

impl Texture3DNode {
    /// `textureSampleLevel` at the node's level, or `textureSample` without
    /// one.
    fn mode(&self) -> SampleMode {
        match &self.level {
            Some(level) => SampleMode::Level(level.clone()),
            None => SampleMode::Sample,
        }
    }

    /// `node.sample( uv )` — the `vec4` texel at `uv` in `[ 0, 1 ]³`.
    pub fn sample(&self, uv: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            reference: None,
            uv: uv.into(),
            mode: self.mode(),
            ty: Type::Vec4,
        })
    }

    /// `node.sample( uv ).level( level )` — an explicit mip level, whatever
    /// the node's own is.
    pub fn sample_level(&self, uv: impl Into<NodeRef>, level: NodeRef) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            reference: None,
            uv: uv.into(),
            mode: SampleMode::Level(level),
            ty: Type::Vec4,
        })
    }

    /// `node.sample( uv ).r`. Three builds the texture node itself as a
    /// `float` when only `.r` is read, so its var is an `f32` holding
    /// `textureSampleLevel( … ).x` rather than a `vec4` swizzled afterwards;
    /// this is the node that reproduces that.
    pub fn sample_r(&self, uv: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            reference: None,
            uv: uv.into(),
            mode: self.mode(),
            ty: Type::F32,
        })
    }

    /// `Texture3DNode.normal( uv )` — the volume's gradient at `uv` by central
    /// differences of `.r`, 0.01 apart, and the inward axis on the six faces
    /// of the unit cube. The `If().ElseIf()…Else()` chain nests exactly as
    /// three's does. The six taps read level 0 whatever the node's own level:
    /// they sit in non-uniform control flow, where an implicit derivative is
    /// invalid.
    pub fn normal(&self, uv: NodeRef) -> NodeRef {
        let epsilon = 0.0001;
        let ret = to_var(None, vec3(0.0, 0.0, 0.0));
        let step = 0.01;
        let tap = |offset: NodeRef| {
            NodeRef::new(Node::Texture {
                texture: self.source.clone(),
                reference: None,
                uv: uv.add(offset),
                mode: SampleMode::Level(float(0.0)),
                ty: Type::F32,
            })
        };
        let x = tap(vec3(-step, 0.0, 0.0)).sub(tap(vec3(step, 0.0, 0.0)));
        let y = tap(vec3(0.0, -step, 0.0)).sub(tap(vec3(0.0, step, 0.0)));
        let z = tap(vec3(0.0, 0.0, -step)).sub(tap(vec3(0.0, 0.0, step)));
        let arms = [
            (uv.x().less_than(epsilon), vec3(1.0, 0.0, 0.0)),
            (uv.y().less_than(epsilon), vec3(0.0, 1.0, 0.0)),
            (uv.z().less_than(epsilon), vec3(0.0, 0.0, 1.0)),
            (uv.x().greater_than(1.0 - epsilon), vec3(-1.0, 0.0, 0.0)),
            (uv.y().greater_than(1.0 - epsilon), vec3(0.0, -1.0, 0.0)),
            (uv.z().greater_than(1.0 - epsilon), vec3(0.0, 0.0, -1.0)),
        ];
        let mut chain = vec![ret.assign(vec3_join(vec![x, y, z]))];
        for (cond, axis) in arms.into_iter().rev() {
            chain = vec![if_else(cond, vec![ret.assign(axis)], chain)];
        }
        let mut statements = vec![ret.clone()];
        statements.extend(chain);
        block(statements, ret.normalize())
    }
}

/// `storageTexture( texture )` — a `StorageTextureNode`, write-only until
/// [`set_access`](Self::set_access) says otherwise. It is the handle
/// [`texture_store`] writes through and [`load`](Self::load) reads through;
/// sampling the same texture in a material is `texture( texture )`, a
/// different binding.
#[derive(Clone, Debug)]
pub struct StorageTextureNode {
    source: Rc<TextureSource>,
}

/// `storageTexture( StorageTexture )`.
pub fn storage_texture(texture: &Texture) -> StorageTextureNode {
    assert!(
        texture.is_storage(),
        "three-rs: storageTexture() needs a Texture::storage()"
    );
    StorageTextureNode {
        source: Rc::new(TextureSource::Storage(
            texture.clone(),
            crate::nodes::node::StorageAccess::WriteOnly,
        )),
    }
}

/// `storageTexture3D( Storage3DTexture )`
/// (`src/nodes/accessors/StorageTexture3DNode.js:100`), the one-argument form;
/// the coordinate and value are [`texture_store`]'s, as for
/// [`storage_texture`].
pub fn storage_texture_3d(texture: &crate::textures::Data3DTexture) -> StorageTextureNode {
    assert!(
        texture.is_storage(),
        "three-rs: storageTexture() needs a Data3DTexture::storage()"
    );
    StorageTextureNode {
        source: Rc::new(TextureSource::Storage3D(
            texture.clone(),
            crate::nodes::node::StorageAccess::WriteOnly,
            0,
        )),
    }
}

impl StorageTextureNode {
    /// `.setAccess( NodeAccess.* )`.
    pub fn set_access(self, access: crate::nodes::node::StorageAccess) -> Self {
        let source = match &*self.source {
            TextureSource::Storage(t, _) => TextureSource::Storage(t.clone(), access),
            TextureSource::Storage3D(t, _, level) => {
                TextureSource::Storage3D(t.clone(), access, *level)
            }
            _ => unreachable!("three-rs: a StorageTextureNode holds a storage source"),
        };
        Self {
            source: Rc::new(source),
        }
    }

    /// `.setMipLevel( level )` — the level the binding views, of a
    /// [`Data3DTexture`](crate::textures::Data3DTexture) that
    /// [has a chain](crate::textures::Data3DTexture::set_generate_mipmaps).
    ///
    /// Each access and level is a binding of its own, so one kernel can load
    /// level `n - 1` while it stores level `n`. Three shares one binding per
    /// texture unless the node overrides `getUniformHash()`, as `VXGIVolume`'s
    /// `MipStorageTexture3DNode` does; that override is what this is.
    ///
    /// # Panics
    ///
    /// For a 2-D storage texture (no page binds a level of one), or past the
    /// end of the chain.
    pub fn set_mip_level(self, level: u32) -> Self {
        let TextureSource::Storage3D(texture, access, _) = &*self.source else {
            panic!("three-rs: set_mip_level() is ported for a 3-D storage texture");
        };
        assert!(
            level < texture.mip_level_count(),
            "three-rs: mip level {level} of a storage texture with {}",
            texture.mip_level_count()
        );
        Self {
            source: Rc::new(TextureSource::Storage3D(texture.clone(), *access, level)),
        }
    }

    /// `.size()` — `textureDimensions( t )`, a `vec2<u32>`: the size of the
    /// texture as this binding sees it, read when the kernel runs.
    ///
    /// # Panics
    ///
    /// For a 3-D storage texture, whose size is a `vec3<u32>` that nothing
    /// reads yet.
    pub fn size(&self) -> NodeRef {
        assert!(
            matches!(&*self.source, TextureSource::Storage(..)),
            "three-rs: size() is ported for a 2-D storage texture"
        );
        texture_size((*self.source).clone(), int(0))
    }

    /// `.load( coord )` — `textureLoad( t, coord )`, the texel at an integer
    /// coordinate, with no level (`generateStorageTextureLoad()`).
    pub fn load(&self, coord: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            reference: None,
            uv: coord.into(),
            mode: SampleMode::StorageLoad,
            ty: Type::Vec4,
        })
    }
}

/// `textureStore( storageTexture, coord, value )` — a statement. `coord` is a
/// `uvec2` (a `uvec3` for a 3D texture) or anything that converts to one;
/// `value` is widened to a `vec4`.
pub fn texture_store(
    texture: &StorageTextureNode,
    coord: impl Into<NodeRef>,
    value: impl Into<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::TextureStore {
        texture: texture.source.clone(),
        coord: coord.into(),
        value: value.into(),
    })
}

/// `NodeUtils.getTextureType( texture )`'s component count: an `RGFormat`
/// map (the DFG LUT, VSM's moment targets) is a `vec2` node, so the builder
/// caches `textureSample( … ).xy` in a `vec2<f32>` var rather than keeping
/// the whole `vec4`; a `RedFormat` map (`DepthOfFieldNode`'s CoC targets, a
/// toon gradient ramp) is a `float` node read as `textureSample( … ).x`.
///
/// A [`Texture`] carries only its wgpu format, not three's `format` / `type`
/// pair, so the decision is made from the wgpu format with three's mapping
/// spelled out: a depth format is `float` (`isDepthTexture`,
/// `DepthFormat`, `DepthStencilFormat`); every block-compressed format is
/// `vec4`, because three names them by their own compressed formats
/// (`RED_RGTC1_Format`, `R11_EAC_Format`, …) and never `RedFormat` /
/// `RGFormat`, even though BC4 / BC5 / EAC are one- or two-channel in wgpu;
/// and an integer format takes three's `uint` / `int` component type
/// (`UnsignedIntType` / `IntType`).
pub(crate) fn texture_type_for(map: &Texture) -> Type {
    texture_type_for_format(map.format())
}

fn texture_type_for_format(format: wgpu::TextureFormat) -> Type {
    use wgpu::TextureSampleType as S;
    if format.has_depth_aspect() {
        return Type::F32;
    }
    if format.is_compressed() {
        return Type::Vec4;
    }
    let component = match format.sample_type(None, None) {
        Some(S::Uint) => Type::U32,
        Some(S::Sint) => Type::I32,
        _ => Type::F32,
    };
    let length = match format.components() {
        1 => 1,
        2 => 2,
        _ => 4,
    };
    Type::vector_of(component, length)
}

/// `WGSLNodeBuilder.generateTextureSample`'s choice for a colour texture:
/// an unfilterable map ([`Texture::is_unfilterable`]) is bound with no
/// sampler and read with `textureLoad`; everything else is `textureSample`.
/// Every 2D-map entry point goes through this, because the sampler binding
/// the builder declares is decided by the same predicate and a
/// `textureSample` against a sampler that was never declared is a shader
/// compile error, not wrong pixels.
fn sample_mode_for(map: &Texture) -> SampleMode {
    if map.is_unfilterable() {
        SampleMode::Load
    } else {
        SampleMode::Sample
    }
}

/// [`sample_mode_for`] with an explicit mip level for a sampled map.
fn sample_mode_at_level(map: &Texture, level: NodeRef) -> SampleMode {
    if map.is_unfilterable() {
        SampleMode::Load
    } else {
        SampleMode::Level(level)
    }
}

/// `triplanarTexture( textureX, textureY, textureZ, scale )` —
/// `TriplanarTextures.js`. Three axis-aligned taps of the map, blended by the
/// normal: `bf = normalize( abs( normalLocal ) )`, renormalised so its
/// components sum to one, then `texture( x, position.yz * scale ) * bf.x + …`.
///
/// The `Fn()` has no layout, so three inlines it; this is a plain Rust
/// function for the same reason. The taps go through [`texture_uv`], not
/// [`texture`]: three calls `texture( value, tx )` with an explicit uv, and
/// `TextureNode.setupUV()` only applies the map's uv matrix to the *default*
/// uv, so no texture-matrix uniform appears.
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three takes texture *nodes*
/// and reads `.value` back off them to rebuild a tap per axis. A `NodeRef` is
/// an opaque `Rc<Node>` here with no way back to the `Texture`, so the port
/// takes the maps themselves. `None` for y or z means "sample x", exactly as
/// three's `null` does.
pub fn triplanar_texture(
    map_x: &Texture,
    map_y: Option<&Texture>,
    map_z: Option<&Texture>,
    scale: NodeRef,
) -> NodeRef {
    triplanar_textures(map_x, map_y, map_z, scale, position_local(), normal_local())
}

/// Port of `BumpMapNode` — `bumpMap( texture( bumpMap ).r, materialBumpScale )`.
///
/// `dHdxy_fwd` takes three taps of the height map (at `uv`, `uv + dFdx( uv )`
/// and `uv + dFdy( uv )`, each through the map's own uv matrix) and
/// `perturbNormalArb` rebuilds the normal from them in the screen-space frame
/// of `positionView`, flipping with `faceDirection` on a back face.
///
/// Built inside the `NORMAL` sub-build layer, the way `NodeMaterial.setup()`
/// wraps `setupNormal()`: that is what makes the normal it reads the geometric
/// one (`NORMAL_normalView`) instead of recursing into this node.
pub fn bump_map(map: &Texture, scale: NodeRef) -> NodeRef {
    bump_map_with(|texture| texture(map).x(), scale)
}

/// `bumpMap( textureNode, scaleNode )` for a height that is any expression of
/// texture taps, not just one map's `.r`: `webgpu_tsl_earth`'s
/// `bumpMap( max( texture( map ).r, cloudsStrength ) )`.
///
/// `dHdxy_fwd` samples its `textureNode` three times under a
/// `context( { getUV: … , forceUVContext: true } )` that moves every texture
/// tap inside it to `uv`, `uv + dFdx( uv )` and `uv + dFdy( uv )`. The port's
/// graph has no such context, so `height` is called once per tap with a
/// stand-in for `texture( map )` that samples at that tap's uv, through the
/// map's uv matrix as three's `setupUV()` does after `getUV`. Anything the
/// closure captures instead, such as a tap at an explicit `uv()`, is shared
/// by all three, which is what three's dump shows for `cloudsStrength`: the
/// same `nodeConst` in all three `max()`es.
pub fn bump_map_with(
    height: impl Fn(&dyn Fn(&Texture) -> NodeRef) -> NodeRef,
    scale: NodeRef,
) -> NodeRef {
    in_sub_build("NORMAL", || {
        bump_map_unlayered(height, scale, normal_view(), None)
    })
}

/// `bumpMap( textureNode, scaleNode, normalNode )` — [`bump_map_with`]
/// perturbing `normal`, a view-space normal, instead of `normalView`.
///
/// `normal` is called inside the `NORMAL` sub-build, so a `normal_view()` in
/// it is the geometric one.
pub fn bump_map_with_normal(
    height: impl Fn(&dyn Fn(&Texture) -> NodeRef) -> NodeRef,
    scale: NodeRef,
    normal: impl FnOnce() -> NodeRef,
) -> NodeRef {
    in_sub_build("NORMAL", || {
        bump_map_unlayered(height, scale, normal(), None)
    })
}

/// `MaterialNode.NORMAL` for a material with a `bumpMap`: [`bump_map`] of the
/// slot's own texture node.
pub(crate) fn material_bump_map(map: &Texture) -> NodeRef {
    in_sub_build("NORMAL", || {
        bump_map_unlayered(
            |texture| texture(map).x(),
            material_bump_scale(),
            normal_view(),
            Some(TextureReference::Material("bumpMap")),
        )
    })
}

/// [`bump_map_with`] outside the `NORMAL` layer — see
/// [`normal_map_scaled_unlayered`].
fn bump_map_unlayered(
    height: impl Fn(&dyn Fn(&Texture) -> NodeRef) -> NodeRef,
    scale: NodeRef,
    surf_norm: NodeRef,
    reference: Option<TextureReference>,
) -> NodeRef {
    let tap = |coord: NodeRef| {
        height(&|map: &Texture| {
            texture_reference_uv(map, reference, coord.clone(), sample_mode_for(map))
        })
    };
    let hll = tap(uv());
    let dhdxy = join(
        Type::Vec2,
        vec![
            tap(uv().add(dpdx(uv()))).sub(hll.clone()),
            tap(uv().add(dpdy(uv()))).sub(hll),
        ],
    )
    .mul(scale);

    let v_sigma_x = dpdx(position_view()).normalize();
    let v_sigma_y = dpdy(position_view()).normalize();
    let r1 = cross(v_sigma_y, surf_norm.clone());
    let r2 = cross(surf_norm.clone(), v_sigma_x.clone());
    let f_det = v_sigma_x.dot(r1.clone()).mul(face_direction());
    let v_grad = sign(f_det.clone()).mul(dhdxy.clone().x().mul(r1).add(dhdxy.y().mul(r2)));
    abs(f_det).mul(surf_norm).sub(v_grad).normalize()
}

/// `texture( map, uv ).grad( gradX, gradY )` — a 2-D tap with explicit
/// screen-space gradients, `textureSampleGrad` (`webgpu_texturegrad`). The uv
/// is taken as given, with no uv matrix, as for [`texture_uv`].
pub fn texture_grad(map: &Texture, coord: NodeRef, grad_x: NodeRef, grad_y: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Grad(grad_x, grad_y),
        Type::Vec4,
    )
}

/// `texture( map ).sample( uv ).offset( offset ).gather( component )` —
/// `textureGather`: channel `component` of the four texels around `uv`, from
/// mip level 0 (`webgpu_texturegather`). The uv is taken as given, as for
/// [`texture_uv`]; `offset` is a texel offset, `None` for no `.offset()`.
pub fn texture_gather(
    map: &Texture,
    coord: NodeRef,
    component: NodeRef,
    offset: Option<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Gather { component, offset },
        Type::Vec4,
    )
}

/// `texture( depthTexture ).sample( uv ).offset( offset ).gather().compare( z )`
/// — `textureGatherCompare` on a depth texture with a comparison sampler:
/// the four texels' results, as a `vec4`.
///
/// The sampler is [`shadow_map_compare`]'s, with the texture's
/// `compareFunction`, `LessEqualCompare` until it is set (`docs/nodes.md` §44).
pub fn depth_texture_gather_compare(
    map: &DepthTexture,
    coord: NodeRef,
    compare: NodeRef,
    offset: Option<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::GatherCompare { compare, offset },
        Type::Vec4,
    )
}

/// `texture( depthTexture ).gather().sample( uv )` — `textureGather` on a
/// depth texture with its ordinary (non-comparison) sampler: the four depths
/// around `uv`, as a `vec4`. `GTAONode` reads the centre depth this way to
/// sidestep the nearest-texel rounding of a half-resolution pass.
///
/// A depth texture has one channel, so WGSL's `textureGather` takes no
/// component; the `vec4<f32>( … )` cast around it is the same
/// `UnsignedIntType` quirk as [`depth_texture_gather_compare`]'s.
pub fn depth_texture_gather(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord,
        SampleMode::Gather {
            component: int(0),
            offset: None,
        },
        Type::Vec4,
    )
}

/// `texture( map, uv, level )` — a 2-D tap at an explicit mip level.
///
/// `PMREMGenerator._getEquirectMaterial` samples the equirect source at level
/// `0` rather than letting the implicit derivative pick one: the six quads of
/// the lod plane are a wildly non-uniform parameterisation of the sphere, so
/// the derivative would pick a different level per face. With
/// `generateMipmaps = false` on the decoded HDR the two agree here, but the
/// WGSL has to say `textureSampleLevel( …, 0.0 )` to match three's.
pub fn texture_level(map: &Texture, coord: NodeRef, level: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Level(level),
        texture_type_for(map),
    )
}

/// `texture( map, uv ).bias( value )` — a 2-D tap with a mip bias, the
/// uv taken as given (no uv matrix), as for [`texture_uv`].
pub fn texture_bias(map: &Texture, coord: NodeRef, bias: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Bias(bias),
        Type::Vec4,
    )
}

/// `texture( map, uv ).depth( layer )` — one layer of an array texture:
/// sampled for a filterable one (`webgpu_textures_2d-array_compressed`), and a
/// `textureLoad` for one whose filters are both `NearestFilter`, as
/// [`Texture::data_array`]'s are (`webgpu_textures_2d-array`).
/// The node's type is the format's, as for [`texture_uv`]: a `RedFormat`
/// array is a `float`.
/// The uv is taken as given, with no uv matrix, as for [`texture_uv`].
pub fn texture_array(map: &Texture, coord: NodeRef, layer: NodeRef) -> NodeRef {
    assert!(
        map.is_array(),
        "three-rs: texture_array needs a texture with array layers"
    );
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::SampleLayer(layer),
        texture_type_for(map),
    )
}

/// `texture( map ).depth( layer )` — [`texture_array`] at the default
/// coordinate, `uv()` through the map's uv matrix, as [`texture`] reads it.
pub fn texture_layer(map: &Texture, layer: NodeRef) -> NodeRef {
    texture_array(
        map,
        transformed_uv(default_uv(map), texture_matrix_of(map, None)),
        layer,
    )
}

/// `equirectUV( direction )` — `nodes/utils/EquirectUV.js`.
///
/// The longitude/latitude of a direction, in `[ 0, 1 ]²`. Three writes it as a
/// two-line `Fn`; a single-expression `Fn` inlines at its use site, which is
/// why three's own dump carries the whole thing on the `textureSampleLevel`
/// line rather than as a WGSL function.
pub fn equirect_uv(direction: NodeRef) -> NodeRef {
    let u = direction
        .z()
        .atan2(direction.x())
        .mul(float(1.0 / (std::f64::consts::PI * 2.0)))
        .add(float(0.5));
    let v = direction
        .y()
        .clamp(float(-1.0), float(1.0))
        .asin()
        .mul(float(1.0 / std::f64::consts::PI))
        .add(float(0.5));
    vec2_join(vec![u, v])
}

/// `equirectDirection( uv )` — `nodes/utils/EquirectUV.js`, the inverse of
/// [`equirect_uv`]: the unit direction an equirect coordinate in `[ 0, 1 ]²`
/// looks along. Three's default argument is `uv()`; pass [`uv`] for it.
pub fn equirect_direction(uv: impl Into<NodeRef>) -> NodeRef {
    let uv = uv.into();
    let theta = uv.x().sub(0.5).mul(std::f64::consts::PI * 2.0);
    let phi = uv.y().sub(0.5).mul(std::f64::consts::PI);
    let cos_phi = phi.cos();
    let x = cos_phi.mul(theta.cos());
    let y = phi.sin();
    let z = cos_phi.mul(theta.sin());
    vec3_join(vec![x, y, z])
}

/// `matcapUV` — `nodes/utils/MatcapUV.js`: the view-space normal projected
/// onto a frame facing the eye, scaled by `0.495` (not `0.5`, to stay off the
/// rim of an undersized matcap disk) into `[ 0, 1 ]²`, held in a
/// `matcapUV` var.
///
/// Three's is a module-level node built once (`Fn().once()().toVar()`);
/// this builds a fresh one per call, so bind it once per material when it is
/// read in several places.
pub fn matcap_uv() -> NodeRef {
    let view = position_view_direction();
    let x = vec3_join(vec![view.z(), float(0.0), view.x().negate()]).normalize();
    let y = view.cross(x.clone());
    to_var(
        Some("matcapUV"),
        vec2_join(vec![x.dot(normal_view()), y.dot(normal_view())])
            .mul(0.495)
            .add(0.5),
    )
}

/// `maxMipLevel( texture( map ) )` — `MaxMipLevelNode`: an object-group
/// `float` uniform holding `log2( max( width, height ) )` of the map, read
/// each time the uniform buffer is written (three updates it per frame).
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three takes the texture
/// *node* and reads `.value` off it; a `NodeRef` has no way back to its
/// `Texture`, so the port takes the map, as [`triplanar_texture`] does.
pub fn max_mip_level(map: &Texture) -> NodeRef {
    let map = map.clone();
    uniform(
        UniformSource::Live(crate::nodes::node::LiveValue::new(move || {
            let (width, height) = map.size();
            vec![f64::from(width.max(height)).log2()]
        })),
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `spritesheetUV( count, uv, frame )` — `nodes/utils/SpriteSheetUV.js`: the
/// uv of frame `frame` (wrapped to the sheet) in a sheet of `count.x` by
/// `count.y` cells, numbered left to right from the top row. Three's
/// defaults are `uv()` and `float( 0 )`.
pub fn spritesheet_uv(
    count: impl Into<NodeRef>,
    uv: impl Into<NodeRef>,
    frame: impl Into<NodeRef>,
) -> NodeRef {
    let count = count.into();
    let width = count.x();
    let height = count.y();
    let frame_num = mod_float(frame, width.clone().mul(height.clone())).floor();
    let column = mod_float(frame_num.clone(), width.clone());
    let row = height.sub(ceil(frame_num.add(1.0).div(width)));
    let scale = count.reciprocal();
    uv.into().add(vec2_join(vec![column, row])).mul(scale)
}

/// `triplanarTextures( textureX, textureY, textureZ, scale, position, normal )`
/// — `TriplanarTextures.js` with every argument explicit. Three's defaults
/// are `float( 1 )`, `positionLocal` and `normalLocal`, which is
/// [`triplanar_texture`].
///
/// **Divergence, API shape** (`docs/nodes.md` §8): the maps themselves rather
/// than texture nodes, as for [`triplanar_texture`].
pub fn triplanar_textures(
    map_x: &Texture,
    map_y: Option<&Texture>,
    map_z: Option<&Texture>,
    scale: NodeRef,
    position: NodeRef,
    normal: NodeRef,
) -> NodeRef {
    let map_y = map_y.unwrap_or(map_x);
    let map_z = map_z.unwrap_or(map_x);

    let bf = normal.abs().normalize();
    let bf = bf.clone().div(bf.dot(vec3(1.0, 1.0, 1.0)));

    let tx = position.yz().mul(scale.clone());
    let ty = position.zx().mul(scale.clone());
    let tz = position.xy().mul(scale);

    let cx = texture_uv(map_x, tx).mul(bf.x());
    let cy = texture_uv(map_y, ty).mul(bf.y());
    let cz = texture_uv(map_z, tz).mul(bf.z());

    cx.add(cy).add(cz)
}

/// `textureBicubic( texture( map, uv ), strength )` —
/// `TextureBicubic.js`: [`texture_bicubic_level`] at
/// `strength * maxMipLevel( map )`.
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three reads the map and
/// the uv back off the texture node; the port takes them separately.
pub fn texture_bicubic(map: &Texture, uv: NodeRef, strength: impl Into<NodeRef>) -> NodeRef {
    let lod = strength.into().mul(max_mip_level(map));
    texture_bicubic_level(map, uv, lod)
}

/// `textureBicubicLevel( texture( map, uv ), lod )` — N8's mipped bicubic
/// filter (`TextureBicubic.js`): four bilinear taps at the floor level and
/// four at the ceiling level, weighted by the B-spline, then mixed by the
/// fractional part of `lod`.
pub fn texture_bicubic_level(map: &Texture, uv: NodeRef, lod: impl Into<NodeRef>) -> NodeRef {
    let lod = lod.into();
    let size = |level: NodeRef| {
        texture_size(TextureSource::Texture2D(map.clone()), level.to_int()).to_vec2()
    };
    let lod_size = vec4_join(vec![size(lod.clone()), size(lod.add(1.0))]);
    let lod_size_inv = float(1.0).div(lod_size.clone());
    let uv_scaled = uv.swizzle("xyxy").mul(lod_size).add(0.5);
    let iuv = uv_scaled.floor();
    let fuv = uv_scaled.fract();

    let (g0, g1, h0, h1) = bicubic_weights(&fuv);

    let p0 = iuv.clone().add(h0).sub(0.5).mul(lod_size_inv.clone());
    let p3 = iuv.add(h1).sub(0.5).mul(lod_size_inv);

    let f_sample = bicubic(map, &p0.xy(), &p3.xy(), &g0.xy(), &g1.xy(), lod.floor());
    let c_sample = bicubic(
        map,
        &p0.zw(),
        &p3.zw(),
        &g0.zw(),
        &g1.zw(),
        ceil(lod.clone()),
    );

    lod.fract().mix(f_sample, c_sample)
}

/// `bicubicWeights( a )` in `TextureBicubic.js`: the cubic B-spline's four
/// weights folded into two bilinear taps — `g0`/`g1` the tap weights,
/// `h0`/`h1` their offsets.
fn bicubic_weights(a: &NodeRef) -> (NodeRef, NodeRef, NodeRef, NodeRef) {
    let bc = 1.0 / 6.0;
    let w0 = float(bc).mul(a.mul(a.mul(a.negate().add(3.0)).sub(3.0)).add(1.0));
    let w1 = float(bc).mul(a.mul(a.mul(float(3.0).mul(a.clone()).sub(6.0))).add(4.0));
    let w2 = float(bc).mul(
        a.mul(a.mul(float(-3.0).mul(a.clone()).add(3.0)).add(3.0))
            .add(1.0),
    );
    let w3 = float(bc).mul(a.pow(float(3.0)));

    let g0 = w0.add(w1.clone());
    let g1 = w2.add(w3.clone());
    let h0 = float(-1.0).add(w1.div(g0.clone()));
    let h1 = float(1.0).add(w3.div(g1.clone()));
    (g0, g1, h0, h1)
}

/// `bicubic( textureNode, p0, p3, g0, g1, lod )` in `TextureBicubic.js`: the
/// four taps at one level.
fn bicubic(
    map: &Texture,
    p0: &NodeRef,
    p3: &NodeRef,
    g0: &NodeRef,
    g1: &NodeRef,
    lod: NodeRef,
) -> NodeRef {
    let p1 = vec2_join(vec![p3.x(), p0.y()]);
    let p2 = vec2_join(vec![p0.x(), p3.y()]);
    let tap = |p: NodeRef| texture_level(map, p, lod.clone());

    let a = g0
        .y()
        .mul(g0.x().mul(tap(p0.clone())).add(g1.x().mul(tap(p1))));
    let b = g1
        .y()
        .mul(g0.x().mul(tap(p2)).add(g1.x().mul(tap(p3.clone()))));
    a.add(b)
}

/// The node type `getTextureType()` gives a volume: `float` for a one-channel
/// format, `vec2` for two, `vec4` otherwise.
fn texture_3d_type(volume: &crate::textures::Data3DTexture) -> Type {
    match volume.format().components() {
        1 => Type::F32,
        2 => Type::Vec2,
        _ => Type::Vec4,
    }
}

/// `texture3DLoad( volume, coord )` — `Texture3DNode` with `setSampler(
/// false )`: the texel at integer `coord` of mip 0, a `textureLoad`. The
/// node is typed by the volume's format as three's is (a `RedFormat` volume
/// is a `float` node, so its var holds `textureLoad( … ).x`).
pub fn texture_3d_load(volume: &crate::textures::Data3DTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        coord.to_ivec3(),
        SampleMode::LoadTexel,
        texture_3d_type(volume),
    )
}

/// `texture3D( volume ).load( coord ).level( level )` — [`texture_3d_load`]
/// of a mip level: `textureLoad( t, coord, u32( level ) )`.
pub fn texture_3d_load_level(
    volume: &crate::textures::Data3DTexture,
    coord: NodeRef,
    level: impl Into<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        coord.to_ivec3(),
        SampleMode::LoadTexelLevel(level.into()),
        texture_3d_type(volume),
    )
}

/// `texture3D( volume ).sample( uv )` — a `textureSample` of the volume at `uv`
/// in `[ 0, 1 ]³`, typed by the volume's format as [`texture_3d_load`] is,
/// where [`Texture3DNode::sample`] is a `vec4` whatever the format.
pub fn texture_3d_sample(volume: &crate::textures::Data3DTexture, uv: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        uv,
        SampleMode::Sample,
        texture_3d_type(volume),
    )
}

/// `texture3DLevel( volume, uv, level )` — a `textureSampleLevel` of the
/// volume at `uv` in `[ 0, 1 ]³` and an explicit mip level, typed by the
/// volume's format as [`texture_3d_load`] is.
pub fn texture_3d_level(
    volume: &crate::textures::Data3DTexture,
    uv: NodeRef,
    level: impl Into<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        uv,
        SampleMode::Level(level.into()),
        texture_3d_type(volume),
    )
}

/// `texture( map ).sample( uv )` — another name for [`texture_uv`].
///
/// Until r188 a `.sample()` kept the node's `updateMatrix` and went through a
/// `mat3x3` of its own. `updateMatrix` is now `uvNode === null`, so a tap at
/// an explicit coordinate takes it as given; multiply by [`texture_matrix`]
/// to apply the map's transform.
pub fn texture_sample(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_uv(map, coord)
}

/// `texture( map, uv )` without the default UV.
///
/// A map that is `NearestFilter` on both sides is *unfilterable*
/// (`Texture::is_unfilterable`): three binds it with no sampler and every
/// tap becomes a `textureLoad`, which is why `webgpu_mrt`'s composite shader
/// has four bare `texture_2d<f32>` bindings and no `_sampler` beside any of
/// them.
pub fn texture_uv(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        sample_mode_for(map),
        texture_type_for(map),
    )
}

/// `texture( depthTexture )` — a depth texture is not filterable, so three.js
/// emits a `textureLoad` with no sampler binding at all.
pub fn depth_texture(map: &DepthTexture) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        transformed_uv(uv(), depth_texture_matrix(map)),
        SampleMode::Load,
        Type::F32,
    )
}

/// `texture( depthTexture ).sample( uv )` — the [`depth_texture`] load at an
/// explicit coordinate, which since r188 takes it as given, with no uv
/// matrix. `ShadowNode`'s `VSMPassVertical` reads the shadow map's depth this
/// way.
pub fn depth_texture_sample(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    pass_depth_texture_uv(map, coord)
}

/// `passNode.getTextureNode( 'depth' )` — the same `textureLoad` as
/// [`depth_texture`], but with the raw `uv()` varying and no texture matrix:
/// a `PassTextureNode` calls `setUpdateMatrix( false )`, so the pass's depth
/// attachment carries no `mat3x3` in the object uniform block.
pub fn pass_depth_texture(map: &DepthTexture) -> NodeRef {
    pass_depth_texture_uv(map, uv())
}

/// `passNode.getTextureNode( 'depth' ).sample( coord )` — the pass's depth
/// attachment read at another uv, as `PixelationPassNode`'s neighbour taps
/// read it.
pub fn pass_depth_texture_uv(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord,
        SampleMode::Load,
        Type::F32,
    )
}

/// `cubeTexture( map ).sample( dir )`. Cube UVs get their x negated, which is
/// `WGSLNodeBuilder.generateTextureSample`'s `vec3( - uv.x, uv.yz )`.
pub fn cube_texture(map: &CubeTexture, dir: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::Cube(map.clone()),
        dir,
        SampleMode::Sample,
        Type::Vec4,
    )
}

/// `cubeTexture( shadowMap, dir ).compare( dp )` for a `CubeDepthTexture`.
///
/// `CubeTextureNode.setupUV()` takes the depth-texture branch: no environment
/// rotation, and since r188 the same X flip as every other cube texture on
/// WebGPU, `vec3( uv.x.negate(), uv.yz )`. The six faces are drawn to match
/// (`CUBE_DIRECTIONS` in `lights::point_shadow`).
pub fn cube_depth_texture_compare(map: &CubeDepthTexture, dir: NodeRef, dp: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::CubeDepth(map.clone()),
        dir,
        SampleMode::Compare(dp),
        Type::F32,
    )
}

/// `texture( shadow.map.depthTexture, uv )` with no `.compare()` — the depth a
/// shadow map holds, for a shader that makes the comparison itself.
///
/// The map's `compareFunction` makes it filterable to
/// `WGSLNodeBuilder.isUnfilterable()`, so three samples it, through a
/// `non-filtering` sampler, where [`depth_texture_sample`] is a `textureLoad`.
pub fn shadow_map_depth(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::DepthRead(map.clone()),
        coord,
        SampleMode::Sample,
        Type::F32,
    )
}

/// `cubeTexture( shadow.map.depthTexture, direction )` with no `.compare()` —
/// [`shadow_map_depth`] of a point light's map, with the X flip
/// [`cube_depth_texture_compare`] has.
pub fn cube_shadow_map_depth(map: &CubeDepthTexture, dir: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::CubeDepthRead(map.clone()),
        dir,
        SampleMode::Sample,
        Type::F32,
    )
}

/// `cubeTexture( map ).sample( dir ).level( lod )`.
pub fn cube_texture_level(map: &CubeTexture, dir: NodeRef, level: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::Cube(map.clone()),
        dir,
        SampleMode::Level(level),
        Type::Vec4,
    )
}

/// `cubeTextureBicubic( textureNode, directionNode )`
/// (`src/nodes/utils/CubeTextureBicubic.js`) — level 0 of a cube texture with a
/// cubic B-spline filter, folded into four bilinear samples. Taps past the edge
/// of a face continue in its plane, so they land on the neighbouring face.
///
/// The background blur reads its small bakes with it. A `vec4` direction is
/// taken as it is, as in three: `Background` hands over `backgroundRotation *
/// vec4( normalWorldGeometry, 1 )` and only its `xyz` count.
pub fn cube_texture_bicubic(map: &CubeTexture, direction: NodeRef) -> NodeRef {
    let direction = to_var(None, direction);
    let a = to_var(None, abs(direction.clone()));
    let axis = to_var(
        None,
        a.x()
            .greater_than(a.z())
            .and(a.x().greater_than(a.y()))
            .select(
                float(0.0),
                a.z().greater_than(a.y()).select(float(2.0), float(1.0)),
            ),
    );
    let d = to_var(None, direction.div(a.x().max(a.y()).max(a.z())));
    let by_axis = |x: NodeRef, y: NodeRef, z: NodeRef| {
        axis.equal(float(0.0))
            .select(x, axis.equal(float(1.0)).select(y, z))
    };
    let side = to_var(None, by_axis(d.x(), d.y(), d.z()));
    let uv = to_var(
        None,
        by_axis(d.yz(), d.zx(), d.xy())
            .mul(float(0.5))
            .add(float(0.5)),
    );
    let size = to_var(
        None,
        texture_size(TextureSource::Cube(map.clone()), int(0))
            .x()
            .to(Type::F32),
    );
    let p = to_var(None, uv.mul(size.clone()).sub(float(0.5)));
    let i = to_var(None, floor(p.clone()));
    let f = to_var(None, p.sub(i.clone()));

    // Fold the cubic weights into two bilinear samples per axis.
    let s1 = to_var(
        None,
        f.mul(f.mul(f.mul(float(-2.0)).add(float(3.0))).add(float(3.0)))
            .add(float(1.0))
            .div(float(6.0)),
    );
    let s0 = to_var(None, s1.one_minus());
    let q = to_var(None, f.one_minus());
    let t0 = to_var(
        None,
        i.add(float(0.5))
            .sub(q.mul(q.clone()).mul(q.clone()).div(s0.mul(float(6.0))))
            .div(size.clone()),
    );
    let t1 = to_var(
        None,
        i.add(float(1.5))
            .add(f.mul(f.clone()).mul(f.clone()).div(s1.mul(float(6.0))))
            .div(size.clone()),
    );
    // `cubeDirection( axis, side, uv )`.
    let tap = |t: NodeRef| {
        let d = vec3_join(vec![t.mul(float(2.0)).sub(float(1.0)), side.clone()]);
        let direction = by_axis(d.swizzle("zxy"), d.swizzle("yzx"), d);
        cube_texture_level(map, direction, float(0.0)).xyz()
    };
    let color = mix(
        mix(
            tap(t0.clone()),
            tap(vec2_join(vec![t1.x(), t0.y()])),
            s1.x(),
        ),
        mix(
            tap(vec2_join(vec![t0.x(), t1.y()])),
            tap(t1.clone()),
            s1.x(),
        ),
        s1.y(),
    );
    block(
        vec![
            direction, a, axis, d, side, uv, size, p, i, f, s1, s0, q, t0, t1,
        ],
        color,
    )
}

// ---------------------------------------------------------------------------
// buffers
// ---------------------------------------------------------------------------

/// `instancedArray( count, type )` — `StorageBufferNode` over a
/// `StorageInstancedBufferAttribute` with **no CPU array behind it**
/// (`src/nodes/accessors/StorageBufferNode.js:270-290`): the storage is created
/// on the GPU, zero-filled once, and only ever written by a compute pass.
///
/// Held by the caller, because its identity is the buffer: two
/// `instancedArray( n, ty )` calls are two buffers, exactly as two
/// `StorageBufferNode`s are in three.js, and the renderer keys the GPU buffer
/// on it.
///
/// `per_vertex` is `true` only for [`attribute_array`]: the attribute three
/// puts behind the storage node is a plain `StorageBufferAttribute`, so
/// [`to_attribute`](StorageArray::to_attribute) steps once per vertex.
#[derive(Clone)]
pub struct StorageArray {
    buffer: Rc<BufferNode>,
    per_vertex: bool,
}

/// `instancedArray( count, type )`.
pub fn instanced_array(count: usize, element_ty: Type) -> StorageArray {
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::Storage,
            element_ty,
            count,
            name: Default::default(),
        }),
        per_vertex: false,
    }
}

/// `attributeArray( count, type )` (`src/nodes/accessors/Arrays.js:15`) —
/// [`instanced_array`] over a `StorageBufferAttribute` instead of a
/// `StorageInstancedBufferAttribute`. A kernel sees the same storage buffer;
/// the one difference is [`to_attribute`](StorageArray::to_attribute), which
/// reads it once per vertex rather than once per instance. Struct element
/// types (`type.isStructTypeNode`) are not ported, as for `instanced_array`.
pub fn attribute_array(count: usize, element_ty: Type) -> StorageArray {
    StorageArray {
        per_vertex: true,
        ..instanced_array(count, element_ty)
    }
}

/// `storageElement( storageBufferNode, indexNode )`, which three.js r188
/// removed with `StorageArrayElementNode`: `.element( index )` builds a plain
/// `ArrayElementNode` there. The WGSL is the same.
#[deprecated(
    note = "three.js r188 removed `storageElement()`; use `StorageArray::element()` instead"
)]
pub fn storage_element(storage: &StorageArray, index: impl Into<NodeRef>) -> NodeRef {
    storage.element(index)
}

impl StorageArray {
    /// `.setName( name )` — the storage buffer's name in the WGSL, set on the
    /// node in place as three's `BufferNode` does and handed back.
    pub fn set_name(&self, name: &'static str) -> StorageArray {
        self.buffer.name.set(Some(name));
        self.clone()
    }

    /// `.element( index )` — `nodeUniformN.value[ index ]`.
    pub fn element(&self, index: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.buffer.clone(),
            index: index.into(),
        })
    }

    /// The buffer's identity, which is how the renderer finds its GPU buffer.
    pub fn id(&self) -> crate::nodes::node::BufferId {
        self.buffer.id
    }

    /// The element count `instancedArray` was given.
    pub fn count(&self) -> usize {
        self.buffer.count
    }

    /// The element type `instancedArray` was given.
    pub fn element_ty(&self) -> Type {
        self.buffer.element_ty
    }
}

impl StorageArray {
    /// `.toAtomic()` — the same buffer, its elements declared `atomic< T >`
    /// (`StorageBufferNode.setAtomic( true )`), so they are read and written
    /// only through the [atomic functions](atomic_add).
    ///
    /// Three flips a flag on the node it was called on; here the call hands
    /// back the atomic view, which keeps the buffer's identity (and so its GPU
    /// buffer) and replaces the plain one. Use one or the other in a program:
    /// the declaration is per buffer.
    pub fn to_atomic(&self) -> StorageArray {
        assert!(
            matches!(self.buffer.element_ty, Type::U32 | Type::I32),
            "three-rs: an atomic storage array holds u32 or i32 (WGSL atomic<T>)"
        );
        StorageArray {
            buffer: Rc::new(BufferNode {
                id: self.buffer.id,
                source: BufferSource::AtomicStorage,
                element_ty: self.buffer.element_ty,
                count: self.buffer.count,
                name: self.buffer.name.clone(),
            }),
            per_vertex: self.per_vertex,
        }
    }
}

/// `WebGPUAttributeUtils.createAttribute()`'s storage stride, in floats: a
/// `vec3` is padded to four ("WGSL does not support packed vec3 data in
/// storage buffers"), everything else is packed.
fn storage_item_size(element_ty: Type) -> usize {
    match element_ty.components() {
        3 => 4,
        n => n,
    }
}

/// `storage( attribute, type, attribute.count )` over an attribute that has a
/// CPU array: `new StorageInstancedBufferAttribute( array, itemSize )`, or
/// `computeSkinning()`'s `new InstancedBufferAttribute( array, itemSize )`.
///
/// `words` are the array's elements as bits (`f32::to_bits` for a float
/// array, the integers themselves for a `Uint32Array`), `itemSize` of them per
/// element and unpadded, as the typed array holds them. They are laid out at
/// the storage stride here, which is what the GPU buffer gets.
pub fn storage_data(words: &[u32], element_ty: Type) -> StorageArray {
    let item_size = element_ty.components();
    let stride = storage_item_size(element_ty);
    let count = words.len() / item_size;
    let mut init = vec![0u32; count * stride];
    for (i, element) in words.chunks_exact(item_size).enumerate() {
        init[i * stride..i * stride + item_size].copy_from_slice(element);
    }
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::StorageData {
                init: Rc::new(init),
                read_only: false,
            },
            element_ty,
            count,
            name: Default::default(),
        }),
        per_vertex: false,
    }
}

/// [`storage_data`] over a float array.
pub fn storage_f32(array: &[f32], element_ty: Type) -> StorageArray {
    let words: Vec<u32> = array.iter().map(|v| v.to_bits()).collect();
    storage_data(&words, element_ty)
}

/// `storage( attribute, type, count )` over a
/// [`StorageBufferAttribute`](crate::core::StorageBufferAttribute) — a
/// `StorageBufferNode` whose buffer **is** the attribute's: the node takes the
/// attribute's [`BufferId`](crate::nodes::node::BufferId) and its contents
/// (8- and 16-bit integers widened to 32 bits, at the padded storage stride,
/// as `createAttribute()` uploads them) as the buffer's initial data, so a
/// kernel writing this node and a draw reading the attribute from the
/// geometry meet on one GPU buffer.
///
/// [`to_attribute`](StorageArray::to_attribute) steps per vertex for a
/// `StorageBufferAttribute` and per instance for a
/// `StorageInstancedBufferAttribute`, as three's `attributeArray` /
/// `instancedArray` do.
///
/// # Panics
///
/// If `element_ty` has a different component count from the attribute's
/// `item_size`: the node would index the buffer at a stride the attribute
/// does not lay it out at.
pub fn storage(
    attribute: &crate::core::StorageBufferAttribute,
    element_ty: Type,
    count: usize,
) -> StorageArray {
    assert_eq!(
        element_ty.components(),
        attribute.item_size,
        "three-rs: storage() over a StorageBufferAttribute of itemSize {} wants a type of that many components, got {element_ty:?}",
        attribute.item_size
    );
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: attribute.id(),
            source: BufferSource::StorageData {
                init: Rc::new(attribute.init_words(false)),
                read_only: false,
            },
            element_ty,
            count,
            name: Default::default(),
        }),
        per_vertex: !attribute.is_instanced(),
    }
}

impl StorageArray {
    /// `.toReadOnly()` — `var<storage, read>` in a kernel as well. The same
    /// buffer, so the same GPU buffer; only the declaration changes.
    pub fn to_read_only(&self) -> StorageArray {
        let source = match &self.buffer.source {
            BufferSource::StorageData { init, .. } => BufferSource::StorageData {
                init: init.clone(),
                read_only: true,
            },
            BufferSource::Storage | BufferSource::ReadOnlyStorage => BufferSource::ReadOnlyStorage,
            _ => panic!("three-rs: to_read_only() of an atomic or a struct buffer is not ported"),
        };
        StorageArray {
            buffer: Rc::new(BufferNode {
                id: self.buffer.id,
                source,
                element_ty: self.buffer.element_ty,
                count: self.buffer.count,
                name: self.buffer.name.clone(),
            }),
            per_vertex: self.per_vertex,
        }
    }

    /// A second `storage( attribute, type, count )` over this array's buffer:
    /// the same GPU buffer declared with another element type, such as a `u32`
    /// array read four at a time as `vec4<u32>`. The view has a name of its
    /// own to [set](Self::set_name), and writes through either show in both.
    ///
    /// Use one or the other in a program: the declaration is per buffer.
    ///
    /// # Panics
    ///
    /// If `count` elements of `element_ty` are not exactly the buffer, if
    /// their component type differs, if either is a `vec3`, or if the array is
    /// atomic or a struct's.
    pub fn view(&self, element_ty: Type, count: usize) -> StorageArray {
        let buffer = &self.buffer;
        assert!(
            matches!(
                buffer.source,
                BufferSource::Storage
                    | BufferSource::ReadOnlyStorage
                    | BufferSource::StorageData { .. }
            ),
            "three-rs: view() of an atomic or a struct buffer is not ported"
        );
        assert_eq!(
            element_ty.component_type(),
            buffer.element_ty.component_type(),
            "three-rs: view() keeps the component type"
        );
        // A `vec3` is padded to four, so its arrays are laid out differently.
        assert!(
            ![element_ty, buffer.element_ty]
                .iter()
                .any(|ty| ty.components() == 3),
            "three-rs: view() of a vec3 array is not ported"
        );
        assert_eq!(
            count * element_ty.components(),
            buffer.count * buffer.element_ty.components(),
            "three-rs: view() covers the whole buffer"
        );
        StorageArray {
            buffer: Rc::new(BufferNode {
                id: buffer.id,
                source: buffer.source.clone(),
                element_ty,
                count,
                name: Default::default(),
            }),
            per_vertex: self.per_vertex,
        }
    }

    /// `.toAttribute()` — `bufferAttribute( storageAttribute, type )`: the
    /// storage buffer read as a vertex attribute. For [`instanced_array`] it
    /// is an `InstancedBufferAttribute` (`StorageInstancedBufferAttribute`),
    /// so it steps once per instance; for [`attribute_array`] it steps once
    /// per vertex. Either way it is the *same* GPU buffer the kernels write —
    /// the vertex buffer shares the storage node's id. The stride is the
    /// padded storage stride: a `vec3` array is read 16 bytes apart.
    pub fn to_attribute(&self) -> NodeRef {
        let buffer = Rc::new(InstanceBuffer {
            id: self.buffer.id,
            source: self.buffer.source.clone(),
            count: self.buffer.count,
            item_size: storage_item_size(self.buffer.element_ty),
            per_vertex: self.per_vertex,
        });
        instanced_attribute(&buffer, 0, self.buffer.element_ty)
    }
}

/// A `ComputeNode` read as a value — `Fn( () => { …; return output } )()
/// .compute( count )` set as, say, a material's `positionNode`.
///
/// Outside the compute stage three's `ComputeNode.generate()` returns its
/// `outputComputeNode` (the `Fn`'s return value) and its `updateBefore`
/// (`NodeUpdateType.FRAME`) runs `renderer.compute( this )`: the kernel is
/// dispatched once per frame before the pass that draws with its result. The
/// statements of `flow` are the kernel; `output` is what the vertex stage
/// reads. `flow.on_init` runs once, before the first dispatch, as usual.
pub fn compute_node(flow: crate::nodes::ComputeFlow, output: NodeRef) -> NodeRef {
    NodeRef::new(Node::Compute {
        flow: Rc::new(flow),
        output: Some(output),
    })
}

/// The explicit object's `matrixWorld`, read when the buffer is written.
fn object_matrix_world(object: &crate::core::ObjectRef, name: &'static str) -> LiveValue {
    let object = object.downgrade();
    LiveValue::new(move || {
        let object = object
            .upgrade()
            .unwrap_or_else(|| panic!("three-rs: {name}( object ) outlived its object"));
        let world = object.borrow().matrix_world;
        world.elements.to_vec()
    })
}

/// `objectDirection( object3d )` — `Object3DNode( DIRECTION, object3d )`:
/// `object3d.getWorldDirection()`, an object-group `vec3`. As in three, the
/// read refreshes `object3d`'s world matrix (`updateWorldMatrix( true, false
/// )`) first, and a camera's direction is negated (`Camera.getWorldDirection()`),
/// so a camera yields the way it looks. Each call is a uniform of its own, as
/// each `Object3DNode` is in three.
pub fn object_direction(object: &crate::core::ObjectRef) -> NodeRef {
    let object = object.downgrade();
    let direction = LiveValue::new(move || {
        let object = object
            .upgrade()
            .unwrap_or_else(|| panic!("three-rs: objectDirection( object ) outlived its object"));
        let mut direction = object.get_world_direction();
        if object.borrow().is_camera {
            direction.negate();
        }
        vec![direction.x, direction.y, direction.z]
    });
    object_3d_uniform(Object3DScope::Direction, Some(direction))
}

/// `objectPosition( object3d )` — `Object3DNode( POSITION, object3d )`:
/// `object3d`'s world position.
pub fn object_position(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Position,
        Some(object_matrix_world(object, "objectPosition")),
    )
}

/// `objectScale( object3d )` — `Object3DNode( SCALE, object3d )`:
/// `object3d`'s world scale.
pub fn object_scale(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Scale,
        Some(object_matrix_world(object, "objectScale")),
    )
}

/// `objectViewPosition( object3d )` — `Object3DNode( VIEW_POSITION, object3d
/// )`: `object3d`'s world position in the rendering camera's view space.
pub fn object_view_position(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::ViewPosition,
        Some(object_matrix_world(object, "objectViewPosition")),
    )
}

/// `objectRadius( object3d )` — `Object3DNode( RADIUS, object3d )`. As in
/// three, the sphere is the bounding sphere of the *drawn* object's geometry
/// (`frame.object.geometry`), scaled by `object3d`'s `matrixWorld`; a draw
/// with no geometry uploads 0.
pub fn object_radius(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Radius,
        Some(object_matrix_world(object, "objectRadius")),
    )
}

/// `objectWorldMatrix( object3d )` — `Object3DNode( WORLD_MATRIX, object3d )`
/// with an explicit object: an object-group `mat4` that reads
/// `object3d.matrixWorld` whenever the buffer is written, in a draw or in a
/// kernel.
pub fn object_world_matrix(object: &crate::core::ObjectRef) -> NodeRef {
    uniform(
        UniformSource::Live(object_matrix_world(object, "objectWorldMatrix")),
        Type::Mat4,
        UniformGroup::Object,
        None,
    )
}

/// `shapeCircle( coord = uv() )` (`src/nodes/shapes/Shapes.js`): 1 inside the
/// unit circle over the quad, 0 outside — softened over one `fwidth` when the
/// material has `alphaToCoverage` and the target is multisampled.
///
/// Three reads `material.alphaToCoverage` and `renderer.currentSamples` inside
/// the `Fn` body, i.e. at build time; the body here does the same from the
/// [`BuildContext`](crate::nodes::builder) the renderer installs around the
/// build, so one node serves both branches.
pub fn shape_circle() -> NodeRef {
    thread_local! {
        static DEF: Rc<FnDef> = inline_fn(1, Type::F32, |args| {
            let coord = args[0].clone();
            let len2 = length_sq(coord.mul(2.0).sub(1.0));
            let smooth = crate::nodes::builder::current_context(|cx| cx.alpha_to_coverage_samples);
            if smooth {
                let dlen = to_var(None, fwidth(len2.clone()));
                smoothstep(dlen.one_minus(), dlen.add(1.0), len2).one_minus()
            } else {
                len2.greater_than(1.0).select(float(0.0), float(1.0))
            }
        });
    }
    DEF.with(|def| call(def, vec![uv()]))
}

pub use super::node::StructLayout;
/// One member of [`struct_type`]'s object — `'uint'`, or `{ type: 'uint',
/// atomic: true }` with [`atomic`](StructMember::atomic) set.
pub use super::node::StructMember;

/// `struct( { name: type, … }, 'Name' )` — `StructTypeNode`, a named WGSL
/// struct laid out in the members' order. `""` is a `struct( … )` without a
/// name, which each program numbers `StructTypeN`; only a [`StructArray`]
/// takes one.
pub fn struct_type(name: &'static str, members: Vec<StructMember>) -> Rc<StructLayout> {
    Rc::new(StructLayout { name, members })
}

/// `structType( values )` — `StructNode`: a value of `layout`, one value per
/// member in member order. See [`Node::StructNew`].
pub fn struct_new(layout: &Rc<StructLayout>, values: Vec<NodeRef>) -> NodeRef {
    assert_eq!(
        values.len(),
        layout.members.len(),
        "three-rs: a struct value takes one value per member"
    );
    NodeRef::new(Node::StructNew {
        layout: layout.clone(),
        values,
    })
}

/// `structNode.get( name )` — one member of a value of `layout`: a
/// [`struct_new`], or a [`block`] whose result is one.
pub fn struct_get(value: &NodeRef, layout: &Rc<StructLayout>, name: &str) -> NodeRef {
    let member = layout
        .members
        .iter()
        .position(|m| m.name == name)
        .unwrap_or_else(|| panic!("three-rs: struct {} has no member {name}", layout.name));
    NodeRef::new(Node::StructGet {
        value: value.clone(),
        layout: layout.clone(),
        member,
    })
}

impl StructMember {
    /// `name: 'type'`.
    pub fn new(name: &'static str, ty: Type) -> Self {
        Self {
            name,
            ty,
            atomic: false,
        }
    }

    /// `name: { type, atomic: true }`.
    pub fn atomic(name: &'static str, ty: Type) -> Self {
        Self {
            name,
            ty,
            atomic: true,
        }
    }
}

/// `storageStruct( indirectAttribute, structType )` over an
/// `IndirectStorageBufferAttribute`: a `StorageStructNode`
/// (`src/nodes/accessors/StorageStructNode.js`), whose WGSL type is the struct
/// itself and not an array of it. Held like a [`StorageArray`]; its identity is the
/// attribute's, so the GPU buffer a kernel writes through it is the one
/// `geometry.setIndirect()` draws from.
#[derive(Clone)]
pub struct StorageStruct(Rc<BufferNode>);

/// `storageStruct( attribute, struct( … ) )` — one struct bound as a whole,
/// where `storage( attribute, struct( … ), count )` is always an array of it.
///
/// Three accepts any struct over any storage attribute; the port takes the
/// one case the ladder has — a single struct, one `u32` per member, over an
/// `IndirectStorageBufferAttribute` — and asserts the sizes agree.
pub fn storage_struct(
    attribute: &crate::core::IndirectStorageBufferAttribute,
    layout: Rc<StructLayout>,
) -> StorageStruct {
    assert!(
        layout
            .members
            .iter()
            .all(|m| matches!(m.ty, Type::U32 | Type::I32 | Type::F32)),
        "three-rs: storage_struct() lays out 4-byte scalar members only"
    );
    assert_eq!(
        layout.members.len(),
        attribute.array().len(),
        "three-rs: struct {} does not cover the indirect attribute's words",
        layout.name
    );
    StorageStruct(Rc::new(BufferNode {
        id: attribute.id(),
        source: BufferSource::Struct {
            layout,
            init: attribute.array(),
        },
        element_ty: Type::U32,
        count: attribute.count(),
        name: Default::default(),
    }))
}

impl StorageStruct {
    /// `.get( 'member' )` — `MemberNode`: `nodeUniformN.member`.
    pub fn get(&self, member: &str) -> NodeRef {
        let BufferSource::Struct { layout, .. } = &self.0.source else {
            unreachable!("three-rs: a StorageStruct is always a struct buffer")
        };
        NodeRef::new(Node::StructMember {
            buffer: self.0.clone(),
            member: layout.member(member),
        })
    }
}

/// `instancedArray( count | typedArray, struct( … ) )` — a
/// `StorageBufferNode` whose elements are structs. Held like a
/// [`StorageArray`]: the GPU buffer is made on first use, zeroed or filled
/// from the typed array, and shared by every kernel and material that reads it.
#[derive(Clone)]
pub struct StructArray(Rc<BufferNode>);

/// `instancedArray( count, struct( … ) )`: `count` zeroed structs, each at the
/// struct's stride in WGSL (`getMemoryLengthFromType()` over the padded
/// members).
pub fn instanced_struct_array(count: usize, layout: &Rc<StructLayout>) -> StructArray {
    StructArray::new(count, layout, None)
}

/// `instancedArray( float32Array, struct( … ) )`. `array` is the typed array as
/// the page fills it, padding and all: `StructTypeNode.getLength()` floats per
/// element.
///
/// # Panics
///
/// If `array` is not a whole number of structs.
pub fn instanced_struct_array_f32(array: &[f32], layout: &Rc<StructLayout>) -> StructArray {
    let words = layout.stride() / 4;
    assert_eq!(
        array.len() % words,
        0,
        "three-rs: {} floats are not a whole number of {words}-word structs",
        array.len()
    );
    let init = array.iter().map(|v| v.to_bits()).collect();
    StructArray::new(array.len() / words, layout, Some(Rc::new(init)))
}

impl StructArray {
    fn new(count: usize, layout: &Rc<StructLayout>, init: Option<Rc<Vec<u32>>>) -> Self {
        Self(Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::StructArray {
                layout: layout.clone(),
                init,
            },
            // Only the members have a type the port names.
            element_ty: Type::Void,
            count,
            name: Default::default(),
        }))
    }

    /// `.setName( name )` — see [`StorageArray::set_name`].
    pub fn set_name(&self, name: &'static str) -> StructArray {
        self.0.name.set(Some(name));
        self.clone()
    }

    /// `.element( index )` — `StorageArrayElementNode`.
    pub fn element(&self, index: impl Into<NodeRef>) -> StructElement {
        StructElement {
            buffer: self.0.clone(),
            index: index.into(),
        }
    }

    /// The identity of the GPU buffer.
    pub fn id(&self) -> crate::nodes::node::BufferId {
        self.0.id
    }

    /// `node.bufferCount`.
    pub fn count(&self) -> usize {
        self.0.count
    }

    /// Bytes from one element to the next.
    pub fn stride(&self) -> usize {
        self.0.source.struct_array_layout().stride()
    }
}

/// `structArray.element( i )`: one struct of the array, of which the port reads
/// and writes members only.
#[derive(Clone)]
pub struct StructElement {
    buffer: Rc<BufferNode>,
    index: NodeRef,
}

impl StructElement {
    /// `.get( 'member' )` — `MemberNode`: `nodeUniformN.value[ i ].member`, an
    /// l-value for `assign()` and a pointer for the atomics.
    pub fn get(&self, member: &str) -> NodeRef {
        NodeRef::new(Node::BufferMember {
            buffer: self.buffer.clone(),
            index: self.index.clone(),
            member: self.buffer.source.struct_array_layout().member(member),
        })
    }
}

// ---------------------------------------------------------------------------
// atomics, workgroup memory and barriers (`src/nodes/gpgpu/`)
// ---------------------------------------------------------------------------

/// `atomicFunc( method, pointerNode, valueNode )` — an `AtomicFunctionNode`
/// for any WGSL atomic builtin (`src/nodes/gpgpu/AtomicFunctionNode.js:228`):
/// `method` is its name (`"atomicAdd"`, three's
/// `AtomicFunctionNode.ATOMIC_ADD`), `value` its operand, `None` for
/// `atomicLoad`. Three's `.toStack()` is the caller putting the node in the
/// kernel's statements, as for every function below.
pub fn atomic_func(
    method: &'static str,
    pointer: impl Into<NodeRef>,
    value: Option<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::Atomic {
        method,
        pointer: pointer.into(),
        value,
    })
}

macro_rules! atomic_fns {
    ($($(#[$m:meta])* $name:ident => $method:literal;)*) => {
        $(
            $(#[$m])*
            pub fn $name(pointer: impl Into<NodeRef>, value: impl Into<NodeRef>) -> NodeRef {
                atomic_func($method, pointer, Some(value.into()))
            }
        )*
    };
}

atomic_fns! {
    /// `atomicExchange( pointer, value )` — stores `value` and returns the old
    /// one.
    atomic_exchange => "atomicExchange";
    /// `atomicStore( pointer, value )`.
    atomic_store => "atomicStore";
    /// `atomicAdd( pointer, value )` — returns the old value.
    atomic_add => "atomicAdd";
    /// `atomicSub( pointer, value )`.
    atomic_sub => "atomicSub";
    /// `atomicMax( pointer, value )`.
    atomic_max => "atomicMax";
    /// `atomicMin( pointer, value )`.
    atomic_min => "atomicMin";
    /// `atomicAnd( pointer, value )`.
    atomic_and => "atomicAnd";
    /// `atomicOr( pointer, value )`.
    atomic_or => "atomicOr";
    /// `atomicXor( pointer, value )`.
    atomic_xor => "atomicXor";
}

/// `atomicLoad( pointer )`.
pub fn atomic_load(pointer: impl Into<NodeRef>) -> NodeRef {
    atomic_func("atomicLoad", pointer, None)
}

/// `workgroupArray( type, count )` — see [`WorkgroupArrayDef`](super::node::WorkgroupArrayDef).
#[derive(Clone)]
pub struct WorkgroupArray(Rc<super::node::WorkgroupArrayDef>);

/// `workgroupArray( type, count )`.
pub fn workgroup_array(element_ty: Type, count: usize) -> WorkgroupArray {
    WorkgroupArray(Rc::new(super::node::WorkgroupArrayDef {
        element_ty,
        count,
        atomic: false,
    }))
}

impl WorkgroupArray {
    /// `.element( index )` — `WorkgroupArray_N[ index ]`.
    pub fn element(&self, index: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Element {
            node: NodeRef::new(Node::Workgroup(self.0.clone())),
            index: index.into(),
            ty: self.0.element_ty,
        })
    }

    /// `.toAtomic()` — `array< atomic<T>, N >`. Like
    /// [`StorageArray::to_atomic`], a new handle rather than a flag: a
    /// different array.
    pub fn to_atomic(&self) -> WorkgroupArray {
        WorkgroupArray(Rc::new(super::node::WorkgroupArrayDef {
            atomic: true,
            ..*self.0
        }))
    }
}

/// `workgroupBarrier()`.
pub fn workgroup_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "workgroup" })
}

/// `storageBarrier()`.
pub fn storage_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "storage" })
}

/// `textureBarrier()` — `barrier( 'texture' ).toStack()`
/// (`src/nodes/gpgpu/BarrierNode.js:112`): `textureBarrier();`, compute only.
pub fn texture_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "texture" })
}

/// `uniformArray( values )` — a constant array in a uniform block, one
/// `vec4<f32>` per element (`UniformArrayNode.getPaddedType()`).
///
/// Held by the caller like a [`StorageArray`], because its identity is the
/// buffer: all five `element()` calls of `BloomNode`'s composite have to reach
/// the *same* `nodeUniformN` binding.
#[derive(Clone, Debug)]
pub struct UniformArray(Rc<BufferNode>);

/// `uniformArray( [ Vector3, … ] )`.
///
/// Three takes the element type from `value[ 0 ]`; the port takes the three
/// components explicitly, since a `Vec<Vector3>` is the only shape the ladder
/// asks for. Each element is padded to a `vec4` and read back as its `.xyz`,
/// exactly as `UniformArrayElementNode.generate()` formats it.
pub fn uniform_array_vec3(values: &[[f64; 3]]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for v in values {
        padded.extend([v[0] as f32, v[1] as f32, v[2] as f32, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
        name: Default::default(),
    }))
}

/// `uniformArray( [ Vector2, … ] )` — each element padded to a `vec4` and
/// read back as its `.xy` (`UniformArrayElementNode.generate()`):
/// `DepthOfFieldNode`'s two bokeh kernels.
pub fn uniform_array_vec2(values: &[[f64; 2]]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for v in values {
        padded.extend([v[0] as f32, v[1] as f32, 0.0, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
        name: Default::default(),
    }))
}

/// `uniformArray( [ 1.0, 1.5, … ] )` — an array of floats, each padded to a
/// `vec4` and read back as its `.x` (`UniformArrayElementNode.generate()`).
pub fn uniform_array_f32(values: &[f64]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for &v in values {
        padded.extend([v as f32, 0.0, 0.0, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
        name: Default::default(),
    }))
}

impl UniformArray {
    /// `.element( i )` on a `Vector4` array — `nodeUniformN.value[ i ]`.
    pub(crate) fn element_vec4(&self, index: usize) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index: constant(Type::U32, vec![index as f64]),
        })
    }

    /// `.element( i )` — `nodeUniformN.value[ i ].xyz`.
    pub fn element(&self, index: usize) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index: constant(Type::U32, vec![index as f64]),
        })
        .xyz()
    }

    /// `.element( i )` on a `Vector2` array — `nodeUniformN.value[ i ].xy`,
    /// the index a node (a loop's `i`).
    pub fn element_xy(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .xy()
    }

    /// `.element( i )` on a `Vector3` array with a node index (a loop's `i`)
    /// — `nodeUniformN.value[ i ].xyz`.
    pub fn element_xyz(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .xyz()
    }

    /// The fourth component of `.element( i )` on a `Vector4` array —
    /// `nodeUniformN.value[ i ].w`, the index a node (a loop's `i`).
    pub(crate) fn element_w(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .w()
    }

    /// `.element( i )` on a float array — `nodeUniformN.value[ i ].x`, the
    /// index a node (a loop's `i`, or a `u32` constant).
    pub fn element_x(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .x()
    }
}

/// `uniformArray( [ Vector3, … ] )` whose vectors can be written between
/// draws: `UniformArrayNode.array`, which three pads and uploads again every
/// render. The cell holds the components end to end, three to an element;
/// [`uniform_array_vec3`] is the form that never changes.
pub fn uniform_array_vec3_settable(values: &[[f64; 3]]) -> (UniformArray, SettableValue) {
    let cell = SettableValue::new(values.concat());
    let read = cell.clone();
    let array = uniform_array_live(values.len(), move || {
        let values = read.get();
        values
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[x, y, z]| [*x, *y, *z, 0.0])
            .collect()
    });
    (array, cell)
}

/// `uniformArray( array )` over a `Vector3` array the application keeps
/// changing. `read` returns the elements already padded, four floats each, and is
/// called every draw; `count` is the element count the WGSL declares.
pub(crate) fn uniform_array_live(
    count: usize,
    read: impl Fn() -> Vec<f64> + 'static,
) -> UniformArray {
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::Live(crate::nodes::node::LiveValue::new(read)),
        element_ty: Type::Vec4,
        count,
        name: Default::default(),
    }))
}

/// `reference( 'array', 'vec2', object ).setGroup( renderGroup ).setName( name )`
/// over an array of vectors: [`uniform_array_live`] in the render group under a
/// name.
pub(crate) fn uniform_array_render(
    name: &'static str,
    count: usize,
    read: impl Fn() -> Vec<f64> + 'static,
) -> UniformArray {
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::RenderLive {
            name,
            value: crate::nodes::node::LiveValue::new(read),
        },
        element_ty: Type::Vec4,
        count,
        name: Default::default(),
    }))
}

/// `uniformArray( values ).setGroup( renderGroup )` over one of the arrays of a
/// [`LightDataNode`](crate::addons::lighting::LightDataNode), which each pass
/// fills with its own lights.
pub(crate) fn uniform_array_light_data(
    kind: crate::lights::LightKind,
    field: crate::addons::lighting::LightDataField,
    count: usize,
) -> UniformArray {
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::LightData(kind, field),
        element_ty: Type::Vec4,
        count,
        name: Default::default(),
    }))
}

/// `getShIrradianceAt( normal, shCoefficients )` — the irradiance an order-2
/// spherical-harmonic environment delivers to a surface facing `normal`,
/// which is assumed unit length.
///
/// Ramamoorthi and Hanrahan's quadratic form, "An Efficient Representation
/// for Irradiance Environment Maps", equation 13: the Lambert cosine lobe is
/// already folded into the constants (`0.886227 = π · 0.282095`,
/// `1.023328 = 2π/3 · 0.488603`, …), so the sum is irradiance, not radiance
/// — the same as [`SphericalHarmonics3::get_irradiance_at`](crate::math::SphericalHarmonics3::get_irradiance_at)
/// on the CPU. The products are built in three's order, `c · k · x · y`, and
/// the `2.0 * …` constants are folded the way JavaScript folds them, so the
/// WGSL is three's character for character.
pub fn get_sh_irradiance_at(normal: NodeRef, sh: &UniformArray) -> NodeRef {
    get_sh_irradiance_at_with(normal, |index| sh.element(index))
}

/// [`get_sh_irradiance_at`] over any nine coefficients: three's
/// `shCoefficients.element( i )`, which an `array()` answers as well as a
/// `uniformArray()`.
pub fn get_sh_irradiance_at_with(normal: NodeRef, sh: impl Fn(usize) -> NodeRef) -> NodeRef {
    let (x, y, z) = (normal.x(), normal.y(), normal.z());

    // band 0
    let mut result = sh(0).mul(0.886227);

    // band 1
    result = result.add(sh(1).mul(2.0 * 0.511664).mul(y.clone()));
    result = result.add(sh(2).mul(2.0 * 0.511664).mul(z.clone()));
    result = result.add(sh(3).mul(2.0 * 0.511664).mul(x.clone()));

    // band 2
    result = result.add(sh(4).mul(2.0 * 0.429043).mul(x.clone()).mul(y.clone()));
    result = result.add(sh(5).mul(2.0 * 0.429043).mul(y.clone()).mul(z.clone()));
    result = result.add(sh(6).mul(z.mul(z.clone()).mul(0.743125).sub(0.247708)));
    result = result.add(sh(7).mul(2.0 * 0.429043).mul(x.clone()).mul(z));
    result.add(
        sh(8)
            .mul(0.429043)
            .mul(x.mul(x.clone()).sub(y.mul(y.clone()))),
    )
}

fn buffer_element(source: BufferSource, element_ty: Type, count: usize, index: NodeRef) -> NodeRef {
    NodeRef::new(Node::BufferElement {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source,
            element_ty,
            count,
            name: Default::default(),
        }),
        index,
    })
}

/// `instancedBufferAttribute( buffer, type, stride, offset )`.
fn instanced_attribute(buffer: &Rc<InstanceBuffer>, offset: usize, ty: Type) -> NodeRef {
    NodeRef::new(Node::InstancedAttribute {
        buffer: buffer.clone(),
        offset,
        ty,
    })
}

/// `createInstanceMatrixNode( builder, instanceMatrix )`
/// (`src/nodes/accessors/Instance.js`), for a mesh whose instance data do not
/// fit beside its geometry's vertex buffers.
///
/// Under the uniform buffer limit the matrices are a `buffer( array, 'mat4',
/// count ).element( instanceIndex )`; over it they are
/// [`instance_matrix_attribute`]'s four columns after all.
fn instance_matrix(source: BufferSource, count: usize) -> NodeRef {
    let matrix_count = count.max(1);
    let uniform_buffer_size = matrix_count * 16 * 4;

    if uniform_buffer_size <= crate::nodes::builder::uniform_buffer_limit() {
        return buffer_element(source, Type::Mat4, count, instance_index());
    }
    instance_matrix_attribute(source, matrix_count)
}

/// `referenceAttribute( 'instanceMatrix', 'mat4' )` — the matrices as one
/// instance-stepped vertex buffer, 16 floats a stride, read as four `vec4`
/// attributes and joined.
fn instance_matrix_attribute(source: BufferSource, count: usize) -> NodeRef {
    let interleaved = Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source,
        count,
        item_size: 16,
        per_vertex: false,
    });
    join(
        Type::Mat4,
        (0..4)
            .map(|i| instanced_attribute(&interleaved, i * 4, Type::Vec4))
            .collect(),
    )
}

/// `instancedMesh( object )` (`src/nodes/accessors/Instance.js`), less the
/// colour, which [`instance_color`] is: the statements that carry
/// `positionLocal`, `positionPrevious`, `normalLocal` and `tangentLocal` into
/// the instance.
pub(crate) fn instanced_mesh(
    entry: &InstanceEntry,
    has_normal: bool,
    has_tangent: bool,
) -> Vec<NodeRef> {
    let matrix = |source: BufferSource| match entry.count {
        None => instance_matrix_attribute(source, 1),
        Some(count) => instance_matrix(source, count),
    };
    let transform = |matrix: &NodeRef, position: NodeRef| {
        matrix.mul(vec4_join(vec![position, float(1.0)])).xyz()
    };

    let instance_matrix = matrix(BufferSource::InstanceMatrix);
    let mut statements =
        vec![position_local().assign(transform(&instance_matrix, position_local()))];
    if entry.previous {
        let previous = matrix(BufferSource::PreviousInstanceMatrix);
        statements.push(position_previous().assign(transform(&previous, position_previous())));
    }

    let m3 = join(
        Type::Mat3,
        (0..3).map(|i| instance_matrix.element(i).xyz()).collect(),
    );
    // `transformNormal( normalLocal, instanceMatrixNode )`: the inverse
    // transpose.
    if has_normal {
        statements.push(
            normal_local().assign(
                transpose(inverse(m3.clone()))
                    .mul(normal_local())
                    .normalize(),
            ),
        );
    }
    // A tangent lies in the surface, so it takes the matrix itself.
    if has_tangent {
        statements.push(tangent_local().assign(m3.mul(tangent_local())));
    }
    statements
}

/// How an `InstancedMesh`'s data reach its shader — `Instance.js`'
/// `canReferenceInstanceData()` and `builder.needsPreviousData()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[doc(hidden)]
pub struct InstanceEntry {
    /// `None` when the matrices are a vertex buffer bound per object, as they
    /// are whenever they fit: the count is then in neither the shader nor the
    /// program key. `Some( instanceMatrix.count )` when they do not and the
    /// program is built for this object (`builder.objectSpecific`), which may
    /// put them in a uniform array of that size.
    pub count: Option<usize>,
    /// `positionPrevious` is instanced too, by last frame's matrices.
    pub previous: bool,
}

impl InstanceEntry {
    /// `MAX_VERTEX_BUFFERS`, the default limit of vertex buffers in WebGPU.
    const MAX_VERTEX_BUFFERS: usize = 8;

    /// `count` matrices on a geometry of `attributes` attributes. The instance
    /// data take up to three vertex buffers next to the geometry's.
    pub fn new(count: usize, attributes: usize, color: bool, previous: bool) -> Self {
        let buffers = attributes + 1 + usize::from(color) + usize::from(previous);
        Self {
            count: (buffers > Self::MAX_VERTEX_BUFFERS).then_some(count),
            previous,
        }
    }
}

/// `instanceColor` — `varyingProperty( 'vec3', 'vInstanceColor' )`, which
/// `instancedMesh()` assigns `referenceAttribute( 'instanceColor', 'vec3' )`.
///
/// Unlike the matrices there is no uniform-buffer branch: the colours are
/// always an instance-stepped vertex buffer.
pub fn instance_color() -> NodeRef {
    let buffer = Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::InstanceColor,
        count: 1,
        item_size: 3,
        per_vertex: false,
    });
    to_varying(
        Some("vInstanceColor"),
        instanced_attribute(&buffer, 0, Type::Vec3),
    )
}

/// One end of a `range( min, max )`, i.e. the value `RangeNode` reads the
/// `Vector4` and the node type out of.
///
/// `RangeNode.setup()` (`src/nodes/geometry/RangeNode.js`) widens both ends to
/// a `Vector4` by three different rules, and they do not agree on `w`:
///
/// * a scalar splats into all four components,
/// * a `Color` becomes `( r, g, b, 1 )`,
/// * any other vector becomes `( x, y, z || 0, w || 0 )`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangeValue {
    /// `range( 0, 1 )` — `min.setScalar( value )`.
    Scalar(f64),
    /// `range( new Color( … ), … )` — `min.set( r, g, b, 1 )`.
    Color(Color),
    /// `range( vec2( 0 ), vec2( 1 ) )` — `min.set( x, y, 0, 0 )`.
    Vec2([f64; 2]),
    /// `range( vec3( -1 ), vec3( 1 ) )` — `min.set( x, y, z, 0 )`.
    Vec3([f64; 3]),
    /// `range( vec4( 0 ), vec4( 1 ) )` — `min.set( x, y, z, w )`.
    Vec4([f64; 4]),
}

impl From<f64> for RangeValue {
    fn from(v: f64) -> Self {
        RangeValue::Scalar(v)
    }
}

impl From<Color> for RangeValue {
    fn from(v: Color) -> Self {
        RangeValue::Color(v)
    }
}

impl From<crate::math::Vector2> for RangeValue {
    fn from(v: crate::math::Vector2) -> Self {
        RangeValue::Vec2([v.x, v.y])
    }
}

impl From<crate::math::Vector3> for RangeValue {
    fn from(v: crate::math::Vector3) -> Self {
        RangeValue::Vec3([v.x, v.y, v.z])
    }
}

impl From<crate::math::Vector4> for RangeValue {
    fn from(v: crate::math::Vector4) -> Self {
        RangeValue::Vec4([v.x, v.y, v.z, v.w])
    }
}

impl RangeValue {
    /// The `Vector4` `RangeNode.setup()` mixes between.
    fn vector4(self) -> [f64; 4] {
        match self {
            RangeValue::Scalar(v) => [v, v, v, v],
            RangeValue::Color(c) => [c.r, c.g, c.b, 1.0],
            RangeValue::Vec2([x, y]) => [x, y, 0.0, 0.0],
            RangeValue::Vec3([x, y, z]) => [x, y, z, 0.0],
            RangeValue::Vec4(v) => v,
        }
    }

    /// `builder.getTypeLength( getValueType( value ) )`.
    fn length(self) -> usize {
        match self {
            RangeValue::Scalar(_) => 1,
            RangeValue::Vec2(_) => 2,
            RangeValue::Color(_) | RangeValue::Vec3(_) => 3,
            RangeValue::Vec4(_) => 4,
        }
    }
}

thread_local! {
    /// `RangeNode.js`' module-level `let _rangeId = 0`.
    static RANGE_ID: Cell<u32> = const { Cell::new(0) };
}

/// Restart `_rangeId`, as loading a new page does — see
/// [`crate::testing::reset_page`].
pub(crate) fn reset_range_id() {
    RANGE_ID.with(|id| id.set(0));
}

accessor!(
    /// `RangeNode.js`' `objectSeed` — the per-object seed every range node
    /// shares, `uniform( 0, 'uint' ).onObjectUpdate( ( { object } ) =>
    /// Math.imul( object.id, 0x9E3779B9 ) >>> 0 )`.
    pub(crate) range_object_seed,
    uniform(
        UniformSource::RangeObjectSeed,
        Type::U32,
        UniformGroup::Object,
        None,
    )
);

/// `range( min, max )` — `RangeNode`: a value per instance, `mix( min, max,
/// random )` with the random hashed from the instance index.
///
/// ```js
/// const seed = objectSeed.bitXor( uint( this._salt ) );
/// const index = instanceIndex.mul( 4 ).add( seed );
/// const random = vec4( hash( index ), hash( index.add( 1 ) ), hash( index.add( 2 ) ), hash( index.add( 3 ) ) );
/// return mix( vec4( min ), vec4( max ), random ).convert( this.getNodeType( builder ) );
/// ```
///
/// Nothing is stored, so it works for any instance count, one included. The
/// salt is a counter of range nodes, so two `range( 0, 1 )` calls differ, and
/// the *order* of the calls on a page decides the values; the seed is the drawn
/// object's `Object3D.id`, so two objects sharing a material differ too. Both
/// have to be three's numbers for the picture to be three's: see
/// [`crate::testing::reset_page`].
pub fn range(min: impl Into<RangeValue>, max: impl Into<RangeValue>) -> NodeRef {
    let (min, max) = (min.into(), max.into());

    // `this._salt = Math.imul( _rangeId ++, 0x85EBCA6B ) >>> 0`.
    let salt = RANGE_ID
        .with(|id| id.replace(id.get().wrapping_add(1)))
        .wrapping_mul(0x85EB_CA6B);

    let seed = range_object_seed().bit_xor(uint(salt));

    let index = instance_index().mul(4u32).add(seed);
    let random = vec4_join(vec![
        hash(index.clone()),
        hash(index.add(1u32)),
        hash(index.add(2u32)),
        hash(index.add(3u32)),
    ]);

    let value = mix(
        constant(Type::Vec4, min.vector4().to_vec()),
        constant(Type::Vec4, max.vector4().to_vec()),
        random,
    );

    // `ConvertNode` to `getTypeFromLength( getVectorLength() )`, the longer of
    // the two ends.
    match min.length().max(max.length()) {
        1 => value.x(),
        2 => value.xy(),
        3 => value.xyz(),
        _ => value,
    }
}

/// `Loop( count, ( { i } ) => { … } )` — the statement and the index node the
/// body reads, which is a plain `i` already in scope.
pub fn loop_index() -> NodeRef {
    NodeRef::new(Node::Param {
        name: "i",
        ty: Type::I32,
    })
}

/// `Loop( count, ( { i } ) => { … } )` — a `for` loop from 0 to `count`,
/// exclusive, with `index` (see [`loop_index`]) bound to the counter.
pub fn loop_statement(count: usize, index: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    let count = int(count as i64);
    NodeRef::new(Node::Loop {
        start: None,
        index,
        count,
        condition: "<",
        update: None,
        body,
        opened: 0,
    })
}

/// `If( cond, () => { … } )` with no `Else` — a statement.
pub(crate) fn if_statement(cond: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body: Vec::new(),
    })
}

/// `ivec2( x, y )`.
pub fn ivec2(x: impl Into<NodeRef>, y: impl Into<NodeRef>) -> NodeRef {
    wrappers::convert_type(Type::IVec2, vec![x.into(), y.into()])
}

/// `textureSize( textureLoad( map ), level )` — `textureDimensions`, a
/// `vec2<u32>`. A storage texture has no levels, so its `level` is not written.
pub fn texture_size(source: TextureSource, level: NodeRef) -> NodeRef {
    NodeRef::new(Node::TextureSize {
        texture: Rc::new(source),
        level,
    })
}

/// `textureLoad( dataTexture, ivec2( x, y ) )` — the unclamped, sampler-less
/// texel fetch `Batch.js` reads its three data textures with. `ty` is the
/// node's type: `vec4` for the `rgba32float` matrices and colours, and the
/// scalar `uint` for the `r32uint` indirect table, whose `.x` Three folds into
/// the same cached property.
pub fn texture_load_texel(map: &DataTexture, coord: NodeRef, ty: Type) -> NodeRef {
    texture_node(
        TextureSource::Data(map.clone()),
        coord,
        SampleMode::LoadTexel,
        ty,
    )
}

/// `boneTexture.load( ivec2( x, y ) )` — [`texture_load_texel`] of a float
/// texture the renderer resolves.
pub(crate) fn texture_load_float_texel(source: &TextureSource, coord: NodeRef) -> NodeRef {
    texture_node(source.clone(), coord, SampleMode::LoadTexel, Type::Vec4)
}

/// `textureNode.load( coord )` on a colour texture — `textureLoad( t,
/// vec2<i32>( coord ), u32( 0u ) )`, the unfiltered, unclamped texel fetch.
/// `TRAANode` reads the velocity attachment this way.
pub fn texture_load(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord.to(Type::IVec2),
        SampleMode::LoadTexel,
        texture_type_for(map),
    )
}

/// `textureNode.load( coord ).offset( offset )` — [`texture_load`] at
/// `ivec2( coord ) + offset`, as three spells it:
/// `textureLoad( t, vec2<i32>( coord ) + vec2<i32>( -1, 1 ), u32( 0u ) )`.
pub fn texture_load_offset(map: &Texture, coord: NodeRef, offset: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord.to(Type::IVec2).add(offset),
        SampleMode::LoadTexel,
        texture_type_for(map),
    )
}

/// `depthTextureNode.load( coord ).r` — the depth at an integer texel,
/// `textureLoad( depth, vec2<i32>( coord ), u32( 0u ) )`, an `f32`.
pub fn depth_texture_load(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord.to(Type::IVec2),
        SampleMode::LoadTexel,
        Type::F32,
    )
}

/// `varyingProperty( type, name )` — a named varying written by assignment.
pub fn varying_property(name: &'static str, ty: Type, flat: bool) -> NodeRef {
    NodeRef::new(Node::VaryingProperty { name, ty, flat })
}

/// `textureLoad( dataArrayTexture, ivec2( x, y ) ).depth( layer )` — the
/// sampler-less array read `Morph.js`' `getMorph()` performs.
pub fn texture_load_array(map: &DataArrayTexture, coord: NodeRef, layer: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::DataArray(map.clone()),
        coord,
        SampleMode::LoadLayer(layer),
        Type::Vec4,
    )
}

/// `uniformArray( mesh.morphTargetInfluences, 'float' ).element( i )` — one
/// `vec4` per morph target, the influence in `.x`.
pub(crate) fn morph_influences(count: usize, index: NodeRef) -> NodeRef {
    buffer_element(BufferSource::MorphInfluences, Type::Vec4, count, index)
}

/// `previousInfluences.element( i )` — [`morph_influences`] as the last frame
/// left them.
pub(crate) fn previous_morph_influences(count: usize, index: NodeRef) -> NodeRef {
    buffer_element(
        BufferSource::PreviousMorphInfluences,
        Type::Vec4,
        count,
        index,
    )
}

/// `uniform( 1 ).onObjectUpdate( … getBaseInfluence( … ) )` — what `Morph.js`
/// assigns to its `morphBase` property, or, for
/// [`UniformSource::PreviousMorphBase`], what it scales `positionPrevious` by.
pub(crate) fn morph_base_uniform(source: UniformSource) -> NodeRef {
    uniform(source, Type::F32, UniformGroup::Object, None)
}

/// `geometry.setAttribute( name, new InstancedBufferAttribute( array, items ) )`
/// read back as `attribute( name, type )`.
///
/// three.js resolves the name through the geometry; here the data travels with
/// the node, because the node graph is built from the material and the renderer
/// has no attribute-name table. `item_size` is the stride in floats (the items
/// of one instance) and `offset` the component offset inside it, so several
/// views of one interleaved buffer share a single `stepMode: 'instance'` vertex
/// buffer — the same grouping `instance_matrix` uses above.
pub fn instanced_data_attribute(
    data: &Rc<Vec<f32>>,
    item_size: usize,
    offset: usize,
    ty: Type,
) -> NodeRef {
    instanced_buffer_attribute(&instanced_data_buffer(data, item_size), offset, ty)
}

/// `new InstancedInterleavedBuffer( array, stride, 1 )` — the buffer itself,
/// so that several `InterleavedBufferAttribute` views of it can be taken with
/// [`instanced_buffer_attribute`] and land in **one** `stepMode: 'instance'`
/// vertex buffer.
///
/// [`NodeProgram::vertex_buffers`](crate::nodes::NodeProgram::vertex_buffers)
/// groups on the buffer's `Rc` identity, so two `instanced_data_attribute`
/// calls over the same array are two buffers; a fat line's `instanceStart` and
/// `instanceEnd` have to be two views of one.
pub fn instanced_data_buffer(data: &Rc<Vec<f32>>, item_size: usize) -> Rc<InstanceBuffer> {
    let count = data.len().checked_div(item_size).unwrap_or(0);
    Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::Attribute(data.clone()),
        count,
        item_size,
        per_vertex: false,
    })
}

/// `instancedBufferAttribute( buffer, type, stride, offset )` — one view of a
/// buffer from [`instanced_data_buffer`]. `offset` is in components, not bytes.
pub fn instanced_buffer_attribute(buffer: &Rc<InstanceBuffer>, offset: usize, ty: Type) -> NodeRef {
    assert!(
        offset + ty.components() <= buffer.item_size,
        "three-rs: instanced attribute reads past the instance stride"
    );
    instanced_attribute(buffer, offset, ty)
}

// ---------------------------------------------------------------------------
// Fn()
// ---------------------------------------------------------------------------

/// `Fn( body )` with no layout: the body is inlined at every call site.
pub fn inline_fn(
    params: usize,
    ret: Type,
    body: impl Fn(&[NodeRef]) -> NodeRef + 'static,
) -> Rc<FnDef> {
    Rc::new(FnDef {
        name: None,
        params: vec![("", Type::Void); params],
        ret,
        layout: false,
        body: Box::new(body),
    })
}

/// `wgslFn( source )` / `wgslFn( source, includes )` — see
/// [`crate::nodes::code`]. Re-exported here because every other TSL entry
/// point lives in this module.
pub use crate::nodes::code::wgsl_fn;

/// A `wgslFn` as a *node*, which is the form another one's `includes` list
/// wants it in: three's `includes` is an array of nodes, and a nested
/// `wgslFn` is a `CodeNode` like any other.
pub fn code(def: &Rc<crate::nodes::code::CodeDef>) -> NodeRef {
    NodeRef::new(Node::Code(def.clone()))
}

/// Calling a `wgslFn` — `FunctionCallNode` with three's named-parameter form:
/// `getWGSLTextureSample( { tex, tex_sampler, uv } )`. The names are the ones
/// the WGSL declaration used, and the order they are given in does not matter.
///
/// # Panics
///
/// If a declared parameter has no argument, or an argument names a parameter
/// the declaration does not have. Three leaves the first as `undefined` and
/// generates a shader that will not compile; the port refuses at setup.
pub fn call_wgsl(def: &Rc<crate::nodes::code::CodeDef>, args: Vec<(&str, NodeRef)>) -> NodeRef {
    let ordered = def
        .params
        .iter()
        .map(|(name, _)| {
            args.iter()
                .find(|(given, _)| given == name)
                .map(|(_, node)| node.clone())
                .unwrap_or_else(|| {
                    panic!(
                        "three-rs: wgslFn `{}` has no argument for `{name}`",
                        def.name
                    )
                })
        })
        .collect();
    for (given, _) in &args {
        assert!(
            def.params.iter().any(|(name, _)| name == given),
            "three-rs: wgslFn `{}` has no parameter `{given}`",
            def.name
        );
    }
    NodeRef::new(Node::CodeCall {
        def: def.clone(),
        args: ordered,
    })
}

/// `Fn( body, layout )`: a real WGSL `fn` is emitted and called.
pub fn shader_fn(
    name: Option<&'static str>,
    params: Vec<(&'static str, Type)>,
    ret: Type,
    body: impl Fn(&[NodeRef]) -> NodeRef + 'static,
) -> Rc<FnDef> {
    Rc::new(FnDef {
        name,
        params,
        ret,
        layout: true,
        body: Box::new(body),
    })
}

/// `If( cond, () => { … } )` over a result var that was initialised first.
///
/// `pre` are the statements three.js emits ahead of the result var, `body` the
/// statements inside the block (the last of which assigns the result). The
/// node's value is the result var, so a second reference reuses it rather than
/// re-emitting the block.
pub(crate) fn if_node(
    pre: Vec<NodeRef>,
    result: NodeRef,
    cond: NodeRef,
    body: Vec<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::IfVar {
        pre,
        result,
        cond,
        body,
    })
}

/// `Fn( … )( args )` — a call to a [`FnDef`] built by [`inline_fn`] or
/// [`shader_fn`], inlined into the current flow or emitted as a real `fn`,
/// depending on the def's layout.
pub fn call(def: &Rc<FnDef>, args: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Call {
        def: def.clone(),
        args,
    })
}

// ---------------------------------------------------------------------------
// display / math node functions the ladder uses
// ---------------------------------------------------------------------------

/// `luminance( color )`, with the working (linear-sRGB) coefficients.
pub fn luminance(color: NodeRef) -> NodeRef {
    dot(color, vec3(0.2126, 0.7152, 0.0722))
}

lighting_var!(
    /// `workingLuminanceCoefficients` — `ColorAdjustment.js`: the working
    /// (linear-sRGB) luminance coefficients in a var of that name, written
    /// once per build at the first read. It is the default coefficients
    /// argument of [`grayscale`] and [`saturation`], whose layouts need a node
    /// the caller's flow owns.
    working_luminance_coefficients,
    "workingLuminanceCoefficients",
    vec3(0.2126, 0.7152, 0.0722)
);

/// `luminance( color, luminanceCoefficients )`.
pub fn luminance_with(color: NodeRef, luminance_coefficients: NodeRef) -> NodeRef {
    dot(color, luminance_coefficients)
}

/// `saturation( color, adjustment )` — `ColorAdjustment.js`, with the working
/// colour space's luminance coefficients.
pub fn saturation(color: NodeRef, adjustment: NodeRef) -> NodeRef {
    saturation_with(color, adjustment, working_luminance_coefficients())
}

/// `saturation( color, adjustment, luminanceCoefficients )` — ported verbatim
/// from `ColorAdjustment.js`: `adjustment.mix( luminance( color.rgb,
/// luminanceCoefficients ), color.rgb ).max( 0.0 )`, a real `fn` since three
/// gives it a layout. A `vec4` colour is narrowed to its `rgb` at the call.
pub fn saturation_with(
    color: NodeRef,
    adjustment: NodeRef,
    luminance_coefficients: NodeRef,
) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![
                    ("color", Type::Vec3),
                    ("adjustment", Type::F32),
                    ("luminanceCoefficients", Type::Vec3),
                ],
                Type::Vec3,
                |args| {
                    let (color, adjustment) = (args[0].clone(), args[1].clone());
                    adjustment
                        .mix(luminance_with(color.clone(), args[2].clone()), color)
                        .max(float(0.0))
                },
            )
        })
    });
    call(&def, vec![color, adjustment, luminance_coefficients])
}

/// `hue( color, adjustment )` — `ColorAdjustment.js`, a real `fn` since
/// three gives it a layout. A `vec4` colour is narrowed to its `rgb` at the
/// call.
pub fn hue(color: NodeRef, adjustment: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("adjustment", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, adjustment) = (args[0].clone(), args[1].clone());
                    let k = vec3(0.57735, 0.57735, 0.57735);
                    let cos_angle = adjustment.cos();
                    color
                        .mul(cos_angle.clone())
                        .add(
                            k.cross(color.clone())
                                .mul(adjustment.sin())
                                .add(k.mul(dot(k.clone(), color).mul(cos_angle.one_minus()))),
                        )
                        .max(float(0.0))
                },
            )
        })
    });
    call(&def, vec![color, adjustment])
}

/// `grayscale( color )` — `ColorAdjustment.js`, with the working colour
/// space's luminance coefficients.
pub fn grayscale(color: NodeRef) -> NodeRef {
    grayscale_with(color, working_luminance_coefficients())
}

/// `grayscale( color, luminanceCoefficients )` — `ColorAdjustment.js`:
/// `luminance( color.rgb, luminanceCoefficients )`, a real `fn`.
pub fn grayscale_with(color: NodeRef, luminance_coefficients: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("luminanceCoefficients", Type::Vec3)],
                Type::F32,
                |args| luminance_with(args[0].clone(), args[1].clone()),
            )
        })
    });
    call(&def, vec![color, luminance_coefficients])
}

/// `posterize( source, steps )` — `ColorAdjustment.js`:
/// `source.mul( steps ).floor().div( steps )`. A `Fn()` with no layout, so
/// inlined, and of `source`'s type.
pub fn posterize(source: NodeRef, steps: impl Into<NodeRef>) -> NodeRef {
    let steps = steps.into();
    source.mul(steps.clone()).floor().div(steps)
}

/// `blendOverlay( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `mix( base * 2 * blend, 1 - ( 1 - base ) * 2 * ( 1 - blend ),
/// step( 0.5, base ) )`.
pub fn blend_overlay(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    mix(
                        base.mul(float(2.0)).mul(blend.clone()),
                        base.one_minus()
                            .mul(float(2.0))
                            .mul(blend.one_minus())
                            .one_minus(),
                        step(float(0.5), base),
                    )
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendBurn( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `1 - min( 1, ( 1 - base ) / blend )`, darkening `base` by
/// `blend`.
pub fn blend_burn(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    math(
                        "min",
                        vec![float(1.0), base.one_minus().div(blend)],
                        Type::Vec3,
                    )
                    .one_minus()
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendDodge( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `min( base / ( 1 - blend ), 1 )`, lightening `base` by `blend`.
pub fn blend_dodge(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    base.div(blend.one_minus()).min(float(1.0))
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendScreen( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `1 - ( 1 - base ) * ( 1 - blend )`.
pub fn blend_screen(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    base.one_minus().mul(blend.one_minus()).one_minus()
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendColor( base, blend )` — `BlendModes.js`, a `vec4` `Fn()` with a
/// layout: `blend` over `base` as `THREE.NormalBlending` does, both with
/// non-premultiplied alpha.
pub fn blend_color(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("base", Type::Vec4), ("blend", Type::Vec4)],
                Type::Vec4,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    let out_alpha = blend.a().add(base.a().mul(blend.a().one_minus()));
                    vec4_join(vec![
                        blend
                            .rgb()
                            .mul(blend.a())
                            .add(base.rgb().mul(base.a()).mul(blend.a().one_minus()))
                            .div(out_alpha.clone()),
                        out_alpha,
                    ])
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `vibrance( color, adjustment )` — `ColorAdjustment.js`, a real `fn`:
/// saturation that leaves already-saturated colours alone. Three's
/// `adjustment` defaults to `float( 0 )`; pass it.
pub fn vibrance(color: NodeRef, adjustment: impl Into<NodeRef>) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("adjustment", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, adjustment) = (args[0].clone(), args[1].clone());
                    let average = color.x().add(color.y()).add(color.z()).div(float(3.0));
                    let mx = color.x().max(color.y().max(color.z()));
                    let amt = mx.sub(average).mul(adjustment).mul(float(-3.0));
                    mix(color, mx, amt).max(float(0.0))
                },
            )
        })
    });
    call(&def, vec![color, adjustment.into()])
}

/// `cdl( color, slope, offset, power, saturation, luminanceCoefficients )` —
/// `ColorAdjustment.js`, the ASC Color Decision List v1.2 grade, a real
/// `fn`. Three's defaults are `slope = vec3( 1 )`, `offset = vec3( 0 )`,
/// `power = vec3( 1 )`, `saturation = float( 1 )` and the Rec. 709
/// coefficients `vec3( 0.2126, 0.7152, 0.0722 )`; pass them.
pub fn cdl(
    color: NodeRef,
    slope: NodeRef,
    offset: NodeRef,
    power: NodeRef,
    saturation: impl Into<NodeRef>,
    luminance_coefficients: NodeRef,
) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![
                    ("color", Type::Vec4),
                    ("slope", Type::Vec3),
                    ("offset", Type::Vec3),
                    ("power", Type::Vec3),
                    ("saturation", Type::F32),
                    ("luminanceCoefficients", Type::Vec3),
                ],
                Type::Vec4,
                |args| {
                    let (color, slope, offset) =
                        (args[0].clone(), args[1].clone(), args[2].clone());
                    let (power, saturation) = (args[3].clone(), args[4].clone());
                    let luma = color.rgb().dot(args[5].clone());
                    let v = to_assignable(color.rgb().mul(slope).add(offset).max(float(0.0)));
                    let pv = v.clone().pow(power);
                    let channel = |c: &'static str| {
                        if_then(
                            v.swizzle(c).greater_than(0.0),
                            vec![v.swizzle(c).assign(pv.swizzle(c))],
                        )
                    };
                    let statements = vec![
                        channel("x"),
                        channel("y"),
                        channel("z"),
                        v.assign(
                            luma.clone()
                                .add(v.clone().sub(luma).mul(saturation))
                                .max(float(0.0)),
                        ),
                    ];
                    block(statements, vec4_join(vec![v.rgb(), color.a()]))
                },
            )
        })
    });
    call(
        &def,
        vec![
            color,
            slope,
            offset,
            power,
            saturation.into(),
            luminance_coefficients,
        ],
    )
}

/// `oscSine( t )` — `Oscillators.js`: `t.add( 0.75 ).mul( PI2 ).sin().mul( 0.5 ).add( 0.5 )`.
pub fn osc_sine(t: NodeRef) -> NodeRef {
    t.add(float(0.75))
        .mul(float(std::f64::consts::TAU))
        .sin()
        .mul(float(0.5))
        .add(float(0.5))
}

/// `sRGBTransferOETF` — `ColorSpaceFunctions.js`, emitted as a real `fn`.
pub fn srgb_transfer_oetf(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec3)], Type::Vec3, |args| {
                let color = args[0].clone();
                mix(
                    color
                        .pow(float(0.41666))
                        .mul(float(1.055))
                        .sub(float(0.055)),
                    color.mul(float(12.92)),
                    color.less_than_equal(float(0.0031308)).to(Type::Vec3),
                )
            })
        })
    });
    call(&def, vec![color])
}

/// `linearToneMapping` — `ToneMappingFunctions.js`. The cheapest of the three:
/// exposure and a clamp, and nothing else.
pub fn linear_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    args[0]
                        .clone()
                        .mul(args[1].clone())
                        .clamp(float(0.0), float(1.0))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `cineonToneMapping` — `ToneMappingFunctions.js`, emitted as a real `fn`:
/// Hejl and Burgess-Dawson's filmic operator, gamma 2.2 baked in.
pub fn cineon_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let color = args[0]
                        .clone()
                        .mul(args[1].clone())
                        .sub(float(0.004))
                        .max(float(0.0));
                    let a = color
                        .clone()
                        .mul(color.clone().mul(float(6.2)).add(float(0.5)));
                    let b = color
                        .clone()
                        .mul(color.mul(float(6.2)).add(float(1.7)))
                        .add(float(0.06));
                    a.div(b).pow(float(2.2))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `sRGBTransferEOTF` — `ColorSpaceFunctions.js`, emitted as a real `fn`. The
/// inverse of [`srgb_transfer_oetf`]: sRGB in, working (linear-sRGB) out.
pub fn srgb_transfer_eotf(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec3)], Type::Vec3, |args| {
                let color = args[0].clone();
                mix(
                    color
                        .mul(float(0.9478672986))
                        .add(float(0.0521327014))
                        .pow(float(2.4)),
                    color.mul(float(0.0773993808)),
                    color.less_than_equal(float(0.04045)).to(Type::Vec3),
                )
            })
        })
    });
    call(&def, vec![color])
}

/// `colorSpaceToWorking( node, SRGBColorSpace )` — `ColorSpaceNode.setup()`'s
/// `SRGBTransfer` branch: `vec4( sRGBTransferEOTF( node.rgb ), node.a )`.
pub fn srgb_to_working(color: NodeRef) -> NodeRef {
    vec4_join(vec![srgb_transfer_eotf(color.rgb()), color.a()])
}

/// `packNormalToRGB( node )` — `Packing.js`: `node * 0.5 + 0.5`, the
/// convention that puts a unit direction in a colour.
pub fn pack_normal_to_rgb(node: NodeRef) -> NodeRef {
    node.mul(float(0.5)).add(float(0.5))
}

/// `reinhardToneMapping` — `ToneMappingFunctions.js`, emitted as a real `fn`.
pub fn reinhard_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    // `color = color.mul( exposure )`, a var because it is
                    // read twice.
                    let color = args[0].clone().mul(args[1].clone());
                    color
                        .clone()
                        .div(color.add(float(1.0)))
                        .clamp(float(0.0), float(1.0))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `dither( color )` — `three.js/src/nodes/display/DitherFunctions.js`: a
/// little screen-space noise on a `vec4`'s colour, within half an 8-bit step
/// either way, so a smooth gradient does not band. For the final colour, right
/// before it is written to an 8-bit target; `Renderer::dithering` puts it
/// there.
pub fn dither(color: impl Into<NodeRef>) -> NodeRef {
    let color = color.into();
    let noise = fract(
        dot(vec2(171.0, 231.0), frag_coord().xy())
            .to(Type::Vec3)
            .div(vec3(103.0, 71.0, 97.0)),
    )
    .sub(0.5)
    .div(255.0);
    vec4_join(vec![color.rgb().add(noise), color.a()])
}

/// `premultiplyAlpha` — `PremultiplyAlphaFunctions.js`.
pub fn premultiply_alpha(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec4)], Type::Vec4, |args| {
                let color = args[0].clone();
                vec4_join(vec![color.rgb().mul(color.a()), color.a()])
            })
        })
    });
    call(&def, vec![color])
}

/// `unpremultiplyAlpha` — `PremultiplyAlphaFunctions.js`.
pub fn unpremultiply_alpha(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec4)], Type::Vec4, |args| {
                let color = args[0].clone();
                color.a().equal(float(0.0)).select(
                    vec4(0.0, 0.0, 0.0, 0.0),
                    vec4_join(vec![color.rgb().div(color.a().to(Type::Vec3)), color.a()]),
                )
            })
        })
    });
    call(&def, vec![color])
}

// ---------------------------------------------------------------------------
// statements (`Fn()` bodies, `Loop()`, `If()`, `Discard()`)
// ---------------------------------------------------------------------------

/// A sequence of statements followed by the value they produce — what an
/// inlined `Fn()` whose body uses `toVar()` / `assign()` amounts to.
pub fn block(statements: Vec<NodeRef>, result: NodeRef) -> NodeRef {
    NodeRef::new(Node::Block { statements, result })
}

/// `Loop( count, ( { i } ) => { … } )`. `body` is called with the loop index.
pub fn loop_n(
    name: &'static str,
    count: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::I32,
    });
    let opened = Origin::now().time;
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: None,
        count,
        index,
        condition: "<",
        update: None,
        body,
        opened,
    })
}

/// `Loop( { start, end }, ( { i } ) => { … } )` — the two-bounded form.
///
/// Three.js writes the start into the loop header exactly as the node builds,
/// so a `start` of `halfSamples.negate()` becomes
/// `for ( var i : i32 = i32( ( - nodeVar1 ) ); i < i32( nodeVar1 ); i ++ )`
/// and not a rebased `0`. Both bounds are the caller's to cast: the loop index
/// is `i32` whatever the bounds' own type is.
pub fn loop_range(
    name: &'static str,
    start: NodeRef,
    end: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::I32,
    });
    let opened = Origin::now().time;
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        condition: "<",
        update: None,
        index,
        body,
        opened,
    })
}

/// `Loop( { start, end, type, condition, name }, ( { i } ) => { … } )` — the
/// full options object.
///
/// `ty` is the index type: `Type::I32` (three's default `'int'`) or
/// `Type::F32` (`type: 'float'`, `hashBlur`'s), which three writes as
/// `for ( var i : f32 = 0.0; i < 45.0; i += 1. )`. `condition` is the
/// comparison, `"<"` by default and `"<="` in `boxBlur`.
pub fn loop_options(
    name: &'static str,
    ty: Type,
    start: NodeRef,
    end: NodeRef,
    condition: &'static str,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param { name, ty });
    let opened = Origin::now().time;
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        index,
        condition,
        update: None,
        body,
        opened,
    })
}

/// `Loop( { start, end, type, condition, name, update }, ( { i } ) => { … } )`
/// with a string `update`, which three writes after the index as it stands:
/// `"<<= shift"` makes the loop's step `i <<= shift`. The variables it names
/// are the caller's to declare.
pub fn loop_options_update(
    name: &'static str,
    ty: Type,
    start: NodeRef,
    end: NodeRef,
    condition: &'static str,
    update: &'static str,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param { name, ty });
    let opened = Origin::now().time;
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        index,
        condition,
        update: Some(LoopUpdate::Text(update)),
        body,
        opened,
    })
}

/// `Loop( condition, () => { … } )` — a `bool` node instead of a count is a
/// `while ( condition )`, which has no index.
pub fn loop_while(condition: NodeRef, body: impl FnOnce() -> Vec<NodeRef>) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name: "",
        ty: Type::Bool,
    });
    let opened = Origin::now().time;
    let body = body();
    NodeRef::new(Node::Loop {
        start: None,
        count: condition,
        index,
        condition: "<",
        update: None,
        body,
        opened,
    })
}

/// `Loop( { type: 'float', start, end, update }, () => { … } )` — a float
/// index stepped by `update`: `for ( var i : f32 = start; i < end; i +=
/// update )`. `RaymarchingBox` is the one user.
pub fn loop_float(
    name: &'static str,
    start: NodeRef,
    end: NodeRef,
    update: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::F32,
    });
    let opened = Origin::now().time;
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        index,
        condition: "<",
        update: Some(LoopUpdate::Step(update)),
        body,
        opened,
    })
}

/// `Break()` — out of the innermost `Loop`.
pub fn break_loop() -> NodeRef {
    NodeRef::new(Node::Break)
}

/// `Continue()` — on to the next iteration of the innermost `Loop`.
pub fn continue_loop() -> NodeRef {
    NodeRef::new(Node::Continue)
}

/// `If( cond, () => { … } )`.
pub fn if_then(cond: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body: Vec::new(),
    })
}

/// `If( cond, () => { … } ).Else( () => { … } )`.
pub fn if_else(cond: NodeRef, body: Vec<NodeRef>, else_body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body,
    })
}

/// `If( cond, … ).ElseIf( other, … )`.
///
/// `StackNode.ElseIf()` is `this.Else( () => If( other, … ) )`, so the second
/// condition is a whole nested `If` inside the else block and the generated
/// WGSL is a nested `if`/`else` rather than an `else if`. Reproducing that
/// shape is the point — three's own dumps have the nesting.
pub fn if_else_if(
    cond: NodeRef,
    body: Vec<NodeRef>,
    other: NodeRef,
    other_body: Vec<NodeRef>,
) -> NodeRef {
    if_else(cond, body, vec![if_then(other, other_body)])
}

/// `return value;` inside a `Fn()` body — the statement an early-out `If(
/// cond, () => { return x; } )` compiles to.
pub fn return_statement(value: NodeRef) -> NodeRef {
    NodeRef::new(Node::Return { value: Some(value) })
}

/// `Return()` — a bare `return;`. In a compute kernel it ends the invocation:
/// `If( isFixed, () => { Return(); } )` skips one index.
pub fn return_void() -> NodeRef {
    NodeRef::new(Node::Return { value: None })
}

/// `Discard()`.
pub fn discard() -> NodeRef {
    NodeRef::new(Node::Discard)
}

/// `Discard( condition )` — `NodeMaterial.setupDiscard()`'s
/// `If( cond.not(), () => Discard() )`.
pub fn discard_if(cond: NodeRef) -> NodeRef {
    if_then(cond.not(), vec![discard()])
}

/// WGSL's `select( falseValue, trueValue, condition )` builtin, which is what
/// MaterialX's `mx_select` / `mx_negate_if` emit.
pub fn wgsl_select(f: NodeRef, t: NodeRef, cond: NodeRef) -> NodeRef {
    let ty = t.ty();
    math("select", vec![f, t, cond], ty)
}

/// `step( edge, x )`.
pub fn step(edge: impl Into<NodeRef>, x: impl Into<NodeRef>) -> NodeRef {
    math_node("step", vec![edge.into(), x.into()])
}

/// `uint( x )`.
pub fn uint(v: u32) -> NodeRef {
    constant(Type::U32, vec![v as f64])
}

// ---------------------------------------------------------------------------
// shadows (`ShadowBaseNode`, `ShadowNode`, `ShadowFilterNode`)
// ---------------------------------------------------------------------------

prop!(
    /// `shadowPositionWorld` — `property( 'vec3', 'shadowPositionWorld' )`,
    /// assigned by `ShadowBaseNode.setupShadowPosition()` once per shadow.
    shadow_position_world,
    "shadowPositionWorld",
    Type::Vec3
);
/// `cameraViewMatrix.transformDirection( dir )` —
/// `MathNode.TRANSFORM_DIRECTION`: `normalize( ( m * vec4( dir, 0 ) ).xyz )`.
/// Spelt out because the port's `mul` pads a `mat4 * vec3` with `1.0`.
pub fn transform_direction(matrix: NodeRef, dir: NodeRef) -> NodeRef {
    matrix
        .mul(vec4_join(vec![dir, float(0.0)]))
        .xyz()
        .normalize()
}

/// `lightTargetDirection( light )` — `Lights.js`.
pub fn light_target_direction(index: usize) -> NodeRef {
    transform_direction(
        camera_view_matrix(),
        light_world_position(index).sub(light_target_position(index)),
    )
}

/// `texture( depthTexture, uv ).compare( z )` — `ShadowFilterNode`'s
/// `depthCompare`, which lowers to `textureSampleCompare`.
pub fn shadow_map_compare(map: &DepthTexture, coord: NodeRef, z: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::Compare(z),
        Type::F32,
    )
}

/// `texture( depthTexture, uv ).depth( layer ).compare( z )` —
/// [`shadow_map_compare`] on one layer of a depth array texture
/// ([`DepthTexture::new_array`]). A layer that is not an `int` is cast to one.
pub fn shadow_map_compare_layer(
    map: &DepthTexture,
    coord: NodeRef,
    layer: NodeRef,
    z: NodeRef,
) -> NodeRef {
    assert!(
        map.is_array(),
        "three-rs: shadow_map_compare_layer needs a depth array texture"
    );
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::CompareLayer(layer, z),
        Type::F32,
    )
}

/// `interleavedGradientNoise( position )` — `PostProcessingUtils.js`.
pub fn interleaved_gradient_noise(position: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("position", Type::Vec2)], Type::F32, |args| {
                float(52.9829189)
                    .mul(dot(args[0].clone(), vec2(0.06711056, 0.00583715)).fract())
                    .fract()
            })
        })
    });
    call(&def, vec![position])
}

/// `vogelDiskSample( sampleIndex, samplesCount, phi )` —
/// `PostProcessingUtils.js`.
pub fn vogel_disk_sample(sample_index: NodeRef, samples_count: NodeRef, phi: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![
                    ("sampleIndex", Type::I32),
                    ("samplesCount", Type::I32),
                    ("phi", Type::F32),
                ],
                Type::Vec2,
                |args| {
                    let (index, count, phi) = (args[0].clone(), args[1].clone(), args[2].clone());
                    // `goldenAngle = 2π * ( 2 - φ )`.
                    let theta = index
                        .clone()
                        .to(Type::F32)
                        .mul(float(2.399963229728653))
                        .add(phi);
                    let r = index
                        .to(Type::F32)
                        .add(float(0.5))
                        .div(count.to(Type::F32))
                        .sqrt();
                    vec2_join(vec![theta.cos(), theta.sin()]).mul(r)
                },
            )
        })
    });
    call(&def, vec![sample_index, samples_count, phi])
}

/// `RRTAndODTFit( color )` — `ToneMappingFunctions.js`, the fit
/// [`aces_filmic_tone_mapping`] calls; a real `fn`.
fn rrt_and_odt_fit(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec3)], Type::Vec3, |args| {
                let color = args[0].clone();
                let a = color
                    .mul(color.add(float(0.0245786)))
                    .sub(float(0.000090537));
                let b = color
                    .mul(color.mul(float(0.983729)).add(float(0.432951)))
                    .add(float(0.238081));
                a.div(b)
            })
        })
    });
    call(&def, vec![color])
}

/// `acesFilmicToneMapping( color, exposure )` —
/// `ToneMappingFunctions.js`, emitted as a real `fn`.
pub fn aces_filmic_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, exposure) = (args[0].clone(), args[1].clone());
                    // sRGB → ACEScg, with three.js' `/ 0.6` pre-exposure.
                    let input = constant(
                        Type::Mat3,
                        vec![
                            0.59719, 0.076, 0.0284, //
                            0.35458, 0.90834, 0.13383, //
                            0.04823, 0.01566, 0.83777,
                        ],
                    );
                    let output = constant(
                        Type::Mat3,
                        vec![
                            1.60475, -0.10208, -0.00327, //
                            -0.53108, 1.10813, -0.07276, //
                            -0.07367, -0.00605, 1.07602,
                        ],
                    );
                    let c = input.mul(color.mul(exposure).div(float(0.6)));
                    output.mul(rrt_and_odt_fit(c)).saturate()
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `agxDefaultContrastApprox( x )` — `ToneMappingFunctions.js`, the
/// polynomial [`agx_tone_mapping`] calls; a real `fn` with three `toVar()`s.
fn agx_default_contrast_approx(x: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("x", Type::Vec3)], Type::Vec3, |args| {
                let x = to_var(None, args[0].clone());
                let x2 = to_var(None, x.mul(x.clone()));
                let x4 = to_var(None, x2.mul(x2.clone()));
                let contrast = float(15.5)
                    .mul(x4.mul(x2.clone()))
                    .sub(float(40.14).mul(x4.mul(x.clone())))
                    .add(
                        float(31.96)
                            .mul(x4.clone())
                            .sub(float(6.868).mul(x2.mul(x.clone())))
                            .add(
                                float(0.4298)
                                    .mul(x2.clone())
                                    .add(float(0.1191).mul(x.clone()).sub(float(0.00232))),
                            ),
                    );
                block(vec![x, x2, x4], contrast)
            })
        })
    });
    call(&def, vec![x])
}

/// `agxToneMapping( color, exposure )` — `ToneMappingFunctions.js`' AgX,
/// emitted as a real `fn`.
///
/// The matrices are `mat3( vec3, vec3, vec3 )` — columns — and are written
/// out column by column, as the WGSL prints them. The first and last are
/// `LINEAR_SRGB_TO_LINEAR_REC2020` and its inverse from `ColorSpaceFunctions`.
pub fn agx_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, exposure) = (args[0].clone(), args[1].clone());
                    let srgb_to_rec2020 = constant(
                        Type::Mat3,
                        vec![
                            0.6274, 0.0691, 0.0164, //
                            0.3293, 0.9195, 0.088, //
                            0.0433, 0.0113, 0.8956,
                        ],
                    );
                    let inset = constant(
                        Type::Mat3,
                        vec![
                            0.856627153315983,
                            0.137318972929847,
                            0.11189821299995,
                            0.0951212405381588,
                            0.761241990602591,
                            0.0767994186031903,
                            0.0482516061458583,
                            0.101439036467562,
                            0.811302368396859,
                        ],
                    );
                    let outset = constant(
                        Type::Mat3,
                        vec![
                            1.1271005818144368,
                            -0.1413297634984383,
                            -0.14132976349843826,
                            -0.11060664309660323,
                            1.157823702216272,
                            -0.11060664309660294,
                            -0.016493938717834573,
                            -0.016493938717834257,
                            1.2519364065950405,
                        ],
                    );
                    let rec2020_to_srgb = constant(
                        Type::Mat3,
                        vec![
                            1.6605, -0.1246, -0.0182, //
                            -0.5876, 1.1329, -0.1006, //
                            -0.0728, -0.0083, 1.1187,
                        ],
                    );
                    let min_ev = || float(-12.47393);
                    let max_ev = float(4.026069);

                    let colortone = to_var(None, color);
                    block(
                        vec![
                            colortone.assign(colortone.mul(exposure)),
                            colortone.assign(srgb_to_rec2020.mul(colortone.clone())),
                            colortone.assign(inset.mul(colortone.clone())),
                            colortone.assign(max(colortone.clone(), float(1e-10))),
                            colortone.assign(log2(colortone.clone())),
                            colortone.assign(colortone.sub(min_ev()).div(max_ev.sub(min_ev()))),
                            colortone.assign(colortone.clamp(0.0, 1.0)),
                            colortone.assign(agx_default_contrast_approx(colortone.clone())),
                            colortone.assign(outset.mul(colortone.clone())),
                            colortone.assign(
                                max(vec3(0.0, 0.0, 0.0), colortone.clone())
                                    .pow(vec3(2.2, 2.2, 2.2)),
                            ),
                            colortone.assign(rec2020_to_srgb.mul(colortone.clone())),
                            colortone.assign(colortone.clamp(0.0, 1.0)),
                        ],
                        colortone,
                    )
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `neutralToneMapping( color, exposure )` — `ToneMappingFunctions.js`'
/// Khronos PBR Neutral, emitted as a real `fn`.
///
/// `StartCompression` is `0.8 - 0.04`; three.js prints the double as `0.76`,
/// and `0.76f32` is the same float, so the literal is written out.
pub fn neutral_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                None,
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let start_compression = || float(0.76);
                    let desaturation = float(0.15);
                    // `color = color.mul( exposure )` — reassigned twice
                    // below, so it is a var, not a temp.
                    let color = to_var(None, args[0].clone().mul(args[1].clone()));
                    let x = color.x().min(color.y().min(color.z()));
                    let offset = x
                        .less_than(float(0.08))
                        .select(x.sub(float(6.25).mul(x.mul(x.clone()))), float(0.04));
                    let peak = color.x().max(color.y().max(color.z()));
                    let d = float(1.0).sub(start_compression());
                    let new_peak =
                        float(1.0).sub(d.mul(d.clone()).div(peak.add(d.sub(start_compression()))));
                    let g = float(1.0).sub(
                        float(1.0)
                            .div(desaturation.mul(peak.sub(new_peak.clone())).add(float(1.0))),
                    );
                    block(
                        vec![
                            color.assign(color.sub(offset)),
                            // `If( peak.lessThan( StartCompression ), () => {
                            // return color; } )`.
                            if_statement(
                                peak.less_than(start_compression()),
                                vec![return_statement(color.clone())],
                            ),
                            color.assign(color.mul(new_peak.div(peak))),
                        ],
                        mix(color, new_peak.to(Type::Vec3), g),
                    )
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_type_follows_threes_format_mapping() {
        use wgpu::TextureFormat as F;
        let cases = [
            (F::R8Unorm, Type::F32),
            (F::R16Float, Type::F32),
            (F::R32Float, Type::F32),
            (F::R32Uint, Type::U32),
            (F::R32Sint, Type::I32),
            (F::Rg16Float, Type::Vec2),
            (F::Rg32Uint, Type::UVec2),
            (F::Rgba8Unorm, Type::Vec4),
            (F::Rgba16Uint, Type::UVec4),
            (F::Depth32Float, Type::F32),
            (F::Depth24PlusStencil8, Type::F32),
            // One- and two-channel in wgpu, `vec4` in three.
            (F::Bc4RUnorm, Type::Vec4),
            (F::Bc4RSnorm, Type::Vec4),
            (F::Bc5RgUnorm, Type::Vec4),
            (F::EacR11Unorm, Type::Vec4),
            (F::EacR11Snorm, Type::Vec4),
            (F::EacRg11Unorm, Type::Vec4),
        ];
        for (format, ty) in cases {
            assert_eq!(texture_type_for_format(format), ty, "{format:?}");
        }
    }

    #[test]
    fn a_swizzle_of_a_scalar_splats_it() {
        let s = float(0.5);
        // `.x` / `.y` on a float is the float: three ignores the components.
        assert!(matches!(s.x().node(), Node::Const { .. }));
        assert_eq!(s.y().ty(), Type::F32);
        assert!(matches!(s.y().node(), Node::Const { .. }));
        // `.xyz` is a vec3, splatted when it is generated.
        assert_eq!(s.xyz().ty(), Type::Vec3);
        assert_eq!(s.xyz().x().ty(), Type::F32);
    }

    #[test]
    fn operators_promote_the_component_type() {
        let p = |name, ty| property(name, ty);
        let (f, i, u, b) = (
            p("f", Type::F32),
            p("i", Type::I32),
            p("u", Type::U32),
            p("b", Type::Bool),
        );
        assert_eq!(i.mul(&f).ty(), Type::F32);
        assert_eq!(u.add(&i).ty(), Type::I32);
        assert_eq!(b.add(&u).ty(), Type::U32);
        assert_eq!(p("iv", Type::IVec3).mul(&f).ty(), Type::Vec3);
        assert_eq!(f.mul(p("uv", Type::UVec2)).ty(), Type::Vec2);
        // An explicit `float()` promotes; a bare number does not.
        assert_eq!(i.mul(float(2.0)).ty(), Type::F32);
        assert_eq!(i.mul(2.5).ty(), Type::I32);
        assert_eq!(f.mul(2).ty(), Type::F32);
        // Unless it does not fit.
        assert_eq!(u.add(-1.0).ty(), Type::I32);
        assert_eq!(u.add(-3e9).ty(), Type::F32);
        assert_eq!(i.add(3e9).ty(), Type::F32);
        assert_eq!(u.add(3e9).ty(), Type::U32);
        // Bare numbers alone, or with a bool, are floats.
        assert_eq!(b.add(1).ty(), Type::F32);
        assert_eq!(NodeRef::from(1).add(2).ty(), Type::F32);
        // Integer operators follow the left operand.
        assert_eq!(f.bit_and(&u).ty(), Type::I32);
        assert_eq!(u.shift_left(&i).ty(), Type::U32);
        // A matrix with any scalar stays the matrix.
        assert_eq!(p("m", Type::Mat3).mul(&i).ty(), Type::Mat3);
        assert_eq!(i.mul(p("m", Type::Mat3)).ty(), Type::Mat3);
        assert_eq!(p("m", Type::Mat4).mul(p("v", Type::Vec3)).ty(), Type::Vec4);
    }

    #[test]
    fn math_methods_promote_their_operands() {
        let (f, i, u) = (
            property("f", Type::F32),
            property("i", Type::I32),
            property("u", Type::U32),
        );
        let iv = property("iv", Type::IVec3);
        assert_eq!(i.max(&f).ty(), Type::F32);
        assert_eq!(u.min(&i).ty(), Type::I32);
        assert_eq!(i.clamp(0, 10).ty(), Type::I32);
        assert_eq!(i.max(&iv).ty(), Type::IVec3);
        assert_eq!(iv.abs().ty(), Type::IVec3);
        // Methods only defined for floats convert whatever they are given.
        assert_eq!(i.sin().ty(), Type::F32);
        assert_eq!(iv.floor().ty(), Type::Vec3);
        assert_eq!(u.pow(2).ty(), Type::F32);
        assert_eq!(mix(0.0, 1.0, vec3(0.0, 0.5, 1.0)).ty(), Type::Vec3);
    }

    #[test]
    fn nested_override_nodes_merge() {
        let (outer, inner) = (float(1.0), float(2.0));
        let first = OverrideNodes {
            position_view: Some(outer.clone()),
            normal_view: Some(outer.clone()),
            ..Default::default()
        };
        let second = OverrideNodes {
            normal_view: Some(inner.clone()),
            ..Default::default()
        };
        let key =
            |pick: fn(&OverrideNodes) -> &Option<NodeRef>| override_node(pick).map(|n| n.key());
        with_override_nodes(Some(&first), || {
            with_override_nodes(Some(&second), || {
                assert_eq!(key(|o| &o.position_view), Some(outer.key()));
                assert_eq!(key(|o| &o.normal_view), Some(inner.key()));
            });
            with_override_nodes(None, || {
                assert_eq!(key(|o| &o.normal_view), Some(outer.key()));
            });
            assert_eq!(key(|o| &o.normal_view), Some(outer.key()));
        });
        assert_eq!(key(|o| &o.normal_view), None);
    }
}
