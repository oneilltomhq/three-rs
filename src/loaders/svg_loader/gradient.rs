//! `parseGradients()` and `buildGradientTexture()`.

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node};

use super::css::Declarations;
use super::transform::parse_transform;
use super::{href, SvgLoader, SvgPath};
use crate::error::Error;
use crate::extras::Curve;
use crate::loaders::obj_loader::parse_float;
use crate::math::math_utils::{js_max, js_min};
use crate::math::{Box2, Color, ColorSpace, Matrix3, Vector2, Vector3};
use crate::textures::{MinFilter, Texture, Wrapping};

/// `gradient.gradientUnits`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SvgGradientUnits {
    /// `'objectBoundingBox'`, the default: the element's box is 0 to 1.
    #[default]
    ObjectBoundingBox,
    /// `'userSpaceOnUse'`.
    UserSpaceOnUse,
}

/// `gradient.spreadMethod`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SvgSpreadMethod {
    /// `'pad'`, the default.
    #[default]
    Pad,
    /// `'reflect'`.
    Reflect,
    /// `'repeat'`.
    Repeat,
}

/// `gradient.type`, with the coordinates that go with it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(missing_docs)]
pub enum SvgGradientKind {
    /// `'linearGradient'`.
    Linear { x1: f64, y1: f64, x2: f64, y2: f64 },
    /// `'radialGradient'`.
    Radial {
        cx: f64,
        cy: f64,
        r: f64,
        fx: f64,
        fy: f64,
    },
}

/// One of a gradient's `stops`.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgGradientStop {
    /// 0 to 1.
    pub offset: f64,
    /// `stop-color`, as written.
    pub color: String,
    /// `stop-opacity`.
    pub opacity: f64,
}

/// A `linearGradient` or `radialGradient`, with what it inherits by `href`.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgGradient {
    /// `type` and the coordinates.
    pub kind: SvgGradientKind,
    /// `gradientUnits`.
    pub gradient_units: SvgGradientUnits,
    /// `spreadMethod`.
    pub spread_method: SvgSpreadMethod,
    /// `gradientTransform`.
    pub gradient_transform: Option<Matrix3>,
    /// `stops`, by offset.
    pub stops: Vec<SvgGradientStop>,
}

const ATTRIBUTES: [&str; 12] = [
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "fx",
    "fy",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
];

#[derive(Clone)]
struct Entry<'a> {
    id: &'a str,
    is_radial: bool,
    attributes: HashMap<&'static str, &'a str>,
    stops: Option<Vec<SvgGradientStop>>,
    href: Option<&'a str>,
}

fn unit_interval(value: f64) -> f64 {
    js_max(0.0, js_min(1.0, value))
}

fn parse_stop(node: Node) -> SvgGradientStop {
    let style = Declarations::parse(node.attribute("style").unwrap_or(""));
    let value = |name| {
        let attribute = node.attribute(name).filter(|value| !value.is_empty());
        attribute.or_else(|| style.get(name)).map(str::to_string)
    };
    // Offsets are numbers or percentages
    let offset = node.attribute("offset").unwrap_or("0");
    let divisor = if offset.trim().ends_with('%') {
        100.0
    } else {
        1.0
    };
    SvgGradientStop {
        offset: unit_interval(parse_float(offset) / divisor),
        color: value("stop-color").unwrap_or_else(|| "#000".to_string()),
        opacity: value("stop-opacity").map_or(1.0, |value| unit_interval(parse_float(&value))),
    }
}

/// `parseGradients( xml )`.
pub(super) fn parse_gradients(
    loader: &SvgLoader,
    document: &Document,
) -> Result<HashMap<String, SvgGradient>, Error> {
    let mut parsed: Vec<Entry> = Vec::new();
    for node in document.descendants() {
        let is_radial = node.tag_name().name() == "radialGradient";
        if !is_radial && node.tag_name().name() != "linearGradient" {
            continue;
        }
        let Some(id) = node.attribute("id").filter(|id| !id.is_empty()) else {
            continue;
        };
        let stops: Vec<_> = node
            .descendants()
            .filter(|node| node.tag_name().name() == "stop")
            .map(parse_stop)
            .collect();
        let entry = Entry {
            id,
            is_radial,
            attributes: ATTRIBUTES
                .into_iter()
                .filter_map(|name| Some((name, node.attribute(name)?)))
                .collect(),
            stops: (!stops.is_empty()).then_some(stops),
            href: href(node).strip_prefix('#'),
        };
        match parsed.iter_mut().find(|entry| entry.id == id) {
            Some(old) => *old = entry,
            None => parsed.push(entry),
        }
    }

    let index: HashMap<_, _> = parsed.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    for i in 0..parsed.len() {
        inherit(&mut parsed, &index, i);
    }
    let gradients = parsed.into_iter().map(|entry| {
        let id = entry.id.to_string();
        Ok((id, entry.into_gradient(loader)?))
    });
    gradients.collect()
}

/// `inherit( id, new Set() )`: the entry takes what it lacks from the one it
/// refers to, once that has done the same.
fn inherit(parsed: &mut [Entry], index: &HashMap<&str, usize>, entry: usize) {
    let mut chain = vec![entry];
    let mut visited = HashSet::from([entry]);
    while let Some(&parent) = parsed[chain[chain.len() - 1]]
        .href
        .and_then(|href| index.get(href))
    {
        chain.push(parent);
        if !visited.insert(parent) {
            break;
        }
    }
    for pair in chain.windows(2).rev() {
        let parent = parsed[pair[1]].clone();
        let entry = &mut parsed[pair[0]];
        if entry.stops.is_none() {
            entry.stops = parent.stops;
        }
        for (name, value) in parent.attributes {
            entry.attributes.entry(name).or_insert(value);
        }
    }
}

impl Entry<'_> {
    fn into_gradient(self, loader: &SvgLoader) -> Result<SvgGradient, Error> {
        let attribute = |name| self.attributes.get(name).copied();
        let gradient_units = match attribute("gradientUnits") {
            Some("userSpaceOnUse") => SvgGradientUnits::UserSpaceOnUse,
            _ => SvgGradientUnits::ObjectBoundingBox,
        };
        let gradient_transform = match attribute("gradientTransform") {
            None | Some("") => None,
            Some(text) => {
                let mut transform = Matrix3::identity();
                parse_transform(text, &mut transform)?;
                Some(transform)
            }
        };
        let coord = |name, default: f64| match attribute(name) {
            None => default,
            Some(text) if text.ends_with('%') => parse_float(text) / 100.0,
            Some(text) => loader.parse_float_with_units(text),
        };
        // Of the box, or nothing
        let of_box = |share: f64| match gradient_units {
            SvgGradientUnits::ObjectBoundingBox => share,
            SvgGradientUnits::UserSpaceOnUse => 0.0,
        };
        let kind = if self.is_radial {
            let (cx, cy) = (coord("cx", of_box(0.5)), coord("cy", of_box(0.5)));
            SvgGradientKind::Radial {
                cx,
                cy,
                r: coord("r", of_box(0.5)),
                fx: coord("fx", cx),
                fy: coord("fy", cy),
            }
        } else {
            SvgGradientKind::Linear {
                x1: coord("x1", 0.0),
                y1: coord("y1", 0.0),
                x2: coord("x2", of_box(1.0)),
                y2: coord("y2", 0.0),
            }
        };
        let mut stops = self.stops.unwrap_or_default();
        stops.sort_by(|a, b| {
            let order = a.offset.partial_cmp(&b.offset);
            order.unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(SvgGradient {
            kind,
            gradient_units,
            spread_method: match attribute("spreadMethod") {
                Some("reflect") => SvgSpreadMethod::Reflect,
                Some("repeat") => SvgSpreadMethod::Repeat,
                _ => SvgSpreadMethod::Pad,
            },
            gradient_transform,
            stops,
        })
    }
}

const RESOLUTION: u32 = 256;

/// `buildGradientTexture( gradient, shapePath )`: the gradient, with a texture
/// matrix that takes the path's own coordinates as UVs.
pub(super) fn build_gradient_texture(gradient: &SvgGradient, path: &SvgPath) -> Option<Texture> {
    if gradient.stops.is_empty() {
        return None;
    }

    // Gradient space to world: worldTransform · bbox · gradientTransform.
    let mut to_world = path.transform;
    if gradient.gradient_units == SvgGradientUnits::ObjectBoundingBox {
        // Path points are in world space (transformPath already applied the
        // world transform), so invert that first.
        let bbox = compute_local_bbox(path)?;
        let size = bbox.get_size();
        let mut scale = Matrix3::identity();
        scale.set(
            size.x, 0.0, bbox.min.x, 0.0, size.y, bbox.min.y, 0.0, 0.0, 1.0,
        );
        to_world.multiply(&scale);
    }
    if let Some(transform) = &gradient.gradient_transform {
        to_world.multiply(transform);
    }

    let mut matrix = Matrix3::identity();
    let texture = match gradient.kind {
        SvgGradientKind::Linear { x1, y1, x2, y2 } => {
            // 1D bake along the gradient vector.
            let world = |x: f64, y: f64| *Vector3::new(x, y, 1.0).apply_matrix3(&to_world);
            let (p1, p2) = (world(x1, y1), world(x2, y2));
            let (dx, dy) = (p2.x - p1.x, p2.y - p1.y);
            let len2 = Some(dx * dx + dy * dy).filter(|len2| *len2 > 0.0);
            let len2 = len2.unwrap_or(1e-20);
            let (a, b) = (dx / len2, dy / len2);
            let c = -(a * p1.x + b * p1.y);
            // M * (vx, vy, 1) = (t, 0.5, 1)
            matrix.set(a, b, c, 0.0, 0.0, 0.5, 0.0, 0.0, 1.0);

            bake(1, &gradient.stops, |x, _| Some(x))
        }
        SvgGradientKind::Radial { cx, cy, r, fx, fy } => {
            // 2D bake in gradient space, covering [cx-r, cx+r]²; transforms are
            // applied through the UV matrix.
            if r <= 0.0 || to_world.determinant() == 0.0 {
                return None;
            }
            let (min_x, min_y, span) = (cx - r, cy - r, 2.0 * r);

            // UV matrix: world to gradient space to normalized canvas UV.
            let (sx, sy) = (-min_x / span, -min_y / span);
            matrix.set(1.0 / span, 0.0, sx, 0.0, 1.0 / span, sy, 0.0, 0.0, 1.0);
            matrix.multiply(to_world.invert());

            let focus = Vector2::new(fx, fy);
            let to_center = Vector2::new(cx - fx, cy - fy);
            bake(RESOLUTION, &gradient.stops, |x, y| {
                let point = Vector2::new(min_x + x * span - focus.x, min_y + y * span - focus.y);
                radial_offset(point, to_center, r)
            })
        }
    };

    texture.set_color_space(ColorSpace::Srgb);
    texture.set_flip_y(false);
    let wrap = match gradient.spread_method {
        SvgSpreadMethod::Reflect => Wrapping::MirroredRepeat,
        SvgSpreadMethod::Repeat => Wrapping::Repeat,
        SvgSpreadMethod::Pad => Wrapping::ClampToEdge,
    };
    texture.set_wrapping(wrap, wrap);
    // Mipmaps would blur radial gradients that are squeezed into thin ellipses
    if matches!(gradient.kind, SvgGradientKind::Radial { .. }) {
        texture.set_generate_mipmaps(false);
        texture.set_min_filter(MinFilter::Linear);
    }
    texture.set_matrix(matrix);
    Some(texture)
}

fn compute_local_bbox(path: &SvgPath) -> Option<Box2> {
    let mut inverse = path.transform;
    inverse.invert();
    let mut bbox = Box2::default();
    bbox.make_empty();
    for sub_path in &path.path.sub_paths {
        for mut point in sub_path.get_points(12) {
            bbox.expand_by_point(point.apply_matrix3(&inverse));
        }
    }
    (!bbox.is_empty()).then_some(bbox)
}

/// Where `point` is in a canvas' `createRadialGradient( 0, 0, 0, center.x,
/// center.y, r )`: the largest `t` whose circle, of radius `t r` around
/// `t center`, goes through it. None does outside the cone of a focus that is
/// not in the circle.
fn radial_offset(point: Vector2, center: Vector2, r: f64) -> Option<f64> {
    let a = center.dot(&center) - r * r;
    let b = point.dot(&center);
    let c = point.dot(&point);
    let t = if a == 0.0 {
        c / (2.0 * b)
    } else {
        // `a` is negative with the focus in the circle; then the roots have
        // different signs.
        (b + (b * b - a * c).sqrt() * a.signum()) / a
    };
    (t >= 0.0).then_some(t)
}

/// `ctx.fillRect()` with the stops, on a canvas 256 wide. `offset` is from a
/// pixel's centre, in 0 to 1, to where it is among them.
fn bake(
    height: u32,
    stops: &[SvgGradientStop],
    offset: impl Fn(f64, f64) -> Option<f64>,
) -> Texture {
    let stops: Vec<_> = stops
        .iter()
        .map(|stop| {
            let mut color = Color::new(0.0, 0.0, 0.0);
            color.set_style(&stop.color, ColorSpace::Srgb);
            let color = color.get_rgb(ColorSpace::Srgb);
            (stop.offset, [color.r, color.g, color.b, stop.opacity])
        })
        .collect();
    let color_at = |t: f64| {
        let after = stops.partition_point(|(offset, _)| *offset <= t);
        let Some((to, to_color)) = stops.get(after) else {
            return stops[stops.len() - 1].1;
        };
        let Some((from, from_color)) = after.checked_sub(1).map(|before| stops[before]) else {
            return *to_color;
        };
        let t = (t - from) / (to - from);
        std::array::from_fn(|i| from_color[i] + (to_color[i] - from_color[i]) * t)
    };

    let mut data = Vec::with_capacity((RESOLUTION * height * 4) as usize);
    for y in 0..height {
        for x in 0..RESOLUTION {
            let center = |at: u32, size: u32| (f64::from(at) + 0.5) / f64::from(size);
            let offset = offset(center(x, RESOLUTION), center(y, height));
            let color = offset.map_or([0.0; 4], &color_at);
            data.extend(color.map(|c| (c * 255.0).round() as u8));
        }
    }
    Texture::new(RESOLUTION, height, Some(data))
}
