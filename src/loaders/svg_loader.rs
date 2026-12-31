//! Port of `three.js/examples/jsm/loaders/SVGLoader.js`: an SVG file as shape
//! paths, with the materials and the stroke geometry to draw them.
//!
//! ```no_run
//! use three_rs::extras::Curve;
//! use three_rs::geometries::shape_geometry;
//! use three_rs::loaders::SvgLoader;
//!
//! let data = SvgLoader::new().load("models/svg/tiger.svg")?;
//! for path in &data.paths {
//!     if let Some(material) = path.create_fill_material() {
//!         for shape in path.to_shapes() {
//!             let geometry = shape_geometry(&shape, 12);
//!             // ... a mesh of the two
//!         }
//!     }
//!     if let Some(material) = path.create_stroke_material() {
//!         for sub_path in &path.path.sub_paths {
//!             let points = sub_path.get_points(12);
//!             let geometry = SvgLoader::points_to_stroke(&points, &path.style, 12, 0.001);
//!             // ... a mesh of the two, if there is a geometry
//!         }
//!     }
//! }
//! # Ok::<(), three_rs::Error>(())
//! ```
//!
//! Where the port differs:
//!
//! * a document that is not well-formed is an error, where a browser hands the
//!   loader what it read before the fault;
//! * there is no DOM, so `data.xml` is left out and `path.userData.node` is the
//!   element's name and attributes;
//! * a style's strings are as the file has them, where a browser gives those of
//!   a `style` attribute or element in its own notation. `rgb(255 0 0)`, which
//!   it would rewrite with commas, is therefore not read there either;
//! * a number missing at the end of an absolute path command is NaN; upstream
//!   mostly takes it for 0;
//! * a `use` element that leads back to itself is an error, not a stack
//!   overflow;
//! * a gradient's texture is computed here rather than drawn on a canvas, and
//!   an alpha within a `stop-color` is ignored.
//!
//! As in three, a path with an opacity of 0 is drawn opaque.

mod css;
mod gradient;
mod path_data;
mod stroke;
mod transform;

use std::collections::HashMap;
use std::path::Path as FilePath;
use std::rc::Rc;

use roxmltree::{Document, Node, NodeId, ParsingOptions};

use self::css::Declarations;
pub use self::gradient::{
    SvgGradient, SvgGradientKind, SvgGradientStop, SvgGradientUnits, SvgSpreadMethod,
};
pub use self::stroke::StrokeBuffers;
use self::transform::{get_transform_scale, parse_transform, transform_path};
use super::loader::{decode_text, LoaderSettings};
use super::obj_loader::{is_js_whitespace, parse_float};
use crate::error::Error;
use crate::extras::{FillRule, Path, Shape, ShapePath};
use crate::materials::{MeshBasicNodeMaterial, Side};
use crate::math::math_utils::{js_max, js_min};
use crate::math::{Color, ColorSpace, Matrix3};

const COLOR_SPACE_SVG: ColorSpace = ColorSpace::Srgb;

/// `loader.defaultUnit`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SvgUnit {
    /// `'mm'`.
    Mm,
    /// `'cm'`.
    Cm,
    /// `'in'`.
    In,
    /// `'pt'`.
    Pt,
    /// `'pc'`.
    Pc,
    /// `'px'`, the default.
    #[default]
    Px,
}

impl SvgUnit {
    const ALL: [(&'static str, Self); 6] = [
        ("mm", Self::Mm),
        ("cm", Self::Cm),
        ("in", Self::In),
        ("pt", Self::Pt),
        ("pc", Self::Pc),
        ("px", Self::Px),
    ];

    /// `unitConversion[ this ][ to ]`; `None` is its -1, dpi dependent.
    fn conversion(self, to: Self) -> Option<f64> {
        use SvgUnit::{Cm, In, Mm, Pc, Pt, Px};
        Some(match (self, to) {
            (Mm, Mm) | (Cm, Cm) | (In, In) | (Pt, Pt) | (Pc, Pc) | (Px, Px) => 1.0,
            (_, Px) | (Px, _) => return None,
            (Mm, Cm) => 0.1,
            (Mm, In) => 1.0 / 25.4,
            (Mm, Pt) => 72.0 / 25.4,
            (Mm, Pc) => 6.0 / 25.4,
            (Cm, Mm) => 10.0,
            (Cm, In) => 1.0 / 2.54,
            (Cm, Pt) => 72.0 / 2.54,
            (Cm, Pc) => 6.0 / 2.54,
            (In, Mm) => 25.4,
            (In, Cm) => 2.54,
            (In, Pt) => 72.0,
            (In, Pc) => 6.0,
            (Pt, Mm) => 25.4 / 72.0,
            (Pt, Cm) => 2.54 / 72.0,
            (Pt, In) => 1.0 / 72.0,
            (Pt, Pc) => 6.0 / 72.0,
            (Pc, Mm) => 25.4 / 6.0,
            (Pc, Cm) => 2.54 / 6.0,
            (Pc, In) => 1.0 / 6.0,
            (Pc, Pt) => 72.0 / 6.0,
        })
    }
}

/// `style.strokeLineJoin`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeLineJoin {
    /// `'miter'`, the default, and what any other value means.
    #[default]
    Miter,
    /// `'miter-clip'`.
    MiterClip,
    /// `'round'`.
    Round,
    /// `'bevel'`.
    Bevel,
}

/// `style.strokeLineCap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeLineCap {
    /// `'butt'`, the default, and what any other value means.
    #[default]
    Butt,
    /// `'round'`.
    Round,
    /// `'square'`.
    Square,
}

/// `path.userData.style`. The default is that of a file that sets nothing,
/// and serves for `SVGLoader.getStrokeStyle()`:
///
/// ```
/// use three_rs::loaders::{StrokeLineJoin, SvgStyle};
///
/// let style = SvgStyle {
///     stroke_width: 5.0,
///     stroke_line_join: StrokeLineJoin::Round,
///     ..Default::default()
/// };
/// assert_eq!(style.stroke_miter_limit, 4.0);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct SvgStyle {
    /// `color`, what `currentColor` stands for.
    pub color: String,
    /// `fill`: a colour, `none` or a `url()`.
    pub fill: String,
    /// `fillOpacity`.
    pub fill_opacity: f64,
    /// `fillRule`.
    pub fill_rule: FillRule,
    /// `opacity`.
    pub opacity: Option<f64>,
    /// `stroke`: a colour, `none` or a `url()`.
    pub stroke: Option<String>,
    /// `strokeOpacity`.
    pub stroke_opacity: f64,
    /// `strokeWidth`, scaled by the path's transform.
    pub stroke_width: f64,
    /// `strokeLineJoin`.
    pub stroke_line_join: StrokeLineJoin,
    /// `strokeLineCap`.
    pub stroke_line_cap: StrokeLineCap,
    /// `strokeMiterLimit`, in multiples of the width.
    pub stroke_miter_limit: f64,
    /// `visibility`.
    pub visibility: Option<String>,
    /// `display`.
    pub display: Option<String>,
}

impl Default for SvgStyle {
    fn default() -> Self {
        Self {
            color: "#000".to_string(),
            fill: "#000".to_string(),
            fill_opacity: 1.0,
            fill_rule: FillRule::NonZero,
            opacity: None,
            stroke: None,
            stroke_opacity: 1.0,
            stroke_width: 1.0,
            stroke_line_join: StrokeLineJoin::Miter,
            stroke_line_cap: StrokeLineCap::Butt,
            stroke_miter_limit: 4.0,
            visibility: None,
            display: None,
        }
    }
}

/// `path.userData.node`: the element a path was read from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SvgNode {
    /// `nodeName`.
    pub name: String,
    /// The attributes that have no namespace.
    pub attributes: Vec<(String, String)>,
}

impl SvgNode {
    /// `node.getAttribute( name )`.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        let attribute = self.attributes.iter().find(|(key, _)| key == name);
        attribute.map(|(_, value)| value.as_str())
    }
}

/// One of the [`paths`](SvgData::paths): a `ShapePath` and its `userData`.
#[derive(Clone, Debug)]
pub struct SvgPath {
    /// The path, transformed, in its fill colour.
    pub path: ShapePath,
    /// `userData.style`.
    pub style: SvgStyle,
    /// `userData.node`.
    pub node: SvgNode,
    /// `userData.transform`, which the path has already been through.
    pub transform: Matrix3,
    /// `userData.gradients`, those of the whole file.
    pub gradients: Rc<HashMap<String, SvgGradient>>,
}

/// What [`SvgLoader::parse`] returns.
#[derive(Clone, Debug, Default)]
pub struct SvgData {
    /// The paths, in the order they are painted.
    pub paths: Vec<SvgPath>,
    /// The gradients, by `id`.
    pub gradients: Rc<HashMap<String, SvgGradient>>,
}

/// `/^\s*url\(\s*(?:["']\s*)?#([^)'"\s]+)(?:\s*["'])?\s*\)\s*$/`: the `id`.
fn gradient_url(value: &str) -> Option<&str> {
    let trim = |s| str::trim_matches(s, is_js_whitespace);
    let quote = ['"', '\''];
    let inner = trim(value).strip_prefix("url(")?.strip_suffix(')')?;
    let inner = trim(inner);
    let inner = trim(inner.strip_prefix(quote).unwrap_or(inner)).strip_prefix('#')?;
    let id = trim(inner.strip_suffix(quote).unwrap_or(inner));
    let ends_id = |c: char| matches!(c, ')' | '"' | '\'') || is_js_whitespace(c);
    (!id.is_empty() && !id.contains(ends_id)).then_some(id)
}

impl SvgPath {
    /// `path.toShapes()`, and the deprecated `SVGLoader.createShapes( path )`.
    pub fn to_shapes(&self) -> Vec<Shape> {
        self.path.to_shapes()
    }

    fn material(&self, opacity: f64) -> MeshBasicNodeMaterial {
        let mut material = MeshBasicNodeMaterial::new();
        // `style.opacity || 1`
        let of_path = self.style.opacity.filter(|o| *o != 0.0 && !o.is_nan());
        material.opacity = opacity * of_path.unwrap_or(1.0);
        material.transparent = true;
        material.side = Side::Double;
        material.depth_write = false;
        material
    }

    /// `SVGLoader.createFillMaterial( path )`; `None` if the path has no fill.
    pub fn create_fill_material(&self) -> Option<MeshBasicNodeMaterial> {
        if self.style.fill == "none" {
            return None;
        }
        let mut material = self.material(self.style.fill_opacity);
        let gradient = gradient_url(&self.style.fill).and_then(|id| self.gradients.get(id));
        let texture =
            gradient.and_then(|gradient| gradient::build_gradient_texture(gradient, self));
        match texture {
            Some(texture) => material.map = Some(texture),
            None => material.color = self.path.color,
        }
        Some(material)
    }

    /// `SVGLoader.createStrokeMaterial( path )`; `None` if the path has no
    /// stroke. A gradient stroke is not supported, as upstream, and is white.
    pub fn create_stroke_material(&self) -> Option<MeshBasicNodeMaterial> {
        let stroke = self.style.stroke.as_deref();
        let stroke = stroke.filter(|stroke| *stroke != "none")?;
        let mut material = self.material(self.style.stroke_opacity);
        material.color = Color::default();
        if gradient_url(stroke).is_some() {
            eprintln!("three-rs: SvgLoader: Gradient strokes are not supported.");
        } else {
            material.color.set_style(stroke, COLOR_SPACE_SVG);
        }
        Some(material)
    }
}

/// `new SVGLoader()`.
#[derive(Debug, Clone)]
pub struct SvgLoader {
    pub(super) settings: LoaderSettings,
    /// `loader.defaultDPI`, 90 by default.
    pub default_dpi: f64,
    /// `loader.defaultUnit`: what the paths' coordinates are in.
    pub default_unit: SvgUnit,
}

impl Default for SvgLoader {
    fn default() -> Self {
        Self {
            settings: LoaderSettings::default(),
            default_dpi: 90.0,
            default_unit: SvgUnit::Px,
        }
    }
}

fn error(reason: impl Into<String>) -> Error {
    Error::Parse {
        loader: "SVGLoader",
        reason: reason.into(),
    }
}

/// The element an `href` names, with its `#`.
fn href<'a>(node: Node<'a, '_>) -> &'a str {
    let xlink = node.attribute(("http://www.w3.org/1999/xlink", "href"));
    let href = xlink.filter(|href| !href.is_empty());
    href.or_else(|| node.attribute("href")).unwrap_or("")
}

/// `node.nodeName`: the name with its prefix, if it has one.
fn node_name<'a>(node: Node<'a, '_>) -> &'a str {
    let source = &node.document().input_text()[node.range()];
    let name = source.strip_prefix('<').unwrap_or(source);
    let end = name.find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'));
    &name[..end.unwrap_or(name.len())]
}

impl SvgLoader {
    /// `new SVGLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `loader.loadAsync( url )`, synchronously.
    pub fn load(&self, path: impl AsRef<FilePath>) -> Result<SvgData, Error> {
        self.settings
            .load_with(path.as_ref(), |_, bytes| self.parse(&decode_text(&bytes)))
    }

    /// `loader.parse( text )`.
    pub fn parse(&self, text: &str) -> Result<SvgData, Error> {
        let options = ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let document = Document::parse_with_options(text, options)
            .map_err(|source| error(source.to_string()))?;

        let gradients = Rc::new(gradient::parse_gradients(self, &document)?);
        let mut stylesheets: HashMap<String, Declarations> = HashMap::new();
        for node in document.descendants() {
            let kind = node.attribute("type").unwrap_or("");
            let is_css = kind.is_empty() || kind.eq_ignore_ascii_case("text/css");
            if node.tag_name().name() != "style" || !is_css {
                continue;
            }
            let sheet: String = node
                .children()
                .filter(Node::is_text)
                .filter_map(|text| text.text())
                .collect();
            for (selectors, declarations) in css::rules(&sheet) {
                for selector in selectors {
                    stylesheets
                        .entry(selector)
                        .or_default()
                        .assign(&declarations);
                }
            }
        }

        let mut parser = Parser {
            loader: self,
            stylesheets,
            gradients,
            paths: Vec::new(),
            transform_stack: Vec::new(),
            using: Vec::new(),
        };
        parser.parse_node(document.root_element(), &SvgStyle::default())?;
        Ok(SvgData {
            paths: parser.paths,
            gradients: parser.gradients,
        })
    }

    /// `parseFloatWithUnits( string )`.
    fn parse_float_with_units(&self, string: &str) -> f64 {
        let (unit, number) = SvgUnit::ALL
            .into_iter()
            .find_map(|(suffix, unit)| Some((unit, string.strip_suffix(suffix)?)))
            .unwrap_or((SvgUnit::Px, string));
        let in_inches = |unit: SvgUnit| SvgUnit::In.conversion(unit).unwrap_or(f64::NAN);
        let scale = match unit.conversion(self.default_unit) {
            Some(scale) => scale,
            // Conversion scale from pixels to inches, then to default units
            None if unit == SvgUnit::Px => in_inches(self.default_unit) / self.default_dpi,
            // Conversion scale to pixels
            None => unit.conversion(SvgUnit::In).unwrap_or(f64::NAN) * self.default_dpi,
        };
        scale * parse_float(number)
    }

    /// `parseFloatWithUnits( node.getAttribute( name ) || 0 )`.
    fn length_or_0(&self, node: Node, name: &str) -> f64 {
        let value = node.attribute(name).filter(|value| !value.is_empty());
        value.map_or(0.0, |value| self.parse_float_with_units(value))
    }
}

/// The variables of `parse()`.
struct Parser<'a> {
    loader: &'a SvgLoader,
    stylesheets: HashMap<String, Declarations>,
    gradients: Rc<HashMap<String, SvgGradient>>,
    paths: Vec<SvgPath>,
    /// Its last is `currentTransform`.
    transform_stack: Vec<Matrix3>,
    /// The elements that `use` elements are being replaced with.
    using: Vec<NodeId>,
}

impl Parser<'_> {
    fn parse_node(&mut self, node: Node, style: &SvgStyle) -> Result<(), Error> {
        if !node.is_element() {
            return Ok(());
        }
        let mut style = self.parse_style(node, style);
        if style.display.as_deref() == Some("none") {
            return Ok(());
        }
        if node.has_attribute("filter") {
            eprintln!("three-rs: SvgLoader: Filters are not supported.");
        }

        let name = node_name(node);
        let has_transform = self.push_node_transform(node, name)?;
        let mut is_defs_node = false;
        let path = match name {
            "path" => match node.attribute("d") {
                Some(d) => path_data::parse_path(d)?,
                None => None,
            },
            "rect" => self.parse_rect_node(node),
            "polygon" => Some(self.parse_poly_node(node, true)?),
            "polyline" => Some(self.parse_poly_node(node, false)?),
            "circle" => self.parse_circle_node(node),
            "ellipse" => self.parse_ellipse_node(node),
            "line" => Some(self.parse_line_node(node)),
            "defs" | "clipPath" | "mask" | "pattern" | "marker" => {
                is_defs_node = true;
                None
            }
            "use" => {
                self.parse_use_node(node, &style)?;
                None
            }
            _ => None,
        };
        if let Some(path) = path {
            self.push_path(path, node, name, &mut style);
        }

        if !is_defs_node {
            for child in node.children() {
                // a symbol is only rendered when referenced by a use element
                if child.is_element() && node_name(child) == "symbol" {
                    continue;
                }
                self.parse_node(child, &style)?;
            }
        }

        if has_transform {
            self.transform_stack.pop();
        }
        Ok(())
    }

    fn push_path(&mut self, mut path: ShapePath, node: Node, name: &str, style: &mut SvgStyle) {
        // currentColor resolves to the element's own (inherited) color property
        let is_current_color = |value: &str| {
            let value = value.trim_matches(is_js_whitespace);
            value.eq_ignore_ascii_case("currentcolor")
        };
        if is_current_color(&style.fill) {
            style.fill.clone_from(&style.color);
        }
        if style.stroke.as_deref().is_some_and(is_current_color) {
            style.stroke = Some(style.color.clone());
        }
        if style.fill != "none" && !style.fill.starts_with("url") {
            path.color.set_style(&style.fill, COLOR_SPACE_SVG);
        }
        path.fill_rule = style.fill_rule;

        let transform = self.transform_stack.last().copied().unwrap_or_default();
        transform_path(&mut path, &transform);

        let mut style = style.clone();
        style.stroke_width *= get_transform_scale(&transform);
        let attributes = node
            .attributes()
            .filter(|attribute| attribute.namespace().is_none())
            .map(|attribute| (attribute.name().to_string(), attribute.value().to_string()));
        self.paths.push(SvgPath {
            path,
            style,
            node: SvgNode {
                name: name.to_string(),
                attributes: attributes.collect(),
            },
            transform,
            gradients: self.gradients.clone(),
        });
    }

    fn parse_use_node(&mut self, node: Node, style: &SvgStyle) -> Result<(), Error> {
        let href = href(node);
        // `href.substring( 1 )`
        let id = href.char_indices().nth(1).map_or("", |(i, _)| &href[i..]);
        // `node.viewportElement.getElementById( id )`
        let viewport = node.ancestors().skip(1);
        let viewport = viewport
            .into_iter()
            .find(|node| node.tag_name().name() == "svg");
        let used = viewport.and_then(|viewport| {
            let mut elements = viewport.descendants();
            elements.find(|node| !id.is_empty() && node.attribute("id") == Some(id))
        });
        let Some(used) = used else {
            eprintln!("three-rs: SvgLoader: 'use node' references non-existent node id: {id}");
            return Ok(());
        };
        if self.using.contains(&used.id()) || node.ancestors().any(|node| node == used) {
            return Err(error(format!("the use of #{id} leads back to itself")));
        }
        self.using.push(used.id());
        self.parse_node(used, style)?;
        self.using.pop();
        Ok(())
    }

    /// `parseStyle( node, style )`.
    fn parse_style(&self, node: Node, style: &SvgStyle) -> SvgStyle {
        let mut style = style.clone();

        let mut sheet = Declarations::default();
        let classes = node.attribute("class").unwrap_or("");
        let classes = classes
            .split(is_js_whitespace)
            .filter(|class| !class.is_empty())
            .map(|class| format!(".{class}"));
        let id = node.attribute("id").map(|id| format!("#{id}"));
        for selector in classes.chain(id) {
            if let Some(declarations) = self.stylesheets.get(&selector) {
                sheet.assign(declarations);
            }
        }
        let own = Declarations::parse(node.attribute("style").unwrap_or(""));

        let value = |name: &str| {
            let value = own.get(name).or_else(|| sheet.get(name));
            value.or_else(|| node.attribute(name))
        };
        let string = |name: &str| value(name).map(str::to_string);
        let number =
            |name: &str| value(name).map(|value| self.loader.parse_float_with_units(value));
        let clamp = |name: &str| number(name).map(|value| js_max(0.0, js_min(1.0, value)));
        let positive = |name: &str| number(name).map(|value| js_max(0.0, value));

        fn set<T>(field: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *field = value;
            }
        }
        set(&mut style.color, string("color"));
        set(&mut style.fill, string("fill"));
        set(&mut style.fill_opacity, clamp("fill-opacity"));
        let fill_rule = value("fill-rule").map(|rule| match rule {
            "evenodd" => FillRule::EvenOdd,
            _ => FillRule::NonZero,
        });
        set(&mut style.fill_rule, fill_rule);
        style.opacity = clamp("opacity").or(style.opacity);
        style.stroke = string("stroke").or(style.stroke);
        set(&mut style.stroke_opacity, clamp("stroke-opacity"));
        set(&mut style.stroke_width, positive("stroke-width"));
        let join = value("stroke-linejoin").map(|join| match join {
            "miter-clip" => StrokeLineJoin::MiterClip,
            "round" => StrokeLineJoin::Round,
            "bevel" => StrokeLineJoin::Bevel,
            _ => StrokeLineJoin::Miter,
        });
        set(&mut style.stroke_line_join, join);
        let cap = value("stroke-linecap").map(|cap| match cap {
            "round" => StrokeLineCap::Round,
            "square" => StrokeLineCap::Square,
            _ => StrokeLineCap::Butt,
        });
        set(&mut style.stroke_line_cap, cap);
        set(&mut style.stroke_miter_limit, positive("stroke-miterlimit"));
        style.visibility = string("visibility").or(style.visibility);
        style.display = string("display").or(style.display);
        style
    }

    /// `getNodeTransform( node )`, false for its null.
    fn push_node_transform(&mut self, node: Node, name: &str) -> Result<bool, Error> {
        let is_moved_use = name == "use" && (node.has_attribute("x") || node.has_attribute("y"));
        let text = node.attribute("transform");
        if text.is_none() && !is_moved_use {
            return Ok(false);
        }
        let mut transform = Matrix3::identity();
        if is_moved_use {
            let tx = self.loader.length_or_0(node, "x");
            let ty = self.loader.length_or_0(node, "y");
            transform.make_translation(tx, ty);
        }
        if let Some(text) = text {
            parse_transform(text, &mut transform)?;
        }
        if let Some(parent) = self.transform_stack.last() {
            transform.premultiply(parent);
        }
        self.transform_stack.push(transform);
        Ok(true)
    }

    /// According to <https://www.w3.org/TR/SVG/shapes.html#RectElementRXAttribute>
    /// rounded corner should be rendered to elliptical arc, but bezier curve
    /// does the job well enough.
    fn parse_rect_node(&self, node: Node) -> Option<ShapePath> {
        let length = |name| self.loader.length_or_0(node, name);
        let size = |name| {
            let value = node.attribute(name);
            value.map_or(f64::NAN, |value| self.loader.parse_float_with_units(value))
        };
        let (x, y, w, h) = (length("x"), length("y"), size("width"), size("height"));

        // Corner radii are clamped to half the width and height
        let radius = |name: &'static str, other: &'static str| {
            let name = if node.attribute(name).unwrap_or("").is_empty() {
                other
            } else {
                name
            };
            length(name)
        };
        let rx = js_min(radius("rx", "ry"), w / 2.0);
        let ry = js_min(radius("ry", "rx"), h / 2.0);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }

        // Ellipse arc to Bezier approximation Coefficient (Inversed). See:
        // https://spencermortensen.com/articles/bezier-circle/
        let bci = 1.0 - 0.551915024494;
        let is_round = rx != 0.0 || ry != 0.0;
        let mut path = ShapePath::new();

        // top left
        path.move_to(x + rx, y);

        // top right
        path.line_to(x + w - rx, y);
        if is_round {
            let (cx, cy) = (x + w - rx * bci, y + ry * bci);
            path.bezier_curve_to(cx, y, x + w, cy, x + w, y + ry);
        }

        // bottom right
        path.line_to(x + w, y + h - ry);
        if is_round {
            let (cx, cy) = (x + w - rx * bci, y + h - ry * bci);
            path.bezier_curve_to(x + w, cy, cx, y + h, x + w - rx, y + h);
        }

        // bottom left
        path.line_to(x + rx, y + h);
        if is_round {
            let (cx, cy) = (x + rx * bci, y + h - ry * bci);
            path.bezier_curve_to(cx, y + h, x, cy, x, y + h - ry);
        }

        // back to top left
        path.line_to(x, y + ry);
        if is_round {
            path.bezier_curve_to(x, y + ry * bci, x + rx * bci, y, x + rx, y);
        }
        Some(path)
    }

    /// `parsePolygonNode( node )` and `parsePolylineNode( node )`.
    fn parse_poly_node(&self, node: Node, auto_close: bool) -> Result<ShapePath, Error> {
        let mut path = ShapePath::new();
        for (x, y) in point_pairs(node.attribute("points").unwrap_or("")) {
            let x = self.loader.parse_float_with_units(x);
            let y = self.loader.parse_float_with_units(y);
            if path.sub_paths.is_empty() {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        let current = path.sub_paths.last_mut();
        let current = current.ok_or_else(|| error("a polygon or polyline has no points"))?;
        current.curve_path.auto_close = auto_close;
        Ok(path)
    }

    fn parse_circle_node(&self, node: Node) -> Option<ShapePath> {
        let length = |name| self.loader.length_or_0(node, name);
        let r = length("r");
        (r != 0.0).then(|| ellipse(length("cx"), length("cy"), r, r))
    }

    fn parse_ellipse_node(&self, node: Node) -> Option<ShapePath> {
        let length = |name| self.loader.length_or_0(node, name);
        let (rx, ry) = (length("rx"), length("ry"));
        (rx != 0.0 && ry != 0.0).then(|| ellipse(length("cx"), length("cy"), rx, ry))
    }

    fn parse_line_node(&self, node: Node) -> ShapePath {
        let length = |name| self.loader.length_or_0(node, name);
        let mut path = ShapePath::new();
        path.move_to(length("x1"), length("y1"));
        path.line_to(length("x2"), length("y2"));
        path
    }
}

fn ellipse(x: f64, y: f64, rx: f64, ry: f64) -> ShapePath {
    let mut sub_path = Path::new();
    sub_path.absellipse(x, y, rx, ry, 0.0, std::f64::consts::PI * 2.0, false, 0.0);
    let mut path = ShapePath::new();
    path.sub_paths.push(sub_path);
    path
}

/// The matches of `points`' regular expression,
/// `/(number)(?:\s*,\s*|\s+)(number)/g`.
fn point_pairs(points: &str) -> Vec<(&str, &str)> {
    /// The length of `[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?` at the start.
    fn number(s: &str) -> Option<usize> {
        let digits = |at: usize| {
            let rest = &s.as_bytes()[at..];
            rest.iter().take_while(|c| c.is_ascii_digit()).count()
        };
        let sign = |at: usize| usize::from(s[at..].starts_with(['+', '-']));
        let mut end = sign(0);
        let integer = digits(end);
        end += integer;
        let fraction = if s[end..].starts_with('.') {
            digits(end + 1)
        } else {
            0
        };
        if fraction > 0 {
            end += 1 + fraction;
        } else if integer == 0 {
            return None;
        }
        if s[end..].starts_with('e') {
            let start = end + 1 + sign(end + 1);
            let exponent = digits(start);
            if exponent > 0 {
                end = start + exponent;
            }
        }
        Some(end)
    }

    let mut pairs = Vec::new();
    let mut rest = points;
    while let Some(first) = rest.chars().next() {
        let pair = number(rest).and_then(|end| {
            let (x, after) = rest.split_at(end);
            let spaced = after.trim_start_matches(is_js_whitespace);
            let next = match spaced.strip_prefix(',') {
                Some(next) => next.trim_start_matches(is_js_whitespace),
                None if spaced.len() < after.len() => spaced,
                None => return None,
            };
            let (y, after) = next.split_at(number(next)?);
            Some(((x, y), after))
        });
        rest = match pair {
            Some((pair, after)) => {
                pairs.push(pair);
                after
            }
            None => &rest[first.len_utf8()..],
        };
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_pairs_match_the_regular_expression() {
        let pairs = |points| point_pairs(points);
        assert_eq!(pairs("1,2 3 , 4"), [("1", "2"), ("3", "4")]);
        assert_eq!(pairs("-1.5e2 .5"), [("-1.5e2", ".5")]);
        assert_eq!(pairs("10-20 30"), [("-20", "30")]);
        assert_eq!(pairs("1 2 3"), [("1", "2")]);
        assert_eq!(pairs("5. 1"), [("", ""); 0]);
    }

    #[test]
    fn gradient_urls() {
        assert_eq!(gradient_url(" url( '#a' ) "), Some("a"));
        assert_eq!(gradient_url("url(#a.b)"), Some("a.b"));
        assert_eq!(gradient_url("url(a)"), None);
        assert_eq!(gradient_url("url(#a) red"), None);
        assert_eq!(gradient_url("url(#)"), None);
    }

    #[test]
    fn a_document_that_cannot_be_read_is_an_error() {
        let svg = |body: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{body}</svg>");
        for body in [
            "<g>",
            "<polygon points=\"\"/>",
            "<path d=\"M 0 0 L 1,,1\"/>",
            "<g id=\"a\"><use href=\"#a\"/></g>",
            "<defs><g id=\"a\"><use href=\"#b\"/></g><g id=\"b\"><use href=\"#a\"/></g></defs>\
             <use href=\"#a\"/>",
        ] {
            assert!(SvgLoader::new().parse(&svg(body)).is_err(), "{body}");
        }
        assert!(SvgLoader::new().parse(&svg("<use href=\"#x\"/>")).is_ok());
    }
}
