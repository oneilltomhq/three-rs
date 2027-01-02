//! Port of `three.js/examples/jsm/loaders/MTLLoader.js`: the material library
//! an OBJ file names, as `MeshPhongMaterial`s.
//!
//! Read, as upstream: `Kd`, `Ks`, `Ke`, `Ns`, `d`, `Tr`, and the maps `map_Kd`,
//! `map_Ks`, `map_Ke`, `norm`, `map_Bump` / `bump`, `disp` and `map_d` with
//! their `-bm`, `-mm`, `-s` and `-o` options. Anything else, `Ka` and `illum`
//! included, is skipped.
//!
//! Where the port differs:
//!
//! * a texture that cannot be read is an error from
//!   [`MaterialCreator::create`], where on a page the material is made and its
//!   texture stays empty. A caller that would rather go on gives the manager a
//!   [handler](super::LoadingManager::add_handler);
//! * a material is a value here, so each `create()` returns its own copy of
//!   the one three shares. Their textures are shared;
//! * `Material.name` is a `&'static str`, so the MTL name is not on the
//!   material. The creator goes by it.
//!
//! ```no_run
//! use three_rs::loaders::{Loader, MtlLoader, ObjLoader};
//!
//! let materials = MtlLoader::new().load("models/obj/male02/male02.mtl")?;
//! materials.preload()?;
//! let male = ObjLoader::new()
//!     .set_materials(materials)
//!     .load("models/obj/male02/male02.obj")?;
//! # Ok::<(), three_rs::Error>(())
//! ```

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::loader::{decode_text, LoaderSettings};
use super::obj_loader::{is_js_whitespace, parse_float, split_whitespace_runs};
use super::LoadingManager;
use crate::error::Error;
use crate::materials::{MeshBasicNodeMaterial, Side};
use crate::math::{Color, ColorSpace};
use crate::textures::{Texture, Wrapping};

/// `MTLLoader~MaterialOptions`.
#[derive(Debug, Clone, PartialEq)]
pub struct MtlMaterialOptions {
    /// `side`: which side the materials are drawn from. `FrontSide` by
    /// default.
    pub side: Side,
    /// `wrap`: the textures' wrapping, both ways. `RepeatWrapping` by default.
    pub wrap: Wrapping,
    /// `normalizeRGB`: the file's colours are 0 to 255, not 0 to 1.
    pub normalize_rgb: bool,
    /// `ignoreZeroRGBs`: a black colour is one the file does not mean.
    pub ignore_zero_rgbs: bool,
    /// `invertTrProperty`: `Tr` is an opacity, not a transparency.
    pub invert_tr_property: bool,
}

impl Default for MtlMaterialOptions {
    fn default() -> Self {
        Self {
            side: Side::Front,
            wrap: Wrapping::Repeat,
            normalize_rgb: false,
            ignore_zero_rgbs: false,
            invert_tr_property: false,
        }
    }
}

/// `new MTLLoader()`.
#[derive(Debug, Clone, Default)]
pub struct MtlLoader {
    pub(super) settings: LoaderSettings,
    material_options: MtlMaterialOptions,
}

impl MtlLoader {
    /// `new MTLLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.setMaterialOptions( value )`.
    pub fn set_material_options(&mut self, value: MtlMaterialOptions) -> &mut Self {
        self.material_options = value;
        self
    }

    /// `loader.loadAsync( url )`, synchronously. Reads the MTL file alone; its
    /// textures are read as the materials are created. They are relative to
    /// the loader's resource path, else to its path, else to the file.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<MaterialCreator, Error> {
        let url = path.as_ref();
        self.settings.load_with(url, |_, bytes| {
            let path = match self.settings.path.as_os_str().is_empty() {
                true => url.parent().unwrap_or(Path::new("")),
                false => &self.settings.path,
            };
            Ok(self.parse(&decode_text(&bytes), path))
        })
    }

    /// `loader.parse( text, path )`: `path` is the directory of the textures
    /// when the loader has no resource path.
    pub fn parse(&self, text: &str, path: impl AsRef<Path>) -> MaterialCreator {
        let mut materials = Vec::<MaterialInfo>::new();
        // The `info` being filled. What comes before the first `newmtl`
        // belongs to no material.
        let mut current = None;

        for line in text.split('\n') {
            let line = line.trim_matches(is_js_whitespace);
            if line.is_empty() || line.starts_with('#') {
                // Blank line or comment ignore
                continue;
            }

            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            let key = key.to_lowercase();
            let value = value.trim_matches(is_js_whitespace);

            if key == "newmtl" {
                // New material. One of a name already used replaces it, in its
                // place.
                let info = MaterialInfo {
                    name: value.to_string(),
                    properties: Vec::new(),
                };
                let at = materials.iter().position(|info| info.name == value);
                current = Some(at.unwrap_or(materials.len()));
                match at {
                    Some(at) => materials[at] = info,
                    None => materials.push(info),
                }
            } else if let Some(current) = current {
                let value = match key.as_str() {
                    "ka" | "kd" | "ks" | "ke" => {
                        let mut parts = split_whitespace_runs(value).into_iter();
                        Value::Color([(); 3].map(|()| parts.next().map_or(f64::NAN, parse_float)))
                    }
                    _ => Value::Text(value.to_string()),
                };
                let properties = &mut materials[current].properties;
                match properties.iter_mut().find(|(name, _)| *name == key) {
                    Some(property) => property.1 = value,
                    None => properties.push((key, value)),
                }
            }
        }

        for info in &mut materials {
            info.convert(&self.material_options);
        }
        // `for ( const mn in materialsInfo )` goes through the names that are
        // array indices first, in their order.
        materials.sort_by_key(|info| array_index(&info.name).unwrap_or(u32::MAX));

        let base_path = if self.settings.resource_path.as_os_str().is_empty() {
            path.as_ref().to_path_buf()
        } else {
            self.settings.resource_path.clone()
        };
        MaterialCreator {
            base_path,
            options: self.material_options.clone(),
            manager: self.settings.manager.clone(),
            infos: Rc::new(materials),
            materials: Rc::default(),
        }
    }
}

/// A canonical array index, which a JavaScript object sorts before its other
/// keys.
fn array_index(name: &str) -> Option<u32> {
    let index: u32 = name.parse().ok()?;
    (index != u32::MAX && index.to_string() == name).then_some(index)
}

#[derive(Debug, Clone)]
enum Value {
    Color([f64; 3]),
    Text(String),
}

/// `materialsInfo[ name ]`.
#[derive(Debug, Clone)]
struct MaterialInfo {
    name: String,
    /// By lower-case keyword, in file order: the first map of a type and the
    /// last of `d` and `Tr` count.
    properties: Vec<(String, Value)>,
}

impl MaterialInfo {
    /// `convert( materialsInfo )`.
    fn convert(&mut self, options: &MtlMaterialOptions) {
        self.properties.retain_mut(|(key, value)| {
            let ("kd" | "ka" | "ks", Value::Color(rgb)) = (key.as_str(), value) else {
                return true;
            };
            if options.normalize_rgb {
                *rgb = rgb.map(|c| c / 255.0);
            }
            !(options.ignore_zero_rgbs && *rgb == [0.0; 3])
        });
    }
}

/// `MaterialCreator`: an MTL file's materials by name, made on demand and kept.
/// A clone shares what is already made.
#[derive(Clone)]
pub struct MaterialCreator {
    base_path: PathBuf,
    options: MtlMaterialOptions,
    manager: LoadingManager,
    infos: Rc<Vec<MaterialInfo>>,
    materials: Rc<RefCell<HashMap<String, MeshBasicNodeMaterial>>>,
}

impl std::fmt::Debug for MaterialCreator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaterialCreator")
            .field("base_path", &self.base_path)
            .field("options", &self.options)
            .field("names", &self.names().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// `texParams`: what a map's line says beside its type.
struct TextureParams {
    scale: [f64; 2],
    offset: [f64; 2],
    url: String,
}

impl MaterialCreator {
    /// The file's material names, `Object.keys( creator.materialsInfo )`.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.infos.iter().map(|info| info.name.as_str())
    }

    /// `creator.preload()`: makes every material, so that its textures are
    /// read now.
    pub fn preload(&self) -> Result<(), Error> {
        self.get_as_array().map(drop)
    }

    /// `creator.getIndex( materialName )`: where it is in
    /// [`get_as_array`](Self::get_as_array).
    pub fn get_index(&self, material_name: &str) -> Option<usize> {
        self.names().position(|name| name == material_name)
    }

    /// `creator.getAsArray()`: every material, in the order of
    /// [`names`](Self::names).
    pub fn get_as_array(&self) -> Result<Vec<MeshBasicNodeMaterial>, Error> {
        self.names().map(|name| self.create(name)).collect()
    }

    /// `creator.create( materialName )`. A name the file does not have is a
    /// default `MeshPhongMaterial` with the options' side, as upstream.
    pub fn create(&self, material_name: &str) -> Result<MeshBasicNodeMaterial, Error> {
        if let Some(material) = self.materials.borrow().get(material_name) {
            return Ok(material.clone());
        }
        // Not under a borrow: a manager's callback may come back here.
        let material = self.create_material(material_name)?;
        self.materials
            .borrow_mut()
            .insert(material_name.to_string(), material.clone());
        Ok(material)
    }

    /// `createMaterial_( materialName )`.
    fn create_material(&self, material_name: &str) -> Result<MeshBasicNodeMaterial, Error> {
        // `new MeshPhongMaterial( { name, side } )`
        let mut m = MeshBasicNodeMaterial::phong(Color::from_hex(0xffffff));
        m.side = self.options.side;

        let info = self.infos.iter().find(|info| info.name == material_name);
        for (key, value) in info.into_iter().flat_map(|info| &info.properties) {
            let value = match value {
                Value::Color([r, g, b]) => {
                    let mut color = Color::default();
                    color.set_rgb(*r, *g, *b, ColorSpace::Srgb);
                    match key.as_str() {
                        // Diffuse color (color under white light)
                        "kd" => m.color = color,
                        // Specular color (color when light is reflected from
                        // shiny surface)
                        "ks" => m.specular = color,
                        "ke" => m.emissive = color,
                        _ => {}
                    }
                    continue;
                }
                Value::Text(value) if value.is_empty() => continue,
                Value::Text(value) => value,
            };

            // `setMapForType( mapType, value )`
            macro_rules! set_map {
                ($map:ident, $color_space:expr) => {
                    // Keep the first encountered texture
                    if m.$map.is_none() {
                        let params = texture_params(value, &mut m);
                        m.$map = Some(self.load_map(&params, $color_space)?);
                    }
                };
            }

            match key.as_str() {
                "map_kd" => set_map!(map, ColorSpace::Srgb),
                "map_ks" => set_map!(specular_map, ColorSpace::NoColorSpace),
                "map_ke" => set_map!(emissive_map, ColorSpace::Srgb),
                "norm" => set_map!(normal_map, ColorSpace::NoColorSpace),
                "map_bump" | "bump" => set_map!(bump_map, ColorSpace::NoColorSpace),
                "disp" => set_map!(displacement_map, ColorSpace::NoColorSpace),
                "map_d" => {
                    set_map!(alpha_map, ColorSpace::NoColorSpace);
                    m.transparent = true;
                }
                // The specular exponent (defines the focus of the specular
                // highlight)
                "ns" => m.shininess = parse_float(value),
                "d" => {
                    let n = parse_float(value);
                    if n < 1.0 {
                        m.opacity = n;
                        m.transparent = true;
                    }
                }
                "tr" => {
                    let mut n = parse_float(value);
                    if self.options.invert_tr_property {
                        n = 1.0 - n;
                    }
                    if n > 0.0 {
                        m.opacity = 1.0 - n;
                        m.transparent = true;
                    }
                }
                _ => {}
            }
        }

        Ok(m)
    }

    fn load_map(&self, params: &TextureParams, color_space: ColorSpace) -> Result<Texture, Error> {
        let map = self
            .manager
            .load_texture(&self.base_path.join(&params.url))?;
        let [x, y] = params.scale;
        map.set_repeat(x, y);
        let [x, y] = params.offset;
        map.set_offset(x, y);
        map.set_wrapping(self.options.wrap, self.options.wrap);
        // Only `map` and `emissiveMap` are given one upstream; the others keep
        // what the texture's loader left.
        if color_space != ColorSpace::NoColorSpace {
            map.set_color_space(color_space);
        }
        Ok(map)
    }
}

/// `getTextureParams( value, matParams )`.
fn texture_params(value: &str, material: &mut MeshBasicNodeMaterial) -> TextureParams {
    let mut items = split_whitespace_runs(value);
    // `items.indexOf( option )`, its first two values and
    // `items.splice( pos, length )`.
    let mut option = |name: &str, length: usize| {
        let at = items.iter().position(|item| *item == name)?;
        let number = |i: usize| items.get(at + i).map_or(f64::NAN, |item| parse_float(item));
        let values = [number(1), number(2)];
        items.drain(at..items.len().min(at + length));
        Some(values)
    };

    if let Some([scale, _]) = option("-bm", 2) {
        material.bump_scale = scale;
    }
    if let Some([bias, scale]) = option("-mm", 3) {
        material.displacement_bias = bias;
        material.displacement_scale = scale;
    }
    // we expect 3 parameters here!
    let scale = option("-s", 4).unwrap_or([1.0, 1.0]);
    let offset = option("-o", 4).unwrap_or([0.0, 0.0]);

    TextureParams {
        scale,
        offset,
        url: items.join(" ").trim_matches(is_js_whitespace).to_string(),
    }
}
