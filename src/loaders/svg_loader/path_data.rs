//! `parsePathNode()` and what it is made of: a path element's `d`.

use super::error;
use crate::error::Error;
use crate::extras::ShapePath;
use crate::loaders::obj_loader::is_js_whitespace;
use crate::math::math_utils::js_max;
use crate::math::Vector2;

/// `parseFloats( input, flags, stride )`, from
/// <https://github.com/ppvg/svg-numbers> (MIT License). With `arc`, the
/// numbers come in sevens whose fourth and fifth are one-digit flags.
pub(super) fn parse_floats(input: &str, arc: bool) -> Result<Vec<f64>, Error> {
    #[derive(PartialEq)]
    enum State {
        Separator,
        Integer,
        Float,
        Exponent,
    }

    /// `newNumber()`.
    fn new_number(result: &mut Vec<f64>, number: &mut String, exponent: &mut String) {
        // `Number( … )`
        let value = |s: &str| s.parse().unwrap_or(f64::NAN);
        if !number.is_empty() {
            result.push(if exponent.is_empty() {
                value(number)
            } else {
                value(number) * 10f64.powf(value(exponent))
            });
        }
        number.clear();
        exponent.clear();
    }

    let is_whitespace = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
    let is_sign = |c: char| matches!(c, '-' | '+');
    let is_one_sign = |s: &str| matches!(s, "-" | "+");
    let is_exponent = |c: char| matches!(c, 'e' | 'E');

    let mut state = State::Separator;
    let mut seen_comma = true;
    let (mut number, mut exponent) = (String::new(), String::new());
    let mut result = Vec::new();

    for (i, current) in input.chars().enumerate() {
        let unexpected = || error(format!("Unexpected character \"{current}\" at index {i}."));

        // check for flags
        if arc && matches!(result.len() % 7, 3 | 4) && matches!(current, '0' | '1') {
            state = State::Integer;
            number = current.to_string();
            new_number(&mut result, &mut number, &mut exponent);
            continue;
        }

        match state {
            // parse until next number
            State::Separator => {
                if is_whitespace(current) {
                    continue;
                }
                if current.is_ascii_digit() || is_sign(current) {
                    state = State::Integer;
                    number = current.to_string();
                    continue;
                }
                if current == '.' {
                    state = State::Float;
                    number = current.to_string();
                    continue;
                }
                // throw on double commas (e.g. "1, , 2")
                if current == ',' && seen_comma {
                    return Err(unexpected());
                }
            }
            State::Integer | State::Float => {
                if current.is_ascii_digit() {
                    number.push(current);
                    continue;
                }
                if current == '.' && state == State::Integer {
                    number.push(current);
                    state = State::Float;
                    continue;
                }
                if is_exponent(current) {
                    state = State::Exponent;
                    continue;
                }
                // throw on double signs ("-+1"), but not on sign as separator
                // ("-1-2"), and on double decimal points (e.g. "1..2")
                let double_sign =
                    state == State::Integer && is_sign(current) && is_one_sign(&number);
                if double_sign || (current == '.' && number.ends_with('.')) {
                    return Err(unexpected());
                }
            }
            State::Exponent => {
                if current.is_ascii_digit() || (is_sign(current) && exponent.is_empty()) {
                    exponent.push(current);
                    continue;
                }
                if is_sign(current) && is_one_sign(&exponent) {
                    return Err(unexpected());
                }
            }
        }

        // end of number
        new_number(&mut result, &mut number, &mut exponent);
        if is_whitespace(current) || current == ',' {
            state = State::Separator;
            seen_comma = current == ',';
        } else if is_sign(current) || current == '.' {
            state = if current == '.' {
                State::Float
            } else {
                State::Integer
            };
            number.push(current);
        } else {
            return Err(unexpected());
        }
    }

    // add the last number found (if any)
    new_number(&mut result, &mut number, &mut exponent);
    Ok(result)
}

fn get_reflection(a: f64, b: f64) -> f64 {
    a - (b - a)
}

/// `d.match( /[a-df-z][^a-df-z]*/ig )`, each as its letter and the rest.
fn commands(d: &str) -> impl Iterator<Item = (char, &str)> {
    let is_command = |c: char| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E');
    let mut rest = d.find(is_command).map_or("", |start| &d[start..]);
    std::iter::from_fn(move || {
        let letter = rest.chars().next()?;
        let end = rest[1..].find(is_command).map_or(rest.len(), |end| end + 1);
        let data = rest[1..end].trim_matches(is_js_whitespace);
        rest = &rest[end..];
        Some((letter, data))
    })
}

/// `parsePathNode( node )`, given its `d`.
pub(super) fn parse_path(d: &str) -> Result<Option<ShapePath>, Error> {
    if d.is_empty() || d == "none" {
        return Ok(None);
    }

    let mut path = ShapePath::new();
    let mut point = Vector2::default();
    let mut control = Vector2::default();
    let mut first_point = Vector2::default();
    let mut is_path_closed = false;

    let mut commands = commands(d).peekable();
    if commands.peek().is_none() {
        return Err(error(format!("a path of no commands: {d}")));
    }

    for (letter, data) in commands {
        let kind = letter.to_ascii_uppercase();

        if is_path_closed {
            // commands after Z without M start a new subpath at the initial point
            if !matches!(kind, 'M' | 'Z') {
                path.move_to(first_point.x, first_point.y);
            }
            is_path_closed = false;
        }

        let stride = match kind {
            'H' | 'V' => 1,
            'M' | 'L' | 'T' => 2,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            'Z' => 0,
            _ => {
                eprintln!("three-rs: SvgLoader: {letter}{data}");
                continue;
            }
        };
        let numbers = if kind == 'Z' {
            Vec::new()
        } else {
            parse_floats(data, kind == 'A')?
        };
        // `path.currentPath` is null.
        if path.sub_paths.is_empty() && (kind == 'Z' || (kind != 'M' && !numbers.is_empty())) {
            return Err(error("a path that does not start with a moveto"));
        }

        if kind == 'Z' {
            let current = path.sub_paths.last_mut().expect("checked above");
            current.curve_path.auto_close = true;
            if !current.curve_path.curves.is_empty() {
                // Reset point to beginning of Path
                point = first_point;
                current.current_point = point;
                is_path_closed = true;
            }
            continue;
        }

        for (j, numbers) in numbers.chunks(stride).enumerate() {
            let number = |i: usize| numbers.get(i).copied().unwrap_or(f64::NAN);
            let origin = if letter.is_ascii_lowercase() {
                point
            } else {
                Vector2::default()
            };
            // An absolute coordinate is not added to 0, which would lose a -0.
            let offset = |origin: f64, i: usize| {
                if letter.is_ascii_lowercase() {
                    origin + number(i)
                } else {
                    number(i)
                }
            };
            let at = |i: usize| Vector2::new(offset(origin.x, i), offset(origin.y, i + 1));
            let start = point;

            match kind {
                'M' => {
                    point = at(0);
                    control = point;
                    if j == 0 {
                        path.move_to(point.x, point.y);
                        first_point = point;
                    } else {
                        path.line_to(point.x, point.y);
                    }
                }
                'H' | 'V' | 'L' => {
                    match kind {
                        'H' => point.x = offset(origin.x, 0),
                        'V' => point.y = offset(origin.y, 0),
                        _ => point = at(0),
                    }
                    control = point;
                    path.line_to(point.x, point.y);
                }
                'C' | 'S' => {
                    let reflection = Vector2::new(
                        get_reflection(point.x, control.x),
                        get_reflection(point.y, control.y),
                    );
                    let (first, i) = if kind == 'C' {
                        (at(0), 2)
                    } else {
                        (reflection, 0)
                    };
                    control = at(i);
                    point = at(i + 2);
                    path.bezier_curve_to(first.x, first.y, control.x, control.y, point.x, point.y);
                }
                'Q' | 'T' => {
                    let i = if kind == 'Q' {
                        control = at(0);
                        2
                    } else {
                        control = Vector2::new(
                            get_reflection(point.x, control.x),
                            get_reflection(point.y, control.y),
                        );
                        0
                    };
                    point = at(i);
                    path.quadratic_curve_to(control.x, control.y, point.x, point.y);
                }
                _ => {
                    // skip command if start point == end point
                    let stays = if letter == 'A' {
                        number(5) == point.x && number(6) == point.y
                    } else {
                        number(5) == 0.0 && number(6) == 0.0
                    };
                    if stays {
                        continue;
                    }
                    point = at(5);
                    control = point;
                    let radii = Vector2::new(number(0), number(1));
                    parse_arc_command(
                        &mut path,
                        radii,
                        number(2),
                        [number(3), number(4)],
                        start,
                        point,
                    );
                }
            }
        }
    }

    Ok(Some(path))
}

/// <https://www.w3.org/TR/SVG/implnote.html#ArcImplementationNotes>
/// <https://mortoray.com/2017/02/16/rendering-an-svg-elliptical-arc-as-bezier-curves/>
/// Appendix: Endpoint to center arc conversion.
/// From rx ry x-axis-rotation large-arc-flag sweep-flag x y
/// to aX, aY, xRadius, yRadius, aStartAngle, aEndAngle, aClockwise, aRotation.
fn parse_arc_command(
    path: &mut ShapePath,
    radii: Vector2,
    x_axis_rotation: f64,
    [large_arc_flag, sweep_flag]: [f64; 2],
    start: Vector2,
    end: Vector2,
) {
    if radii.x == 0.0 || radii.y == 0.0 {
        // draw a line if either of the radii == 0
        path.line_to(end.x, end.y);
        return;
    }

    let x_axis_rotation = x_axis_rotation * std::f64::consts::PI / 180.0;
    let (sin, cos) = (x_axis_rotation.sin(), x_axis_rotation.cos());

    // Ensure radii are positive
    let (mut rx, mut ry) = (radii.x.abs(), radii.y.abs());

    // Compute (x1', y1')
    let dx2 = (start.x - end.x) / 2.0;
    let dy2 = (start.y - end.y) / 2.0;
    let x1p = cos * dx2 + sin * dy2;
    let y1p = -sin * dx2 + cos * dy2;

    // Compute (cx', cy')
    let mut rxs = rx * rx;
    let mut rys = ry * ry;
    let x1ps = x1p * x1p;
    let y1ps = y1p * y1p;

    // Ensure radii are large enough
    let cr = x1ps / rxs + y1ps / rys;
    if cr > 1.0 {
        // scale up rx,ry equally so cr == 1
        let s = cr.sqrt();
        rx *= s;
        ry *= s;
        rxs = rx * rx;
        rys = ry * ry;
    }

    let dq = rxs * y1ps + rys * x1ps;
    let pq = (rxs * rys - dq) / dq;
    let mut q = js_max(0.0, pq).sqrt();
    if large_arc_flag == sweep_flag {
        q = -q;
    }
    let cxp = q * rx * y1p / ry;
    let cyp = -q * ry * x1p / rx;

    // Step 3: Compute (cx, cy) from (cx', cy')
    let cx = cos * cxp - sin * cyp + (start.x + end.x) / 2.0;
    let cy = sin * cxp + cos * cyp + (start.y + end.y) / 2.0;

    // Step 4: Compute θ1 and Δθ
    let from = Vector2::new((x1p - cxp) / rx, (y1p - cyp) / ry);
    let to = Vector2::new((-x1p - cxp) / rx, (-y1p - cyp) / ry);
    let theta = svg_angle(Vector2::new(1.0, 0.0), from);
    let delta = svg_angle(from, to) % (std::f64::consts::PI * 2.0);

    let current = path.sub_paths.last_mut();
    current.expect("the caller checked for one").absellipse(
        cx,
        cy,
        rx,
        ry,
        theta,
        theta + delta,
        sweep_flag == 0.0,
        x_axis_rotation,
    );
}

fn svg_angle(u: Vector2, v: Vector2) -> f64 {
    let dot = u.dot(&v);
    let len = u.length() * v.length();
    // floating point precision, slightly over values appear
    let angle = (dot / len).clamp(-1.0, 1.0).acos();
    if u.cross(&v) < 0.0 {
        -angle
    } else {
        angle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_need_no_separator_between_them() {
        let floats = |input| parse_floats(input, false).unwrap();
        assert_eq!(floats("1-2.5.5, 3e2-1e-2"), [1.0, -2.5, 0.5, 300.0, -0.01]);
        assert_eq!(floats(""), [0.0; 0]);
        assert_eq!(
            parse_floats("1 1 0 0110,10 2 2 0 1 0-1-1", true).unwrap(),
            [1.0, 1.0, 0.0, 0.0, 1.0, 10.0, 10.0, 2.0, 2.0, 0.0, 1.0, 0.0, -1.0, -1.0]
        );
    }

    #[test]
    fn malformed_numbers_are_errors() {
        for input in ["1,,2", ",1", "-+1", "1..2", "1e--2", "1 x"] {
            assert!(parse_floats(input, false).is_err(), "{input}");
        }
        for d in ["L 1 1", "Z", "12"] {
            assert!(parse_path(d).is_err(), "{d}");
        }
    }
}
