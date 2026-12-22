//! Validates native decode of the committed TouchDesigner fixtures.

use std::path::PathBuf;

use otd_td::{assess_expansion, container_offset, decode_container};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn protomarquee_native_decode() {
    let tox = fixture("protomarquee.tox");
    let bytes = std::fs::read(&tox).unwrap();
    assert!(container_offset(&bytes).is_some());
    let (native, _) = decode_container(&bytes).expect("native decode");
    assess_expansion(&native).unwrap();
    assert!(native.contains_key("protomarquee/structure.data"));
}

#[test]
fn yipman_native_decode() {
    let tox = fixture("yipman1.tox");
    let bytes = std::fs::read(&tox).unwrap();
    let (native, _) = decode_container(&bytes).expect("native decode");
    assess_expansion(&native).unwrap();
    assert!(native.contains_key("yipman1/viz/arm/arm.data"));
}
