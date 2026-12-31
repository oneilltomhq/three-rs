//! Port of `three.js/src/math/Color.js`.
//!
//! three.js' colour management is on by default: a hex literal is interpreted
//! as sRGB and stored in the working colour space (linear-sRGB), which is what
//! the renderer then uses as a clear value. The working space here is always
//! `LinearSRGBColorSpace` and the only other space with a transfer function is
//! `SRGBColorSpace`, so the `ColorManagement.convert()` machinery collapses to
//! the two transfer functions below (the primaries never differ, and
//! `NoColorSpace` converts nothing).

use super::math_utils::{clamp, euclidean_modulo, js_max, js_min, lerp};
use super::vector3::js_round;

use super::{ColorSpace, Matrix3, Transfer, Vector3};

/// The `{ h, s, l }` object `Color.getHSL()` fills in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsl {
    /// Hue, in 0..1.
    pub h: f64,
    /// Saturation, in 0..1.
    pub s: f64,
    /// Lightness, in 0..1.
    pub l: f64,
}

/// `_colorKeywords`, sorted.
#[rustfmt::skip]
static COLOR_KEYWORDS: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

/// `/^(\w+)\(([^\)]*)\)/`: a function's name and what is in its parentheses.
fn css_function(style: &str) -> Option<(&str, &str)> {
    let (name, rest) = style.split_once('(')?;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    (!name.is_empty() && name.chars().all(is_word)).then_some(())?;
    Some((name, rest.split_once(')')?.0))
}

/// `/^\#([A-Fa-f\d]+)$/`.
fn css_hex(style: &str) -> Option<&str> {
    let hex = style.strip_prefix('#').filter(|hex| !hex.is_empty())?;
    hex.bytes().all(|c| c.is_ascii_hexdigit()).then_some(hex)
}

/// `\d+`.
fn css_integer(s: &str) -> Option<f64> {
    let is_digits = !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    is_digits.then(|| s.parse().ok())?
}

/// `\d+(?:\.\d+)?|\.\d+`.
fn css_number(s: &str) -> Option<f64> {
    let (integer, fraction) = s.split_once('.').unwrap_or((s, "0"));
    (s.starts_with('.') || css_integer(integer).is_some()).then_some(())?;
    css_integer(fraction)?;
    s.parse().ok()
}

fn css_percentage(s: &str) -> Option<f64> {
    css_number(s.strip_suffix('%')?)
}

/// Port of `three.js/src/math/Color.js`'s `Color` class: an RGB color, stored
/// in the working color space (linear-sRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// The red channel.
    pub r: f64,
    /// The green channel.
    pub g: f64,
    /// The blue channel.
    pub b: f64,
}

impl Default for Color {
    /// `new Color()` — three.js' constructor initialises to white before
    /// applying its arguments, so a no-argument `Color` is white.
    fn default() -> Self {
        Self::new(1.0, 1.0, 1.0)
    }
}

impl Color {
    /// `new Color( r, g, b )` / `setRGB( r, g, b )` with the working colour
    /// space, i.e. the components are stored as given.
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    /// `new Color( hex )` — `setHex( hex, SRGBColorSpace )`.
    pub fn from_hex(hex: u32) -> Self {
        let mut c = Self::default();
        c.set_hex(hex, ColorSpace::Srgb);
        c
    }

    /// `Color.setScalar()`.
    pub fn set_scalar(&mut self, scalar: f64) -> &mut Self {
        self.r = scalar;
        self.g = scalar;
        self.b = scalar;
        self
    }

    /// `Color.setHex()`.
    pub fn set_hex(&mut self, hex: u32, color_space: ColorSpace) -> &mut Self {
        self.r = ((hex >> 16) & 255) as f64 / 255.0;
        self.g = ((hex >> 8) & 255) as f64 / 255.0;
        self.b = (hex & 255) as f64 / 255.0;

        self.color_space_to_working(color_space)
    }

    /// `Color.setRGB()`.
    pub fn set_rgb(&mut self, r: f64, g: f64, b: f64, color_space: ColorSpace) -> &mut Self {
        self.r = r;
        self.g = g;
        self.b = b;

        self.color_space_to_working(color_space)
    }

    /// `Color.setHSL()`. `h`, `s` and `l` are in 0..1.
    pub fn set_hsl(&mut self, h: f64, s: f64, l: f64, color_space: ColorSpace) -> &mut Self {
        let h = euclidean_modulo(h, 1.0);
        let s = clamp(s, 0.0, 1.0);
        let l = clamp(l, 0.0, 1.0);

        if s == 0.0 {
            self.r = l;
            self.g = l;
            self.b = l;
        } else {
            let p = if l <= 0.5 {
                l * (1.0 + s)
            } else {
                l + s - (l * s)
            };
            let q = (2.0 * l) - p;

            self.r = hue2rgb(q, p, h + 1.0 / 3.0);
            self.g = hue2rgb(q, p, h);
            self.b = hue2rgb(q, p, h - 1.0 / 3.0);
        }

        self.color_space_to_working(color_space)
    }

    /// `Color.copy()`.
    pub fn copy(&mut self, color: &Self) -> &mut Self {
        *self = *color;
        self
    }

    /// `Color.copySRGBToLinear()`.
    pub fn copy_srgb_to_linear(&mut self, color: &Self) -> &mut Self {
        self.r = srgb_to_linear(color.r);
        self.g = srgb_to_linear(color.g);
        self.b = srgb_to_linear(color.b);
        self
    }

    /// `Color.copyLinearToSRGB()`.
    pub fn copy_linear_to_srgb(&mut self, color: &Self) -> &mut Self {
        self.r = linear_to_srgb(color.r);
        self.g = linear_to_srgb(color.g);
        self.b = linear_to_srgb(color.b);
        self
    }

    /// `Color.convertSRGBToLinear()`.
    pub fn convert_srgb_to_linear(&mut self) -> &mut Self {
        let c = *self;
        self.copy_srgb_to_linear(&c)
    }

    /// `Color.convertLinearToSRGB()`.
    pub fn convert_linear_to_srgb(&mut self) -> &mut Self {
        let c = *self;
        self.copy_linear_to_srgb(&c)
    }

    /// `Color.setStyle( style, colorSpace )`: a CSS colour, one of `rgb()`,
    /// `rgba()`, `hsl()` or `hsla()` with commas, `#rgb`, `#rrggbb` or a name.
    /// An alpha is ignored. Anything else leaves the colour as it is, with a
    /// warning where three.js has one.
    pub fn set_style(&mut self, style: &str, color_space: ColorSpace) -> &mut Self {
        if let Some((name, components)) = css_function(style) {
            // rgb / hsl
            let is_hsl = matches!(name, "hsl" | "hsla");
            if !is_hsl && !matches!(name, "rgb" | "rgba") {
                eprintln!("three-rs: Color: Unknown color model {style}");
                return self;
            }
            let parts: Vec<&str> = components.split(',').map(str::trim).collect();
            let (components, alpha) = match parts[..] {
                [a, b, c] => ([a, b, c], "1"),
                [a, b, c, alpha] => ([a, b, c], alpha),
                _ => return self,
            };
            if css_number(alpha).is_none() {
                return self;
            }
            if is_hsl {
                // hsl(120,50%,50%) hsla(120,50%,50%,0.5) hsl(-120,50%,50%)
                let [h, s, l] = components;
                let hue = css_number(h.strip_prefix(['+', '-']).unwrap_or(h));
                if let (Some(hue), Some(s), Some(l)) = (hue, css_percentage(s), css_percentage(l)) {
                    let hue = if h.starts_with('-') { -hue } else { hue };
                    self.set_hsl(hue / 360.0, s / 100.0, l / 100.0, color_space);
                }
            } else if let [Some(r), Some(g), Some(b)] = components.map(css_integer) {
                // rgb(255,0,0) rgba(255,0,0,0.5)
                let [r, g, b] = [r, g, b].map(|c| c.min(255.0) / 255.0);
                self.set_rgb(r, g, b, color_space);
            } else if let [Some(r), Some(g), Some(b)] = components.map(css_percentage) {
                // rgb(100%,0%,0%) rgba(100%,0%,0%,0.5) rgb(50.5%,0%,0%)
                let [r, g, b] = [r, g, b].map(|c| c.min(100.0) / 100.0);
                self.set_rgb(r, g, b, color_space);
            }
        } else if let Some(hex) = css_hex(style) {
            match (hex.len(), u32::from_str_radix(hex, 16)) {
                (3, Ok(hex)) => {
                    // #ff0
                    let digits = [hex >> 8, (hex >> 4) & 15, hex & 15];
                    let [r, g, b] = digits.map(|c| f64::from(c) / 15.0);
                    self.set_rgb(r, g, b, color_space);
                }
                (6, Ok(hex)) => {
                    // #ff0000
                    self.set_hex(hex, color_space);
                }
                _ => eprintln!("three-rs: Color: Invalid hex color {style}"),
            }
        } else if !style.is_empty() {
            self.set_color_name(style, color_space);
        }
        self
    }

    /// `Color.setColorName( style, colorSpace )`: one of CSS' named colours. An
    /// unknown name warns and leaves the colour as it is.
    pub fn set_color_name(&mut self, style: &str, color_space: ColorSpace) -> &mut Self {
        let name = style.to_lowercase();
        match COLOR_KEYWORDS.binary_search_by(|(keyword, _)| (*keyword).cmp(name.as_str())) {
            Ok(i) => {
                self.set_hex(COLOR_KEYWORDS[i].1, color_space);
            }
            Err(_) => eprintln!("three-rs: Color: Unknown color {style}"),
        }
        self
    }

    /// `Color.getHex()`.
    pub fn get_hex(&self, color_space: ColorSpace) -> u32 {
        let mut c = *self;
        c.working_to_color_space(color_space);

        (js_round(clamp(c.r * 255.0, 0.0, 255.0)) as u32) * 65536
            + (js_round(clamp(c.g * 255.0, 0.0, 255.0)) as u32) * 256
            + (js_round(clamp(c.b * 255.0, 0.0, 255.0)) as u32)
    }

    /// `Color.getHexString()`.
    pub fn get_hex_string(&self, color_space: ColorSpace) -> String {
        format!("{:06x}", self.get_hex(color_space))
    }

    /// `Color.getHSL()`.
    pub fn get_hsl(&self, color_space: ColorSpace) -> Hsl {
        let mut c = *self;
        c.working_to_color_space(color_space);

        let (r, g, b) = (c.r, c.g, c.b);

        let max = js_max(js_max(r, g), b);
        let min = js_min(js_min(r, g), b);

        let hue;
        let saturation;
        let lightness = (min + max) / 2.0;

        if min == max {
            hue = 0.0;
            saturation = 0.0;
        } else {
            let delta = max - min;

            saturation = if lightness <= 0.5 {
                delta / (max + min)
            } else {
                delta / (2.0 - max - min)
            };

            let h = if max == r {
                (g - b) / delta + if g < b { 6.0 } else { 0.0 }
            } else if max == g {
                (b - r) / delta + 2.0
            } else {
                (r - g) / delta + 4.0
            };

            hue = h / 6.0;
        }

        Hsl {
            h: hue,
            s: saturation,
            l: lightness,
        }
    }

    /// `Color.getRGB()`.
    pub fn get_rgb(&self, color_space: ColorSpace) -> Self {
        let mut c = *self;
        c.working_to_color_space(color_space);
        c
    }

    /// `Color.getStyle()`, `SRGBColorSpace`.
    pub fn get_style(&self) -> String {
        let c = self.get_rgb(ColorSpace::Srgb);

        format!(
            "rgb({},{},{})",
            js_round(c.r * 255.0),
            js_round(c.g * 255.0),
            js_round(c.b * 255.0)
        )
    }

    /// `Color.offsetHSL()`.
    pub fn offset_hsl(&mut self, h: f64, s: f64, l: f64) -> &mut Self {
        let hsl = self.get_hsl(ColorSpace::LinearSrgb);
        self.set_hsl(hsl.h + h, hsl.s + s, hsl.l + l, ColorSpace::LinearSrgb)
    }

    /// `Color.add()`.
    pub fn add(&mut self, color: &Self) -> &mut Self {
        self.r += color.r;
        self.g += color.g;
        self.b += color.b;
        self
    }

    /// `Color.addColors()`.
    pub fn add_colors(&mut self, color1: &Self, color2: &Self) -> &mut Self {
        self.r = color1.r + color2.r;
        self.g = color1.g + color2.g;
        self.b = color1.b + color2.b;
        self
    }

    /// `Color.addScalar()`.
    pub fn add_scalar(&mut self, s: f64) -> &mut Self {
        self.r += s;
        self.g += s;
        self.b += s;
        self
    }

    /// `Color.sub()` — clamps at zero.
    pub fn sub(&mut self, color: &Self) -> &mut Self {
        self.r = js_max(0.0, self.r - color.r);
        self.g = js_max(0.0, self.g - color.g);
        self.b = js_max(0.0, self.b - color.b);
        self
    }

    /// `Color.multiply()`.
    pub fn multiply(&mut self, color: &Self) -> &mut Self {
        self.r *= color.r;
        self.g *= color.g;
        self.b *= color.b;
        self
    }

    /// `Color.multiplyScalar()`.
    pub fn multiply_scalar(&mut self, s: f64) -> &mut Self {
        self.r *= s;
        self.g *= s;
        self.b *= s;
        self
    }

    /// `Color.lerp()`.
    pub fn lerp(&mut self, color: &Self, alpha: f64) -> &mut Self {
        self.r += (color.r - self.r) * alpha;
        self.g += (color.g - self.g) * alpha;
        self.b += (color.b - self.b) * alpha;
        self
    }

    /// `Color.lerpColors()`.
    pub fn lerp_colors(&mut self, color1: &Self, color2: &Self, alpha: f64) -> &mut Self {
        self.r = color1.r + (color2.r - color1.r) * alpha;
        self.g = color1.g + (color2.g - color1.g) * alpha;
        self.b = color1.b + (color2.b - color1.b) * alpha;
        self
    }

    /// `Color.lerpHSL()`.
    pub fn lerp_hsl(&mut self, color: &Self, alpha: f64) -> &mut Self {
        let mut a = self.get_hsl(ColorSpace::LinearSrgb);
        let mut b = color.get_hsl(ColorSpace::LinearSrgb);

        // Hue is undefined for gray: take it from the other color.

        if a.s == 0.0 {
            a.h = b.h;
        }
        if b.s == 0.0 {
            b.h = a.h;
        }

        let h = lerp(a.h, b.h, alpha);
        let s = lerp(a.s, b.s, alpha);
        let l = lerp(a.l, b.l, alpha);

        self.set_hsl(h, s, l, ColorSpace::LinearSrgb)
    }

    /// `Color.setFromVector3()`.
    pub fn set_from_vector3(&mut self, v: &Vector3) -> &mut Self {
        self.r = v.x;
        self.g = v.y;
        self.b = v.z;
        self
    }

    /// `Color.applyMatrix3()`.
    pub fn apply_matrix3(&mut self, m: &Matrix3) -> &mut Self {
        let (r, g, b) = (self.r, self.g, self.b);
        let e = &m.elements;

        self.r = e[0] * r + e[3] * g + e[6] * b;
        self.g = e[1] * r + e[4] * g + e[7] * b;
        self.b = e[2] * r + e[5] * g + e[8] * b;

        self
    }

    /// `Color.equals()`.
    pub fn equals(&self, c: &Self) -> bool {
        c.r == self.r && c.g == self.g && c.b == self.b
    }

    /// `Color.fromArray()`.
    pub fn from_array(&mut self, array: &[f64], offset: usize) -> &mut Self {
        self.r = array[offset];
        self.g = array[offset + 1];
        self.b = array[offset + 2];
        self
    }

    /// `Color.toArray()`.
    pub fn to_array(&self) -> [f64; 3] {
        [self.r, self.g, self.b]
    }

    /// `ColorManagement.colorSpaceToWorking()`: the working space is
    /// linear-sRGB, so only an sRGB source needs decoding.
    fn color_space_to_working(&mut self, source: ColorSpace) -> &mut Self {
        if source.transfer() == Transfer::Srgb {
            self.r = srgb_to_linear(self.r);
            self.g = srgb_to_linear(self.g);
            self.b = srgb_to_linear(self.b);
        }
        self
    }

    /// `ColorManagement.workingToColorSpace()`.
    fn working_to_color_space(&mut self, target: ColorSpace) -> &mut Self {
        if target.transfer() == Transfer::Srgb {
            self.r = linear_to_srgb(self.r);
            self.g = linear_to_srgb(self.g);
            self.b = linear_to_srgb(self.b);
        }
        self
    }
}

/// `Color.js`' `hue2rgb()`.
fn hue2rgb(p: f64, q: f64, t: f64) -> f64 {
    let mut t = t;

    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }

    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * 6.0 * (2.0 / 3.0 - t);
    }

    p
}

/// `ColorManagement.SRGBToLinear()`.
pub(crate) fn srgb_to_linear(c: f64) -> f64 {
    if c < 0.04045 {
        c * 0.0773993808
    } else {
        (c * 0.9478672986 + 0.0521327014).powf(2.4)
    }
}

/// `ColorManagement.LinearToSRGB()`.
pub(crate) fn linear_to_srgb(c: f64) -> f64 {
    if c < 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(0.41666) - 0.055
    }
}
