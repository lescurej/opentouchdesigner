use super::super::geom::geometry_from;
use super::super::header::P_CHAIN_SEED;
use super::super::parse::read_detail;
use super::super::*;

#[test]
fn recognizes_a_version_5_header_only() {
    let mut buf = vec![0_u8; 100];
    buf[..8].copy_from_slice(MAGIC);
    assert!(!is_btog(&buf));
    assert!(parse(&buf).is_err());

    let empty = empty_btog(0);
    assert!(is_btog(&empty));
    let g = parse(&empty).expect("empty detail");
    assert_eq!(g.num_points(), 0);
}

#[test]
fn parses_a_59_byte_single_point_export() {
    let raw = bytes_of(
        "42 74 6f 67 56 00 00 00 05 00 00 00 01 00 00 00 00 00 00 00 00 \
             00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
             bc 32 83 03 03 03 03 03 03 03 03 03 6a b2 83 03 00 ff",
    );
    assert_eq!(raw.len(), 59);
    let g = parse(&raw).expect("single point");
    assert_eq!(g.num_points(), 1);
    let p = g.points[0].position;
    assert!((p[0] + 1.0).abs() < 1e-6, "x {p:?}");
    assert!(p[1].abs() < 1e-6 && p[2].abs() < 1e-6, "{p:?}");
    assert!(parse(&raw[..raw.len() - 1]).is_err());
}

#[test]
fn two_points_carry_the_plaintext_seed() {
    let x0 = f32::from_bits(0x3f80_0001);
    let mut buf = empty_btog(2);
    buf.truncate(buf.len() - 2);
    let (b0, seed) = encrypt_p(x0, 0.0, 0.0, 1.0, P_CHAIN_SEED);
    let (b1, _) = encrypt_p(5.0, 0.0, 0.0, 1.0, seed);
    buf.extend_from_slice(&b0);
    buf.extend_from_slice(&b1);
    buf.extend_from_slice(&[0x00, 0xff]);
    assert_eq!(buf.len(), 75);
    let g = parse(&buf).expect("two points");
    assert_eq!(g.num_points(), 2);
    assert!((g.points[0].position[0] - x0).abs() < 1e-6);
    assert!(
        (g.points[1].position[0] - 5.0).abs() < 1e-5,
        "{:?}",
        g.points[1].position
    );
}

#[test]
fn point_attributes_set_the_record_stride() {
    let mut buf = Vec::new();
    push_header(&mut buf, 1, 0, 4, 0, 0, 0);
    push_attrib(&mut buf, "N", 3, 5, &[0.0, 0.0, 0.0]);
    push_attrib(&mut buf, "uv", 3, 0, &[0.0, 0.0, 0.0]);
    push_attrib(&mut buf, "Alpha", 1, 0, &[1.0]);
    push_attrib(&mut buf, "Cd", 3, 0, &[0.0, 0.0, 0.0]);
    let (block, _) = encrypt_p(1.0, 2.0, 3.0, 1.0, P_CHAIN_SEED);
    buf.extend_from_slice(&block);
    for v in [0.0f32, 1.0, 0.0, 0.25, 0.5, 0.0, 0.5, 0.1, 0.2, 0.3] {
        buf.extend_from_slice(&v.to_be_bytes());
    }
    buf.extend_from_slice(&[0x00, 0xff]);
    let detail = read_detail(&buf).expect("attribute file");
    assert_eq!(detail.point_start, 123);
    assert_eq!(detail.stride, 56);
    let g = geometry_from(detail).expect("geometry");
    let p = &g.points[0];
    assert!((p.position[0] - 1.0).abs() < 1e-5);
    assert!((p.position[1] - 2.0).abs() < 1e-5);
    assert!((p.position[2] - 3.0).abs() < 1e-5);
    assert!((p.normal[1] - 1.0).abs() < 1e-5);
    assert!((p.uv[0] - 0.25).abs() < 1e-5 && (p.uv[1] - 0.5).abs() < 1e-5);
    assert!((p.color[0] - 0.1).abs() < 1e-5);
    assert!((p.color[1] - 0.2).abs() < 1e-5);
    assert!((p.color[2] - 0.3).abs() < 1e-5);
    assert!((p.color[3] - 0.5).abs() < 1e-5);
}

fn empty_btog(npoints: u32) -> Vec<u8> {
    let mut buf = Vec::new();
    push_header(&mut buf, npoints, 0, 0, 0, 0, 0);
    buf.extend_from_slice(&[0x00, 0xff]);
    buf
}

fn push_header(
    buf: &mut Vec<u8>,
    npoints: u32,
    nprims: u32,
    npoint_attrib: u32,
    nvertex_attrib: u32,
    nprim_attrib: u32,
    ndetail: u32,
) {
    buf.extend_from_slice(b"Btog");
    buf.push(b'V');
    buf.extend_from_slice(&5u32.to_be_bytes());
    for v in [
        npoints,
        nprims,
        0,
        0,
        npoint_attrib,
        nvertex_attrib,
        nprim_attrib,
        ndetail,
    ] {
        buf.extend_from_slice(&v.to_be_bytes());
    }
}

fn push_attrib(buf: &mut Vec<u8>, name: &str, size: u16, type_code: u32, defaults: &[f32]) {
    buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(&size.to_be_bytes());
    buf.extend_from_slice(&type_code.to_be_bytes());
    for v in defaults {
        buf.extend_from_slice(&v.to_be_bytes());
    }
}

fn encrypt_p(x: f32, y: f32, z: f32, w: f32, seed: u8) -> ([u8; 16], u8) {
    let (wb, prev) = encrypt_f32(w, seed);
    let (zb, prev) = encrypt_f32(z, prev);
    let (yb, prev) = encrypt_f32(y, prev);
    let (xb, prev) = encrypt_f32(x, prev);
    let mut block = [0u8; 16];
    block[0..4].copy_from_slice(&xb);
    block[4..8].copy_from_slice(&yb);
    block[8..12].copy_from_slice(&zb);
    block[12..16].copy_from_slice(&wb);
    (block, prev)
}

fn encrypt_f32(value: f32, mut prev: u8) -> ([u8; 4], u8) {
    let plain = value.to_be_bytes();
    let mut out = [0u8; 4];
    for (slot, byte) in out.iter_mut().zip(plain) {
        *slot = byte ^ prev.wrapping_mul(17).wrapping_add(3);
        prev = byte;
    }
    (out, prev)
}

fn bytes_of(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).expect("hex"))
        .collect()
}

#[test]
fn loads_protomarquee_bulb_fixture_when_present() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bulb1_mesh.data");
    if !path.exists() {
        return;
    }
    let g = load(&path).expect("parse bulb");
    assert_eq!(g.num_points(), 96);
    assert!(
        g.indices.len() / 3 >= 25,
        "triangle count {}",
        g.indices.len() / 3
    );
    let (lo, hi) = g.bounds();
    assert!(hi[0] - lo[0] > 0.05);
}

#[test]
fn loads_break_tog_calibration_samples() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tog");
    let cases = [
        ("0.tog", [0.0, 0.0, 0.0]),
        ("-1.tog", [-1.0, 0.0, 0.0]),
        ("1.5_2.75_-3.3.tog", [1.5, 2.75, -3.3]),
        ("65536.tog", [65536.0, 0.0, 0.0]),
        ("two_points.tog", [1.0, 2.0, 3.0]),
    ];
    for (name, expect) in cases {
        let g = load(&dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let p = g.points[0].position;
        assert!(
            (p[0] - expect[0]).abs() < 1e-5
                && (p[1] - expect[1]).abs() < 1e-5
                && (p[2] - expect[2]).abs() < 1e-5,
            "{name} {p:?}"
        );
    }
    let g = load(&dir.join("point_with_Cd_N_uv.tog")).expect("attrs");
    assert_eq!(g.num_points(), 2);
    assert!((g.points[0].normal[0] - 0.5).abs() < 1e-5);
    assert!((g.points[0].uv[0] - 0.8).abs() < 1e-5);
    assert!((g.points[0].color[3] - 0.4).abs() < 1e-5);
    assert!((g.points[0].color[0] - 0.04).abs() < 1e-5);
}

#[test]
fn loads_protomarquee_structure_fixture_when_present() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structure.data");
    if !path.exists() {
        return;
    }
    let g = load(&path).expect("parse structure");
    assert!(g.num_points() > 50);
    assert!(g.indices.len() / 3 > 50);
    let (lo, hi) = g.bounds();
    assert!(hi[1] - lo[1] > 1.0);
}
