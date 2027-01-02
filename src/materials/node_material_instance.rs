//! `three.js/src/materials/nodes/NodeMaterialInstance.js`: a material that
//! draws with another node material's shader and its own values.
//!
//! The port has one material struct, so an instance is a
//! [`MeshBasicNodeMaterial`] whose [`node_material`] is set.
//!
//! [`node_material`]: MeshBasicNodeMaterial::node_material

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use super::MeshBasicNodeMaterial;
use crate::math::{Color, Vector2, Vector3, Vector4};

/// A node material that [`MeshBasicNodeMaterial::instance`]s share.
pub type NodeMaterialRef = Rc<RefCell<MeshBasicNodeMaterial>>;

/// What `material.myColor` or `material.userData.phase` can hold: a value
/// [`material_reference`](crate::nodes::tsl::material_reference) can upload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaterialValue {
    /// A number, read as `f32`.
    Number(f64),
    /// A colour, read as `vec3<f32>`.
    Color(Color),
    /// A vector, read as `vec2<f32>`.
    Vector2(Vector2),
    /// A vector, read as `vec3<f32>`.
    Vector3(Vector3),
    /// A vector, read as `vec4<f32>`.
    Vector4(Vector4),
}

impl MaterialValue {
    /// The value as a uniform's components.
    pub fn components(&self) -> Vec<f64> {
        match self {
            Self::Number(v) => vec![*v],
            Self::Color(c) => vec![c.r, c.g, c.b],
            Self::Vector2(v) => vec![v.x, v.y],
            Self::Vector3(v) => vec![v.x, v.y, v.z],
            Self::Vector4(v) => vec![v.x, v.y, v.z, v.w],
        }
    }
}

macro_rules! from_value {
    ($($ty:ty => $variant:ident),*) => {
        $(impl From<$ty> for MaterialValue {
            fn from(value: $ty) -> Self {
                Self::$variant(value)
            }
        })*
    };
}
from_value!(f64 => Number, Color => Color, Vector2 => Vector2, Vector3 => Vector3, Vector4 => Vector4);

/// `copyProperties()`'s `property.endsWith( 'Node' )` half: every node field.
macro_rules! copy_nodes {
    ($from:expr => $to:expr; $($field:ident),* $(,)?) => {
        $($to.$field.clone_from(&$from.$field);)*
    };
}

impl MeshBasicNodeMaterial {
    /// `new NodeMaterialInstance( nodeMaterial )`: a material with
    /// `node_material`'s shader and a copy of its values, to be changed
    /// without a build. Instances of one node material share its program, so a
    /// scene of a thousand builds one. Values the shared graph reads go in
    /// [`properties`](Self::properties) or [`user_data`](Self::user_data), and
    /// the graph reads them with
    /// [`material_reference`](crate::nodes::tsl::material_reference).
    ///
    /// The node fields are the node material's. Three makes them read-only on
    /// the instance; here one set on the instance is overwritten when it is
    /// drawn. [`set_needs_update`](Self::set_needs_update) on the node material
    /// reaches every instance, and does nothing on an instance.
    ///
    /// Fields are values in Rust, so an instance never shares a `Color` with
    /// its node material as three's does.
    ///
    /// # Panics
    ///
    /// If `node_material` is itself an instance, which is where three throws
    /// its `TypeError`.
    pub fn instance(node_material: &NodeMaterialRef) -> Self {
        let mut material = node_material.borrow().clone();
        assert!(
            material.node_material.is_none(),
            "THREE.NodeMaterialInstance: The parameter must be a NodeMaterial."
        );
        material.node_material = Some(node_material.clone());
        material
    }

    /// `material.version`, which for an instance is its node material's.
    pub(crate) fn program_version(&self) -> u32 {
        match &self.node_material {
            Some(node_material) => node_material.borrow().version,
            None => self.version,
        }
    }

    /// The id the built programs are kept under: the first half of
    /// `customProgramCacheKey()`.
    pub(crate) fn program_id(&self) -> usize {
        match &self.node_material {
            Some(node_material) => node_material.borrow().id.get(),
            None => self.id.get(),
        }
    }

    /// The instance's node getters: refresh the node fields from the node
    /// material. Nothing for a material that is not an instance.
    pub(crate) fn sync_nodes(&mut self) {
        let Some(node_material) = self.node_material.clone() else {
            return;
        };
        let from = node_material.borrow();
        copy_nodes!(from => self; env_node, color_node, opacity_node, alpha_test_node, emissive_node, lights_node, mask_node, mask_shadow_node, cast_shadow_node, cast_shadow_position_node, received_shadow_position_node, light_map_node, specular_node, normal_node, position_node, geometry_node, scale_node, rotation_node, size_node, offset_node, dash_scale_node, dash_size_node, gap_size_node, vertex_node, fragment_node, output_node, backdrop_node, backdrop_alpha_node, mrt_node, metalness_node, roughness_node, thickness_color_node, thickness_distortion_node, thickness_ambient_node, thickness_attenuation_node, thickness_power_node, thickness_scale_node, clearcoat_node, clearcoat_roughness_node, retroreflectivity_node, dispersion_node, depth_node, context_overrides, context_node);
    }

    /// This material with its node fields as [`sync_nodes`](Self::sync_nodes)
    /// leaves them. The clone has a new id, so take a cache key from `self`.
    pub(crate) fn with_synced_nodes(&self) -> Cow<'_, Self> {
        match self.node_material {
            None => Cow::Borrowed(self),
            Some(_) => {
                let mut material = self.clone();
                material.sync_nodes();
                Cow::Owned(material)
            }
        }
    }

    /// `RenderObject.getMaterialCacheKey()` past `customProgramCacheKey()`:
    /// what an instance's own values change in the program. Its numbers count
    /// as on or off, as three's do.
    ///
    /// 0 for a material that is not an instance: its own `version` answers for
    /// its fields. Textures go by identity, where three takes their type: the
    /// port's built program names its textures, so two instances with
    /// different maps are two builds.
    pub(crate) fn instance_key(&self) -> u64 {
        if self.node_material.is_none() {
            return 0;
        }
        // Exhaustive, so that a new field has to be sorted here.
        let Self {
            id: _,
            version: _,
            kind,
            color: _,
            opacity: _,
            reflectivity,
            refraction_ratio,
            env_map,
            pmrem_env,
            env_node: _,
            color_node: _,
            opacity_node: _,
            alpha_test_node: _,
            alpha_test,
            alpha_hash,
            alpha_map,
            emissive_node: _,
            specular: _,
            shininess,
            emissive: _,
            emissive_intensity,
            flat_shading,
            lights,
            lights_node: _,
            lighting_model,
            environment_specular,
            mask_node: _,
            mask_shadow_node: _,
            cast_shadow_node: _,
            cast_shadow_position_node: _,
            received_shadow_position_node: _,
            fog,
            metalness,
            roughness,
            map,
            vertex_colors,
            roughness_map,
            metalness_map,
            emissive_map,
            gradient_map,
            matcap,
            ao_map,
            ao_map_intensity,
            light_map,
            light_map_intensity,
            light_map_node: _,
            specular_map,
            bump_map,
            bump_scale,
            displacement_map,
            displacement_scale,
            displacement_bias,
            clearcoat,
            clearcoat_roughness,
            clearcoat_map,
            clearcoat_roughness_map,
            sheen,
            sheen_color: _,
            sheen_roughness,
            retroreflectivity,
            dispersion,
            diffuse_roughness,
            ior,
            specular_intensity,
            specular_color: _,
            specular_node: _,
            normal_map,
            normal_scale: _,
            specular_color_map,
            anisotropy,
            anisotropy_rotation,
            anisotropy_map,
            iridescence,
            iridescence_ior,
            iridescence_thickness_minimum,
            iridescence_thickness_maximum,
            iridescence_thickness_map,
            clearcoat_normal_map,
            clearcoat_normal_scale: _,
            transmission,
            transmission_map,
            thickness,
            thickness_map,
            attenuation_distance,
            attenuation_color: _,
            normal_node: _,
            position_node: _,
            geometry_node: _,
            scale_node: _,
            rotation_node: _,
            size_node: _,
            size,
            rotation,
            linewidth,
            scale,
            dash_size,
            gap_size,
            dash_offset,
            offset_node: _,
            dash_scale_node: _,
            dash_size_node: _,
            gap_size_node: _,
            size_attenuation,
            vertex_node: _,
            fragment_node: _,
            output_node: _,
            backdrop_node: _,
            backdrop_alpha_node: _,
            mrt_node: _,
            metalness_node: _,
            roughness_node: _,
            thickness_color_node: _,
            thickness_distortion_node: _,
            thickness_ambient_node: _,
            thickness_attenuation_node: _,
            thickness_power_node: _,
            thickness_scale_node: _,
            clearcoat_node: _,
            clearcoat_roughness_node: _,
            retroreflectivity_node: _,
            dispersion_node: _,
            subclass,
            depth_node: _,
            context_overrides: _,
            context_node: _,
            side,
            shadow_side,
            visible: _,
            transparent,
            force_single_pass,
            wireframe,
            blending,
            premultiplied_alpha,
            alpha_to_coverage,
            world_units,
            dashed,
            blend_src,
            blend_dst,
            blend_equation,
            blend_src_alpha,
            blend_dst_alpha,
            blend_equation_alpha,
            depth_test,
            depth_write,
            depth_func,
            color_write,
            stencil_write,
            stencil_write_mask,
            stencil_func,
            stencil_ref,
            stencil_func_mask,
            stencil_fail,
            stencil_z_fail,
            stencil_z_pass,
            name: _,
            node_material: _,
            properties: _,
            user_data: _,
        } = self;
        let mut state = DefaultHasher::new();
        for number in [
            reflectivity,
            refraction_ratio,
            alpha_test,
            shininess,
            emissive_intensity,
            metalness,
            roughness,
            ao_map_intensity,
            light_map_intensity,
            bump_scale,
            displacement_scale,
            displacement_bias,
            clearcoat,
            clearcoat_roughness,
            sheen,
            sheen_roughness,
            retroreflectivity,
            dispersion,
            diffuse_roughness,
            ior,
            specular_intensity,
            anisotropy,
            anisotropy_rotation,
            iridescence,
            iridescence_ior,
            iridescence_thickness_minimum,
            iridescence_thickness_maximum,
            transmission,
            thickness,
            attenuation_distance,
            size,
            rotation,
            linewidth,
            scale,
            dash_size,
            gap_size,
            dash_offset,
        ] {
            (*number != 0.0).hash(&mut state);
        }
        env_map.as_ref().map(|map| map.id()).hash(&mut state);
        for map in [
            alpha_map,
            map,
            roughness_map,
            metalness_map,
            emissive_map,
            gradient_map,
            matcap,
            ao_map,
            light_map,
            specular_map,
            bump_map,
            displacement_map,
            clearcoat_map,
            clearcoat_roughness_map,
            normal_map,
            specular_color_map,
            anisotropy_map,
            iridescence_thickness_map,
            clearcoat_normal_map,
            transmission_map,
            thickness_map,
        ] {
            map.as_ref().map(|map| map.id()).hash(&mut state);
        }
        lighting_model
            .as_ref()
            .map(|model| Rc::as_ptr(model).cast::<u8>())
            .hash(&mut state);
        subclass
            .as_ref()
            .map(|subclass| Rc::as_ptr(&subclass.0).cast::<u8>())
            .hash(&mut state);
        kind.hash(&mut state);
        pmrem_env.hash(&mut state);
        alpha_hash.hash(&mut state);
        flat_shading.hash(&mut state);
        lights.hash(&mut state);
        environment_specular.hash(&mut state);
        fog.hash(&mut state);
        vertex_colors.hash(&mut state);
        size_attenuation.hash(&mut state);
        side.hash(&mut state);
        shadow_side.hash(&mut state);
        transparent.hash(&mut state);
        force_single_pass.hash(&mut state);
        wireframe.hash(&mut state);
        blending.hash(&mut state);
        premultiplied_alpha.hash(&mut state);
        alpha_to_coverage.hash(&mut state);
        world_units.hash(&mut state);
        dashed.hash(&mut state);
        blend_src.hash(&mut state);
        blend_dst.hash(&mut state);
        blend_equation.hash(&mut state);
        blend_src_alpha.hash(&mut state);
        blend_dst_alpha.hash(&mut state);
        blend_equation_alpha.hash(&mut state);
        depth_test.hash(&mut state);
        depth_write.hash(&mut state);
        depth_func.hash(&mut state);
        color_write.hash(&mut state);
        stencil_write.hash(&mut state);
        stencil_write_mask.hash(&mut state);
        stencil_func.hash(&mut state);
        stencil_ref.hash(&mut state);
        stencil_func_mask.hash(&mut state);
        stencil_fail.hash(&mut state);
        stencil_z_fail.hash(&mut state);
        stencil_z_pass.hash(&mut state);
        state.finish()
    }

    /// `ReferenceNode.getValueFromReference()` on this material: `name` is a
    /// [`properties`](Self::properties) entry, `userData.` and a
    /// [`user_data`](Self::user_data) entry, or one of the numbers and colours
    /// three's own materials have, by three's name for it.
    pub(crate) fn reference(&self, name: &str) -> Option<MaterialValue> {
        if let Some(name) = name.strip_prefix("userData.") {
            return self.user_data.get(name).copied();
        }
        if let Some(value) = self.properties.get(name) {
            return Some(*value);
        }
        Some(match name {
            "color" => self.color.into(),
            "opacity" => self.opacity.into(),
            "reflectivity" => self.reflectivity.into(),
            "refractionRatio" => self.refraction_ratio.into(),
            "alphaTest" => self.alpha_test.into(),
            "specular" => self.specular.into(),
            "shininess" => self.shininess.into(),
            "emissive" => self.emissive.into(),
            "emissiveIntensity" => self.emissive_intensity.into(),
            "metalness" => self.metalness.into(),
            "roughness" => self.roughness.into(),
            "aoMapIntensity" => self.ao_map_intensity.into(),
            "lightMapIntensity" => self.light_map_intensity.into(),
            "bumpScale" => self.bump_scale.into(),
            "displacementScale" => self.displacement_scale.into(),
            "displacementBias" => self.displacement_bias.into(),
            "clearcoat" => self.clearcoat.into(),
            "clearcoatRoughness" => self.clearcoat_roughness.into(),
            "sheen" => self.sheen.into(),
            "sheenColor" => self.sheen_color.into(),
            "sheenRoughness" => self.sheen_roughness.into(),
            "retroreflectivity" => self.retroreflectivity.into(),
            "dispersion" => self.dispersion.into(),
            "diffuseRoughness" => self.diffuse_roughness.into(),
            "ior" => self.ior.into(),
            "specularIntensity" => self.specular_intensity.into(),
            "specularColor" => self.specular_color.into(),
            "normalScale" => self.normal_scale.into(),
            "anisotropy" => self.anisotropy.into(),
            "anisotropyRotation" => self.anisotropy_rotation.into(),
            "iridescence" => self.iridescence.into(),
            "iridescenceIor" => self.iridescence_ior.into(),
            "iridescenceThicknessMinimum" => self.iridescence_thickness_minimum.into(),
            "iridescenceThicknessMaximum" => self.iridescence_thickness_maximum.into(),
            "clearcoatNormalScale" => self.clearcoat_normal_scale.into(),
            "transmission" => self.transmission.into(),
            "thickness" => self.thickness.into(),
            "attenuationDistance" => self.attenuation_distance.into(),
            "attenuationColor" => self.attenuation_color.into(),
            "size" => self.size.into(),
            "rotation" => self.rotation.into(),
            "linewidth" => self.linewidth.into(),
            "scale" => self.scale.into(),
            "dashSize" => self.dash_size.into(),
            "gapSize" => self.gap_size.into(),
            "dashOffset" => self.dash_offset.into(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    //! `test/unit/src/materials/NodeMaterialInstance.tests.js`. Its delegated
    //! `build()` and its thrown assignment have no Rust form, and disposing an
    //! instance is dropping it.

    use super::*;
    use crate::nodes::tsl::material_reference;
    use crate::nodes::Type;
    use crate::textures::Texture;

    fn base() -> NodeMaterialRef {
        let mut material = MeshBasicNodeMaterial::new();
        material.color_node = Some(material_reference("myColor", Type::Vec3));
        Rc::new(RefCell::new(material))
    }

    fn key(material: &MeshBasicNodeMaterial) -> (usize, u32, u64) {
        (
            material.program_id(),
            material.program_version(),
            material.instance_key(),
        )
    }

    #[test]
    fn shared_shader_and_independent_instances() {
        let base = base();
        base.borrow_mut().transparent = true;
        let mut a = MeshBasicNodeMaterial::instance(&base);
        let b = MeshBasicNodeMaterial::instance(&base);

        assert!(a.transparent);
        assert_ne!(a.id, base.borrow().id);
        assert_ne!(a.id, b.id);
        assert_eq!(a.program_id(), base.borrow().id.get());
        assert_eq!(key(&a), key(&b));

        let before = key(&a);
        a.properties
            .insert("myColor".into(), Color::new(1.0, 0.0, 0.0).into());
        a.color = Color::new(0.0, 1.0, 0.0);
        a.roughness = 0.25;
        assert_eq!(key(&a), before, "a value builds nothing");
        assert_eq!(b.reference("myColor"), None);
    }

    #[test]
    fn a_field_the_program_depends_on_is_in_the_key() {
        let base = base();
        let a = MeshBasicNodeMaterial::instance(&base);
        let changes: [fn(&mut MeshBasicNodeMaterial); 4] = [
            |m| m.transparent = true,
            |m| m.side = crate::materials::Side::Double,
            |m| m.alpha_test = 0.5,
            |m| m.map = Some(Texture::new(1, 1, None)),
        ];
        for change in changes {
            let mut b = MeshBasicNodeMaterial::instance(&base);
            change(&mut b);
            assert_ne!(key(&a), key(&b));
        }
        assert_eq!(base.borrow().instance_key(), 0);
    }

    #[test]
    fn nodes_are_the_node_materials() {
        let base = base();
        let mut a = MeshBasicNodeMaterial::instance(&base);
        assert!(a.color_node.is_some() && a.position_node.is_none());

        a.color_node = None;
        base.borrow_mut().position_node = Some(material_reference("offset", Type::Vec3));
        base.borrow_mut().backdrop_node = Some(material_reference("tint", Type::Vec3));
        let synced = a.with_synced_nodes();
        assert!(synced.color_node.is_some(), "assigning one has no effect");
        assert!(synced.position_node.is_some(), "reads the current value");
        assert!(a.in_transparent_list());
    }

    #[test]
    fn node_material_updates_reach_every_instance() {
        let base = base();
        let mut a = MeshBasicNodeMaterial::instance(&base);
        let b = MeshBasicNodeMaterial::instance(&base);
        assert_eq!(a.program_version(), 0);

        base.borrow_mut().set_needs_update();
        assert_eq!((a.program_version(), b.program_version()), (1, 1));

        a.set_needs_update();
        assert_eq!((a.program_version(), b.program_version()), (1, 1));
        assert_eq!(a.clone().program_version(), 1);
    }

    #[test]
    #[should_panic(expected = "must be a NodeMaterial")]
    fn requires_a_node_material() {
        let instance = MeshBasicNodeMaterial::instance(&base());
        MeshBasicNodeMaterial::instance(&Rc::new(RefCell::new(instance)));
    }

    #[test]
    fn clone_and_user_data() {
        let base = base();
        base.borrow_mut()
            .user_data
            .insert("phase".into(), 1.0.into());
        let mut a = MeshBasicNodeMaterial::instance(&base);
        let b = MeshBasicNodeMaterial::instance(&base);
        assert_eq!(a.reference("userData.phase"), Some(1.0.into()));

        a.opacity = 0.5;
        a.user_data.insert("phase".into(), 2.0.into());
        assert_eq!(b.reference("userData.phase"), Some(1.0.into()));

        let mut clone = a.clone();
        assert_ne!(clone.id, a.id);
        assert_eq!(clone.opacity, 0.5);
        assert_eq!(key(&clone), key(&a));
        clone.user_data.insert("phase".into(), 3.0.into());
        assert_eq!(a.reference("userData.phase"), Some(2.0.into()));
    }

    #[test]
    fn references_the_materials_own_values() {
        let mut material = MeshBasicNodeMaterial::new();
        material.emissive_intensity = 3.0;
        assert_eq!(material.reference("emissiveIntensity"), Some(3.0.into()));
        assert_eq!(material.reference("color"), Some(material.color.into()));
        assert_eq!(material.reference("phase"), None);
    }
}
