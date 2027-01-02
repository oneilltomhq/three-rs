//! `parseTransformString()`, `transformPath()` and the functions they use.

use std::f64::consts::PI;
use std::rc::Rc;

use super::path_data::parse_floats;
use crate::error::Error;
use crate::extras::{
    CubicBezierCurve, CurveRef, EllipseCurve, LineCurve, QuadraticBezierCurve, ShapePath,
};
use crate::loaders::obj_loader::is_js_whitespace;
use crate::math::{Matrix3, Vector2, Vector3};

fn matrix(rows: [[f64; 3]; 2]) -> Matrix3 {
    let [[a, b, c], [d, e, f]] = rows;
    let mut matrix = Matrix3::identity();
    matrix.set(a, b, c, d, e, f, 0.0, 0.0, 1.0);
    matrix
}

fn product(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    let mut matrix = *a;
    matrix.multiply(b);
    matrix
}

/// `parseTransformString( text, transform )`: the text's transforms applied
/// after `transform`.
pub(super) fn parse_transform(text: &str, transform: &mut Matrix3) -> Result<(), Error> {
    let trim = |text: &'_ str| -> String { text.trim_matches(is_js_whitespace).to_string() };
    let transforms: Vec<_> = text.split(')').map(trim).collect();
    for (i, text) in transforms.iter().enumerate().rev() {
        let Some((kind, numbers)) = text.split_once('(').filter(|(kind, _)| !kind.is_empty())
        else {
            continue;
        };
        // A comma may separate two transforms, and whitespace may precede the
        // parenthesis
        let kind = kind.strip_prefix(',').filter(|_| i > 0).unwrap_or(kind);
        let numbers = parse_floats(numbers, false)?;
        let current = match (kind.trim_matches(is_js_whitespace), numbers.as_slice()) {
            ("translate", &[tx, ref rest @ ..]) => {
                let ty = rest.first().copied().unwrap_or(0.0);
                matrix([[1.0, 0.0, tx], [0.0, 1.0, ty]])
            }
            ("rotate", &[angle, ref center @ ..]) => {
                let (cx, cy) = match *center {
                    [cx, cy, ..] => (cx, cy),
                    _ => (0.0, 0.0),
                };
                // Rotate around center (cx, cy)
                let mut rotation = Matrix3::identity();
                rotation.make_rotation(angle * PI / 180.0);
                rotation.multiply(&matrix([[1.0, 0.0, -cx], [0.0, 1.0, -cy]]));
                product(&matrix([[1.0, 0.0, cx], [0.0, 1.0, cy]]), &rotation)
            }
            ("scale", &[x, ref rest @ ..]) => {
                let y = rest.first().copied().unwrap_or(x);
                matrix([[x, 0.0, 0.0], [0.0, y, 0.0]])
            }
            ("skewX", &[angle]) => {
                matrix([[1.0, (angle * PI / 180.0).tan(), 0.0], [0.0, 1.0, 0.0]])
            }
            ("skewY", &[angle]) => {
                matrix([[1.0, 0.0, 0.0], [(angle * PI / 180.0).tan(), 1.0, 0.0]])
            }
            ("matrix", &[a, b, c, d, e, f]) => matrix([[a, c, e], [b, d, f]]),
            _ => continue,
        };
        transform.premultiply(&current);
    }
    Ok(())
}

fn is_transform_flipped(m: &Matrix3) -> bool {
    let te = &m.elements;
    te[0] * te[4] - te[1] * te[3] < 0.0
}

fn is_transform_skewed(m: &Matrix3) -> bool {
    let te = &m.elements;
    let basis_dot = te[0] * te[3] + te[1] * te[4];
    // Shortcut for trivial rotations and transformations
    if basis_dot == 0.0 {
        return false;
    }
    (basis_dot / (get_transform_scale_x(m) * get_transform_scale_y(m))).abs() > f64::EPSILON
}

fn get_transform_scale_x(m: &Matrix3) -> f64 {
    let te = &m.elements;
    (te[0] * te[0] + te[1] * te[1]).sqrt()
}

fn get_transform_scale_y(m: &Matrix3) -> f64 {
    let te = &m.elements;
    (te[3] * te[3] + te[4] * te[4]).sqrt()
}

pub(super) fn get_transform_scale(m: &Matrix3) -> f64 {
    let te = &m.elements;
    let det = te[0] * te[4] - te[1] * te[3];
    det.abs().sqrt()
}

/// `transformPath( path, m )`.
pub(super) fn transform_path(path: &mut ShapePath, m: &Matrix3) {
    for sub_path in &mut path.sub_paths {
        for curve in &mut sub_path.curve_path.curves {
            if let Some(transformed) = transform_curve(curve, m) {
                *curve = transformed;
            }
        }
    }
}

fn transform_curve(curve: &CurveRef<Vector2>, m: &Matrix3) -> Option<CurveRef<Vector2>> {
    let point = |v: Vector2| {
        let mut v3 = Vector3::new(v.x, v.y, 1.0);
        v3.apply_matrix3(m);
        Vector2::new(v3.x, v3.y)
    };
    let curve = curve.as_any()?;
    if let Some(line) = curve.downcast_ref::<LineCurve<Vector2>>() {
        return Some(Rc::new(LineCurve::new(point(line.v1), point(line.v2))));
    }
    if let Some(cubic) = curve.downcast_ref::<CubicBezierCurve<Vector2>>() {
        let [v0, v1, v2, v3] = [cubic.v0, cubic.v1, cubic.v2, cubic.v3].map(point);
        return Some(Rc::new(CubicBezierCurve::new(v0, v1, v2, v3)));
    }
    if let Some(quadratic) = curve.downcast_ref::<QuadraticBezierCurve<Vector2>>() {
        let [v0, v1, v2] = [quadratic.v0, quadratic.v1, quadratic.v2].map(point);
        return Some(Rc::new(QuadraticBezierCurve::new(v0, v1, v2)));
    }
    let mut ellipse = curve.downcast_ref::<EllipseCurve>()?.clone();
    // Transform ellipse center point
    let center = point(Vector2::new(ellipse.a_x, ellipse.a_y));
    ellipse.a_x = center.x;
    ellipse.a_y = center.y;
    // Transform ellipse shape parameters
    if is_transform_skewed(m) {
        transform_ellipse_generic(&mut ellipse, m);
    } else {
        transform_ellipse_no_skew(&mut ellipse, m);
    }
    Some(Rc::new(ellipse))
}

/// For math description see:
/// <https://math.stackexchange.com/questions/4544164>
fn transform_ellipse_generic(curve: &mut EllipseCurve, m: &Matrix3) {
    let (a, b) = (curve.x_radius, curve.y_radius);
    let (cos_theta, sin_theta) = (curve.a_rotation.cos(), curve.a_rotation.sin());
    let transformed = |x: f64, y: f64| *Vector3::new(x, y, 0.0).apply_matrix3(m);
    let f1 = transformed(a * cos_theta, a * sin_theta);
    let f2 = transformed(-b * sin_theta, b * cos_theta);
    let m_f = matrix([[f1.x, f2.x, 0.0], [f1.y, f2.y, 0.0]]);

    let mut m_f_inv = m_f;
    m_f_inv.invert();
    let mut m_f_inv_t = m_f_inv;
    m_f_inv_t.transpose();
    let m_qe = product(&m_f_inv_t, &m_f_inv).elements;

    let ed = eigen_decomposition(m_qe[0], m_qe[1], m_qe[4]);
    let (rt1_sqrt, rt2_sqrt) = (ed.rt1.sqrt(), ed.rt2.sqrt());

    curve.x_radius = 1.0 / rt1_sqrt;
    curve.y_radius = 1.0 / rt2_sqrt;
    curve.a_rotation = ed.sn.atan2(ed.cs);

    // Do not touch angles of a full ellipse because after transformation they
    // would converge to a single value effectively removing the whole curve
    let is_full_ellipse = (curve.a_end_angle - curve.a_start_angle) % (2.0 * PI) < f64::EPSILON;
    if is_full_ellipse {
        return;
    }

    let m_d_sqrt = matrix([[rt1_sqrt, 0.0, 0.0], [0.0, rt2_sqrt, 0.0]]);
    let m_rt = matrix([[ed.cs, ed.sn, 0.0], [-ed.sn, ed.cs, 0.0]]);
    let m_drf = product(&product(&m_d_sqrt, &m_rt), &m_f);
    let transform_angle = |phi: f64| {
        let v = *Vector3::new(phi.cos(), phi.sin(), 0.0).apply_matrix3(&m_drf);
        v.y.atan2(v.x)
    };
    curve.a_start_angle = transform_angle(curve.a_start_angle);
    curve.a_end_angle = transform_angle(curve.a_end_angle);
    if is_transform_flipped(m) {
        curve.a_clockwise = !curve.a_clockwise;
    }
}

/// Faster shortcut if no skew is applied (e.g, a euclidean transform of a
/// group containing the ellipse).
fn transform_ellipse_no_skew(curve: &mut EllipseCurve, m: &Matrix3) {
    let sx = get_transform_scale_x(m);
    curve.x_radius *= sx;
    curve.y_radius *= get_transform_scale_y(m);

    // Extract rotation angle from the matrix of form:
    //
    //  | cosθ sx   -sinθ sy |
    //  | sinθ sx    cosθ sy |
    //
    // Remembering that tanθ = sinθ / cosθ; and that
    // `sx`, `sy`, or both might be zero.
    let te = &m.elements;
    curve.a_rotation += if sx > f64::EPSILON {
        te[1].atan2(te[0])
    } else {
        (-te[3]).atan2(te[4])
    };

    if is_transform_flipped(m) {
        curve.a_start_angle *= -1.0;
        curve.a_end_angle *= -1.0;
        curve.a_clockwise = !curve.a_clockwise;
    }
}

struct Eigen {
    rt1: f64,
    rt2: f64,
    cs: f64,
    sn: f64,
}

/// Calculates the eigensystem of a real symmetric 2x2 matrix
///    [ A  B ]
///    [ B  C ]
/// in the form
///    [ A  B ]  =  [ cs  -sn ] [ rt1   0  ] [  cs  sn ]
///    [ B  C ]     [ sn   cs ] [  0   rt2 ] [ -sn  cs ]
/// where rt1 >= rt2.
///
/// Adapted from: <https://www.mpi-hd.mpg.de/personalhomes/globes/3x3/index.html>
/// -> Algorithms for real symmetric matrices -> Analytical (2x2 symmetric)
fn eigen_decomposition(a: f64, b: f64, c: f64) -> Eigen {
    let sm = a + c;
    let df = a - c;
    let rt = (df * df + 4.0 * b * b).sqrt();

    let (rt1, rt2) = if sm > 0.0 {
        let rt1 = 0.5 * (sm + rt);
        let t = 1.0 / rt1;
        (rt1, a * t * c - b * t * b)
    } else if sm < 0.0 {
        // Upstream leaves `rt1` undefined.
        (f64::NAN, 0.5 * (sm - rt))
    } else {
        // This case needs to be treated separately to avoid div by 0
        (0.5 * rt, -0.5 * rt)
    };

    // Calculate eigenvectors
    let mut cs = if df > 0.0 { df + rt } else { df - rt };
    let mut sn;
    if cs.abs() > 2.0 * b.abs() {
        let t = -2.0 * b / cs;
        sn = 1.0 / (1.0 + t * t).sqrt();
        cs = t * sn;
    } else if b.abs() == 0.0 {
        cs = 1.0;
        sn = 0.0;
    } else {
        let t = -0.5 * cs / b;
        cs = 1.0 / (1.0 + t * t).sqrt();
        sn = t * cs;
    }
    if df > 0.0 {
        (cs, sn) = (-sn, cs);
    }
    Eigen { rt1, rt2, cs, sn }
}
