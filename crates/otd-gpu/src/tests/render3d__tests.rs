use super::*;
use otd_sop::{Point, Topology};

#[test]
fn sop_preview_describes_one_draw_item() {
    let geo = otd_sop::Geometry {
        points: vec![
            Point::at(-1.0, 0.0, -1.0),
            Point::at(1.0, 0.0, -1.0),
            Point::at(0.0, 0.0, 1.0),
        ],
        indices: vec![0, 1, 2],
        topology: Topology::Triangles,
        ..Default::default()
    };
    let scene = describe_sop_preview(
        std::sync::Arc::new(geo.clone()),
        1.0,
        &OrbitCamera::default(),
        false,
        false,
        true,
    );
    assert_eq!(scene.items.len(), 2);
    assert_eq!(scene.items[0].instances.len(), 1);
    assert!(!scene.wireframe);
    let wire = describe_sop_preview(
        std::sync::Arc::new(geo.clone()),
        1.0,
        &OrbitCamera::default(),
        true,
        false,
        false,
    );
    assert_eq!(wire.items.len(), 1);
    assert!(wire.wireframe);
}

#[test]
fn fit_distance_scales_with_bounding_sphere() {
    let small = fit_distance(0.5, 1.0, 45.0);
    let large = fit_distance(2.0, 1.0, 45.0);
    assert!(large > small * 3.5);
}

fn preview_geo() -> otd_sop::Geometry {
    otd_sop::Geometry {
        points: vec![
            Point::at(-1.0, 0.0, -1.0),
            Point::at(1.0, 0.0, -1.0),
            Point::at(0.0, 0.0, 1.0),
        ],
        indices: vec![0, 1, 2],
        topology: Topology::Triangles,
        ..Default::default()
    }
}

fn eye_distance(scene: &SceneDescription, target: [f32; 3]) -> f32 {
    let d = [
        scene.camera_pos[0] - target[0],
        scene.camera_pos[1] - target[1],
        scene.camera_pos[2] - target[2],
    ];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[test]
fn orbit_dolly_goes_closer_than_fit() {
    let geo = preview_geo();
    let fit = describe_sop_preview(
        std::sync::Arc::new(geo.clone()),
        1.0,
        &OrbitCamera::default(),
        false,
        false,
        false,
    );
    let close = OrbitCamera {
        distance: 0.05,
        ..OrbitCamera::default()
    };
    let near = describe_sop_preview(
        std::sync::Arc::new(geo.clone()),
        1.0,
        &close,
        false,
        false,
        false,
    );
    let target = [0.0, 0.0, 0.0];
    assert!(eye_distance(&near, target) < eye_distance(&fit, target) * 0.2);
}

#[test]
fn orbit_track_moves_along_camera_right() {
    let mut orbit = OrbitCamera {
        yaw: 0.0,
        pitch: 0.0,
        distance: 1.0,
        pan: [0.0; 3],
    };
    orbit.track(10.0, 0.0, 1.0, 100.0, 1.0);
    assert!(orbit.pan[0] < 0.0);
    assert!(orbit.pan[1].abs() < 1e-5);
}

#[test]
fn orbit_dolly_toward_cursor_shifts_pan() {
    let mut orbit = OrbitCamera::default();
    orbit.dolly(0.5, [0.6, 0.0], 1.0, 1.0);
    assert!(orbit.distance < 1.0);
    assert!(orbit.pan[0].abs() > 1e-4 || orbit.pan[2].abs() > 1e-4);
}
