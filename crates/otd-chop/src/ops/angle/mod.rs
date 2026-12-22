use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData};

use super::{ChopCtx, ChopSpec};

const UNITS: &[&str] = &["degrees", "radians", "quaternions", "twovectors"];
const ORDERS: &[&str] = &["xyz", "xzy", "yxz", "yzx", "zxy", "zyx"];

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "inunit" => Param::menu("degrees", UNITS)
            .with_label("Input Units")
            .with_page("Angle"),
        "inorder" => Param::menu("xyz", ORDERS)
            .with_label("Input Order")
            .with_page("Angle"),
        "outunit" => Param::menu("degrees", UNITS)
            .with_label("Output Units")
            .with_page("Angle"),
        "outorder" => Param::menu("xyz", ORDERS)
            .with_label("Output Order")
            .with_page("Angle"),
        "timeslice" => Param::bool(false)
            .with_label("Time Slice")
            .with_page("Common"),
        "scope" => Param::str("*")
            .with_label("Scope")
            .with_page("Common"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let in_unit = c.s("inunit");
    let out_unit = c.s("outunit");
    let in_order = c.s("inorder");
    let out_order = c.s("outorder");
    let scope = c.s("scope");
    let time_sliced = c.b("timeslice");
    let input = c.input(0);
    let time_sliced = time_sliced || input.time_sliced;
    if input.channels.is_empty() {
        return ChopData::new(Vec::new(), input.sample_rate, time_sliced);
    }
    let n = input.num_samples().max(1);
    let channels = convert_channels(
        &input.channels,
        n,
        &scope,
        &in_unit,
        &in_order,
        &out_unit,
        &out_order,
    );
    ChopData::new(channels, input.sample_rate, time_sliced)
}

fn convert_channels(
    input: &[Channel],
    n: usize,
    scope: &str,
    in_unit: &str,
    in_order: &str,
    out_unit: &str,
    out_order: &str,
) -> Vec<Channel> {
    let mut scoped = Vec::new();
    let mut rest = Vec::new();
    for ch in input {
        if otd_core::pattern_matches_channel(scope, &ch.name) {
            scoped.push(ch);
        } else {
            rest.push(ch);
        }
    }
    let mut channels = Vec::new();
    if euler(in_unit) && euler(out_unit) && in_order == out_order {
        let scale = angle_scale(in_unit, out_unit);
        for ch in scoped {
            let samples = (0..n).map(|i| sample_at(ch, i) * scale).collect();
            channels.push(Channel::new(ch.name.clone(), samples));
        }
    } else {
        let in_stride = stride(in_unit);
        let out_stride = stride(out_unit);
        let groups = scoped.len() / in_stride;
        let bases = component_names(out_unit);
        for group in 0..groups {
            let mut columns = vec![vec![0.0; n]; out_stride];
            for sample in 0..n {
                let mut raw = vec![0.0; in_stride];
                for part in 0..in_stride {
                    raw[part] = sample_at(scoped[group * in_stride + part], sample);
                }
                let converted = convert_sample(&raw, in_unit, in_order, out_unit, out_order);
                for (part, column) in columns.iter_mut().enumerate() {
                    column[sample] = converted[part];
                }
            }
            for part in 0..out_stride {
                channels.push(Channel::new(group_name(bases[part], group), columns[part].clone()));
            }
        }
        for ch in scoped.into_iter().skip(groups * in_stride) {
            channels.push(passthrough(ch, n));
        }
    }
    for ch in rest {
        channels.push(passthrough(ch, n));
    }
    channels
}

fn convert_sample(
    sample: &[f32],
    in_unit: &str,
    in_order: &str,
    out_unit: &str,
    out_order: &str,
) -> Vec<f32> {
    let matrix = match in_unit {
        "quaternions" => quat_to_matrix(normalize_quat([
            sample.first().copied().unwrap_or(0.0),
            sample.get(1).copied().unwrap_or(0.0),
            sample.get(2).copied().unwrap_or(0.0),
            sample.get(3).copied().unwrap_or(1.0),
        ])),
        "twovectors" => vectors_to_matrix(sample),
        _ => {
            let mut angles = [
                sample.first().copied().unwrap_or(0.0),
                sample.get(1).copied().unwrap_or(0.0),
                sample.get(2).copied().unwrap_or(0.0),
            ];
            if in_unit != "radians" {
                angles = angles.map(f32::to_radians);
            }
            euler_to_matrix(in_order, angles)
        }
    };
    match out_unit {
        "quaternions" => matrix_to_quat(matrix).to_vec(),
        "twovectors" => matrix_to_vectors(matrix).to_vec(),
        _ => {
            let mut angles = matrix_to_euler(out_order, matrix);
            if out_unit != "radians" {
                angles = angles.map(f32::to_degrees);
            }
            angles.to_vec()
        }
    }
}

fn euler(unit: &str) -> bool {
    matches!(unit, "degrees" | "radians")
}

fn stride(unit: &str) -> usize {
    match unit {
        "quaternions" => 4,
        "twovectors" => 6,
        _ => 3,
    }
}

fn component_names(unit: &str) -> &'static [&'static str] {
    match unit {
        "quaternions" => &["qx", "qy", "qz", "qw"],
        "twovectors" => &["ax", "ay", "az", "bx", "by", "bz"],
        _ => &["rx", "ry", "rz"],
    }
}

fn group_name(base: &str, group: usize) -> String {
    if group == 0 {
        base.to_string()
    } else {
        format!("{base}{group}")
    }
}

fn angle_scale(from: &str, to: &str) -> f32 {
    match (from, to) {
        ("degrees", "radians") => std::f32::consts::PI / 180.0,
        ("radians", "degrees") => 180.0 / std::f32::consts::PI,
        _ => 1.0,
    }
}

fn sample_at(ch: &Channel, index: usize) -> f32 {
    let samples = ch.as_slice();
    if samples.is_empty() {
        0.0
    } else {
        samples[index.min(samples.len() - 1)]
    }
}

fn passthrough(ch: &Channel, n: usize) -> Channel {
    let mut samples: Vec<f32> = (0..n).map(|i| sample_at(ch, i)).collect();
    samples.resize(n, 0.0);
    Channel::new(ch.name.clone(), samples)
}

fn axes(order: &str) -> (usize, usize, usize, bool) {
    match order {
        "xzy" => (0, 2, 1, true),
        "yxz" => (1, 0, 2, true),
        "yzx" => (1, 2, 0, false),
        "zxy" => (2, 0, 1, false),
        "zyx" => (2, 1, 0, true),
        _ => (0, 1, 2, false),
    }
}

fn euler_to_matrix(order: &str, radians: [f32; 3]) -> [[f32; 3]; 3] {
    let (i, j, k, odd) = axes(order);
    let mut angle = [radians[i], radians[j], radians[k]];
    if odd {
        angle = [-angle[0], -angle[1], -angle[2]];
    }
    let (si, ci) = angle[0].sin_cos();
    let (sj, cj) = angle[1].sin_cos();
    let (sh, ch) = angle[2].sin_cos();
    let (cc, cs, sc, ss) = (ci * ch, ci * sh, si * ch, si * sh);
    let mut m = [[0.0; 3]; 3];
    m[i][i] = cj * ch;
    m[i][j] = sj * sc - cs;
    m[i][k] = sj * cc + ss;
    m[j][i] = cj * sh;
    m[j][j] = sj * ss + cc;
    m[j][k] = sj * cs - sc;
    m[k][i] = -sj;
    m[k][j] = cj * si;
    m[k][k] = cj * ci;
    m
}

fn matrix_to_euler(order: &str, m: [[f32; 3]; 3]) -> [f32; 3] {
    let (i, j, k, odd) = axes(order);
    let cy = (m[i][i] * m[i][i] + m[j][i] * m[j][i]).sqrt();
    let (a0, a1, a2) = if cy > 1.0e-6 {
        (
            m[k][j].atan2(m[k][k]),
            (-m[k][i]).atan2(cy),
            m[j][i].atan2(m[i][i]),
        )
    } else {
        ((-m[j][k]).atan2(m[j][j]), (-m[k][i]).atan2(cy), 0.0)
    };
    let (a0, a1, a2) = if odd { (-a0, -a1, -a2) } else { (a0, a1, a2) };
    let mut angles = [0.0; 3];
    angles[i] = a0;
    angles[j] = a1;
    angles[k] = a2;
    angles
}

fn quat_to_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]
}

fn matrix_to_quat(m: [[f32; 3]; 3]) -> [f32; 4] {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        ]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        ]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        ]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        ]
    };
    let q = if q[3] < 0.0 {
        [-q[0], -q[1], -q[2], -q[3]]
    } else {
        q
    };
    normalize_quat(q)
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len < 1.0e-8 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    }
}

fn vectors_to_matrix(sample: &[f32]) -> [[f32; 3]; 3] {
    let a = [
        sample.first().copied().unwrap_or(1.0),
        sample.get(1).copied().unwrap_or(0.0),
        sample.get(2).copied().unwrap_or(0.0),
    ];
    let b = [
        sample.get(3).copied().unwrap_or(0.0),
        sample.get(4).copied().unwrap_or(1.0),
        sample.get(5).copied().unwrap_or(0.0),
    ];
    let x = unit(a, [1.0, 0.0, 0.0]);
    let mut z = cross(x, b);
    if dot(z, z) < 1.0e-12 {
        let helper = if x[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        z = cross(x, helper);
    }
    let z = unit(z, [0.0, 0.0, 1.0]);
    let y = cross(z, x);
    let mut m = [[0.0; 3]; 3];
    for row in 0..3 {
        m[row][0] = x[row];
        m[row][1] = y[row];
        m[row][2] = z[row];
    }
    m
}

fn matrix_to_vectors(m: [[f32; 3]; 3]) -> [f32; 6] {
    [
        m[0][0], m[1][0], m[2][0], m[0][1], m[1][1], m[2][1],
    ]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = dot(v, v).sqrt();
    if len < 1.0e-8 {
        fallback
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

#[cfg(test)]
fn apply(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub const TYPE_NAME: &str = "angleCHOP";

pub fn spec() -> ChopSpec {
    super::spec(
        TYPE_NAME,
        "Angle",
        &["in"],
        "Convert between degrees, radians, quaternions and vectors.",
        params,
        cook,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1.0e-4, "{a} vs {b}");
    }

    fn rad(deg: [f32; 3]) -> [f32; 3] {
        deg.map(f32::to_radians)
    }

    #[test]
    fn xyz_applies_x_then_y_then_z() {
        let m = euler_to_matrix("xyz", rad([0.0, 0.0, 90.0]));
        let v = apply(m, [1.0, 0.0, 0.0]);
        near(v[0], 0.0);
        near(v[1], 1.0);
        near(v[2], 0.0);
    }

    #[test]
    fn ninety_degrees_about_z_is_a_quaternion() {
        let q = convert_sample(
            &[0.0, 0.0, 90.0],
            "degrees",
            "xyz",
            "quaternions",
            "xyz",
        );
        let h = std::f32::consts::FRAC_1_SQRT_2;
        near(q[0], 0.0);
        near(q[1], 0.0);
        near(q[2], h);
        near(q[3], h);
    }

    #[test]
    fn two_vectors_are_the_rotated_x_and_y_axes() {
        let v = convert_sample(&[0.0, 0.0, 90.0], "degrees", "xyz", "twovectors", "xyz");
        near(v[0], 0.0);
        near(v[1], 1.0);
        near(v[2], 0.0);
        near(v[3], -1.0);
        near(v[4], 0.0);
        near(v[5], 0.0);
    }

    #[test]
    fn every_order_roundtrips_and_a_single_axis_does_not_care_about_order() {
        let angles = [20.0, -35.0, 50.0];
        for order in ORDERS {
            let q = convert_sample(&angles, "degrees", order, "quaternions", "xyz");
            let back = convert_sample(&q, "quaternions", "xyz", "degrees", order);
            for (got, want) in back.iter().zip(angles) {
                near(*got, want);
            }
        }
        let x = convert_sample(&[90.0, 0.0, 0.0], "degrees", "xyz", "quaternions", "xyz");
        let x_other = convert_sample(&[90.0, 0.0, 0.0], "degrees", "zyx", "quaternions", "xyz");
        for (a, b) in x.iter().zip(x_other) {
            near(*a, b);
        }
        let mixed = convert_sample(&angles, "degrees", "xyz", "quaternions", "xyz");
        let mixed_zyx = convert_sample(&angles, "degrees", "zyx", "quaternions", "xyz");
        assert!(
            mixed
                .iter()
                .zip(mixed_zyx)
                .any(|(a, b)| (a - b).abs() > 1.0e-3)
        );
    }

    #[test]
    fn degrees_and_radians_keep_channel_names() {
        let input = vec![Channel::new("spin", vec![180.0])];
        let out = convert_channels(&input, 1, "*", "degrees", "xyz", "radians", "xyz");
        assert_eq!(out[0].name, "spin");
        near(out[0].as_slice()[0], std::f32::consts::PI);
    }

    #[test]
    fn a_second_group_is_numbered() {
        let input = vec![
            Channel::new("a", vec![0.0]),
            Channel::new("b", vec![0.0]),
            Channel::new("c", vec![90.0]),
            Channel::new("d", vec![0.0]),
            Channel::new("e", vec![90.0]),
            Channel::new("f", vec![0.0]),
        ];
        let out = convert_channels(&input, 1, "*", "degrees", "xyz", "quaternions", "xyz");
        assert_eq!(
            out.iter().map(|ch| ch.name.as_str()).collect::<Vec<_>>(),
            ["qx", "qy", "qz", "qw", "qx1", "qy1", "qz1", "qw1"]
        );
    }
}
