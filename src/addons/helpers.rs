//! Ports of `three.js/examples/jsm/helpers/`, `TextureHelperGPU.js` aside
//! (see [`texture_helper`](crate::addons::texture_helper)). r188 reduced
//! `LightProbeHelperGPU.js` to a stub when it removed `LightProbe` from the
//! renderers.
//!
//! They have the shape, and share the divergences, of the core helpers: see
//! [`crate::helpers`]. `tests/helpers_core.rs` compares those that need no
//! renderer with three's own.

use std::rc::Rc;

use crate::addons::lighting::LightProbeGrid;
use crate::core::{BufferAttribute, BufferGeometry, ObjectRef};
use crate::geometries::sphere_geometry;
use crate::lights::evaluate_grid_irradiance;
use crate::materials::{LineBasicNodeMaterial, MeshBasicNodeMaterial, Side};
use crate::math::{Color, Matrix4, Vector3};
use crate::nodes::node::Type;
use crate::nodes::tsl::{attribute, float, normal_world, texture_3d, uniform_value, vec4_join};
use crate::objects::{InstancedBufferAttribute, InstancedMesh, Line, Mesh};
use crate::utils::warn_once;

mod animation_path_helper;
mod octree_helper;
mod rapier_helper;
mod vertex_normals_helper;
mod vertex_tangents_helper;
mod view_helper;

pub use animation_path_helper::{AnimationPathHelper, AnimationPathHelperOptions};
pub use octree_helper::OctreeHelper;
pub use rapier_helper::{DebugRenderBuffers, RapierHelper};
pub use vertex_normals_helper::VertexNormalsHelper;
pub use vertex_tangents_helper::VertexTangentsHelper;
pub use view_helper::{ViewHelper, ViewHelperLabelStyle, ViewHelperLocation};

/// Gives the `LineSegments` `node` a new geometry of `vertices`, three floats
/// each, and `colors`, four each.
///
/// The renderer cannot bind an empty vertex buffer, so with no vertices the
/// geometry has one segment of no length and a draw range that leaves it out,
/// where three's has empty attributes or none.
fn set_segments(node: &ObjectRef, mut vertices: Vec<f32>, mut colors: Option<Vec<f32>>) {
    let mut geometry = BufferGeometry::new();
    if vertices.is_empty() {
        vertices = vec![0.0; 6];
        colors = colors.map(|_| vec![0.0; 8]);
        geometry.draw_range.count = Some(0);
    }
    geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
    if let Some(colors) = colors {
        geometry.set_attribute("color", BufferAttribute::new(colors, 4));
    }

    node.borrow_mut()
        .line_mut()
        .expect("three-rs: the helper's node is the LineSegments it was made as")
        .geometry = Rc::new(geometry);
}

/// `class LightProbeHelper extends Mesh`. It used to draw a sphere shaded by
/// a probe's irradiance; since three.js r188 it is an empty, invisible mesh
/// that keeps the two fields.
#[deprecated(
    note = "three.js r188 removed `LightProbeHelper`; it draws nothing, as does the `LightProbe` \
            it stood for"
)]
pub struct LightProbeHelper {
    /// The `Mesh` itself, `visible = false`.
    pub node: ObjectRef,
    /// `this.lightProbe`.
    pub light_probe: ObjectRef,
    /// `this.size`.
    pub size: f64,
}

#[allow(deprecated)] // the deprecated type's own methods
impl LightProbeHelper {
    /// `new LightProbeHelper( lightProbe, size = 1 )`.
    pub fn new(light_probe: &ObjectRef, size: f64) -> Self {
        warn_once(
            "LightProbeHelper: \"LightProbeHelper\" has been removed. Use \
             \"LightProbeGridHelper\" instead.",
        );

        // `super()` — `Mesh`'s own default geometry and material.
        let node = Mesh::new(Rc::new(BufferGeometry::new()), MeshBasicNodeMaterial::new());
        {
            let mut object = node.borrow_mut();
            object.object_type = "LightProbeHelper";
            object.visible = false;
        }

        Self {
            node,
            light_probe: light_probe.clone(),
            size,
        }
    }
}

/// `class LightProbeGridHelper extends InstancedMesh`: a sphere at each probe
/// of a [`LightProbeGrid`], shaded with the irradiance the probe holds.
pub struct LightProbeGridHelper {
    /// The `InstancedMesh` itself: what is added to the scene and hidden.
    pub node: ObjectRef,
    /// `this.probes`; call [`update`](Self::update) after changing it.
    pub probes: LightProbeGrid,
    sphere_size: f64,
}

impl LightProbeGridHelper {
    /// `new LightProbeGridHelper( probes )`, with spheres of radius 0.12.
    pub fn new(probes: &LightProbeGrid) -> Self {
        Self::with_sphere_size(probes, 0.12)
    }

    /// `new LightProbeGridHelper( probes, sphereSize )`.
    pub fn with_sphere_size(probes: &LightProbeGrid, sphere_size: f64) -> Self {
        let node = InstancedMesh::new(
            Rc::new(BufferGeometry::new()),
            MeshBasicNodeMaterial::new(),
            0,
        );
        node.borrow_mut().object_type = "LightProbeGridHelper";
        let helper = Self {
            node,
            probes: probes.clone(),
            sphere_size,
        };
        helper.update();
        helper
    }

    /// `update()`: places the spheres on the probes of
    /// [`probes`](Self::probes) and shades them from its atlas. Needed after
    /// changing `probes` or moving the grid; a new bake into the same grid
    /// shows by itself.
    ///
    /// Three keeps one material and swaps the texture its node names. A
    /// texture node is fixed to its texture here, so the material is made
    /// again.
    pub fn update(&self) {
        let (nx, ny, nz) = self.probes.resolution();
        let count = (nx * ny * nz) as usize;

        let mut uvw = Vec::with_capacity(count * 3);
        let mut matrices = Vec::with_capacity(count);
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    // Texel centers, as `LightProbeGridNode` maps them.
                    for (index, side) in [(ix, nx), (iy, ny), (iz, nz)] {
                        uvw.push(((f64::from(index) + 0.5) / f64::from(side)) as f32);
                    }
                    let position = self.probes.get_probe_position(ix, iy, iz);
                    let mut matrix = Matrix4::identity();
                    matrix.make_translation(position.x, position.y, position.z);
                    matrices.push(matrix);
                }
            }
        }

        let mut geometry = sphere_geometry(self.sphere_size, 16, 16);
        geometry.set_attribute("instanceUVW", BufferAttribute::new_instanced(uvw, 3));

        let resolution = uniform_value(Type::Vec3, vec![nx.into(), ny.into(), nz.into()]);
        let mut material = MeshBasicNodeMaterial::new();
        material.color_node = Some(vec4_join(vec![
            evaluate_grid_irradiance(
                &texture_3d(&self.probes.texture(), float(0.0)),
                attribute("instanceUVW", Type::Vec3),
                resolution,
                normal_world(),
            ),
            float(1.0),
        ]));

        let mut object = self.node.borrow_mut();
        let mesh = object
            .payload
            .instanced_mesh_mut()
            .expect("three-rs: the helper's node is the InstancedMesh it was made as");
        mesh.mesh.geometry = Rc::new(geometry);
        mesh.mesh.material = Some(material);
        if mesh.count != count {
            mesh.count = count;
            mesh.instance_matrix = InstancedBufferAttribute::new(vec![0.0; count * 16], 16);
        }
        for (index, matrix) in matrices.iter().enumerate() {
            mesh.set_matrix_at(index, matrix);
        }
        mesh.bounding_sphere = None;
    }
}

/// `class RectAreaLightHelper extends Line` — the light's outline, and under
/// it a panel in the light's colour that shows only from the side the light
/// shines towards. Add it to the scene, not to the light.
///
/// # The `updateMatrixWorld` override
///
/// Three takes the size, colour and pose from the light in an
/// `updateMatrixWorld()` override, which the port's traversal cannot call, so
/// it is [`update_matrix_world`](Self::update_matrix_world) here, as for the
/// helpers of [`crate::helpers`]. `new` runs it once; call it again after the
/// light moves or changes, before the render. It writes both world matrices
/// itself, and `matrix_world_auto_update` is off so that the scene's own
/// update leaves them alone.
pub struct RectAreaLightHelper {
    /// The `Line` itself, with the panel `Mesh` as its one child.
    pub node: ObjectRef,
    /// `this.light`.
    pub light: ObjectRef,
    /// `this.color` — `None` follows the light's colour times its intensity.
    pub color: Option<Color>,
}

impl RectAreaLightHelper {
    /// `new RectAreaLightHelper( light, color )`.
    ///
    /// # Panics
    ///
    /// If `light` is not a light.
    pub fn new(light: &ObjectRef, color: Option<Color>) -> Self {
        let geometry = |positions: Vec<f32>| {
            let mut geometry = BufferGeometry::new();
            geometry.set_attribute("position", BufferAttribute::new(positions, 3));
            geometry.compute_bounding_sphere();
            Rc::new(geometry)
        };

        let mut material = LineBasicNodeMaterial::line(Color::new(1.0, 1.0, 1.0));
        material.fog = false;
        let node = Line::new(
            geometry(vec![
                1.0, 1.0, 0.0, -1.0, 1.0, 0.0, -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0,
            ]),
            material,
        );

        let mut material = MeshBasicNodeMaterial::new();
        material.side = Side::Back;
        material.fog = false;
        let panel = Mesh::new(
            geometry(vec![
                1.0, 1.0, 0.0, -1.0, 1.0, 0.0, -1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, -1.0, 0.0,
                1.0, -1.0, 0.0,
            ]),
            material,
        );
        node.add(&panel);

        node.borrow_mut().object_type = "RectAreaLightHelper";
        for object in [&node, &panel] {
            object.borrow_mut().matrix_world_auto_update = false;
        }

        let helper = Self {
            node,
            light: light.clone(),
            color,
        };
        helper.update_matrix_world();
        helper
    }

    /// `updateMatrixWorld()`. The light's own world matrix is brought up to
    /// date first: three's traversal has already passed the light, which the
    /// page adds before its helper.
    pub fn update_matrix_world(&self) {
        self.light.update_world_matrix(true, false);

        let (width, height, light_color, light_matrix) = {
            let light = self.light.borrow();
            let state = light
                .light()
                .expect("three-rs: a RectAreaLightHelper's light is a light");
            (
                state.width,
                state.height,
                state.color_intensity(),
                light.matrix_world,
            )
        };

        let color = self.color.unwrap_or_else(|| {
            let c = light_color;
            // prevent hue shift
            let max = c.r.max(c.g).max(c.b);
            if max > 1.0 {
                let k = 1.0 / max;
                Color::new(c.r * k, c.g * k, c.b * k)
            } else {
                c
            }
        });

        // ignore world scale on light
        let scale = Vector3::new(0.5 * width, 0.5 * height, 1.0);
        let mut matrix_world = Matrix4::identity();
        matrix_world
            .extract_rotation(&light_matrix)
            .scale(&scale)
            .copy_position(&light_matrix);

        self.node.borrow_mut().scale = scale;
        let mut line = self.node.borrow_mut();
        line.matrix_world = matrix_world;
        if let Some(material) = line.payload.line_mut().and_then(|l| l.material.as_mut()) {
            material.color = color;
        }
        let mut panel = line.children[0].borrow_mut();
        panel.matrix_world = matrix_world;
        if let Some(material) = panel
            .payload
            .mesh_mut()
            .and_then(|mesh| mesh.material.as_mut())
        {
            material.color = color;
        }
    }
}
