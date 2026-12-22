use std::path::{Path, PathBuf};

use otd_core::Node;
use otd_core::{CookContext, CookEngine, Family, Graph, NodeId, Value};
use otd_engine::registry;
use otd_sop::SopHost;

use super::import_into_graph;
use crate::{decode_container, load_dir};

fn wired_source(_graph: &Graph, node: &Node, input_index: usize) -> Option<NodeId> {
    node.inputs.get(input_index).copied().flatten()
}

fn fixture_tox(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn expand_tox(name: &str) -> (BTreeMapFiles, PathBuf) {
    let tox = fixture_tox(name);
    let bytes = std::fs::read(&tox).unwrap_or_else(|e| panic!("{}: {e}", tox.display()));
    let (files, _) = decode_container(&bytes).expect("native decode");
    let dir = std::env::temp_dir().join(format!(
        "otd-td-{}-{}",
        name.replace('.', "_"),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (rel, data) in &files {
        let dest = dir.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(dest, data).unwrap();
    }
    (files, dir)
}

type BTreeMapFiles = std::collections::BTreeMap<String, Vec<u8>>;

fn import_fixture(name: &str, component: &str) -> (Graph, PathBuf) {
    let (files, dir) = expand_tox(name);
    let mut graph = Graph::new();
    let parent = graph.root();
    import_into_graph(&mut graph, parent, &files, &dir, &registry(), component).expect("import");
    (graph, dir)
}

#[test]
fn protomarquee_native_decode_matches_expansion_when_present() {
    let tox = fixture_tox("protomarquee.tox");
    let bytes = std::fs::read(&tox).expect("fixture");
    let (native, _) = decode_container(&bytes).expect("decode");
    assert!(native.contains_key("protomarquee/structure.data"));
    assert!(native.keys().any(|k| k.ends_with("mesh.data")));
    let downloads = Path::new("/Users/johanlescure/Downloads/protomarquee.tox.dir");
    if downloads.is_dir() {
        let disk = load_dir(downloads).unwrap();
        for (key, data) in &native {
            assert_eq!(
                disk.get(key).map(Vec::as_slice),
                Some(data.as_slice()),
                "{key}"
            );
        }
    }
}

#[test]
fn protomarquee_structure_filein_uses_data_sidecar() {
    let (graph, dir) = import_fixture("protomarquee.tox", "protomarquee");
    let structure = graph.find("/protomarquee/structure").expect("structure");
    let file = graph.node(structure).params["file"].value.as_str();
    assert!(
        file.contains("structure.data"),
        "file param should use .data sidecar, got {file}"
    );
    if Path::new(&file).is_relative() {
        assert!(
            dir.join(&file).is_file(),
            "relative sidecar missing: {file}"
        );
    } else {
        assert!(
            Path::new(&file).is_file(),
            "absolute sidecar missing: {file}"
        );
    }
}

#[test]
fn protomarquee_structure_filein_cooks_from_sidecar() {
    let (mut graph, _) = import_fixture("protomarquee.tox", "protomarquee");
    let structure = graph.find("/protomarquee/structure").expect("structure");

    let mut host = SopHost::new();
    let mut cook = CookEngine::new();
    let ctx = CookContext::default();
    cook.cook_frame(&graph, &[structure], &ctx, &mut host)
        .expect("cook");
    let geo = host.geometry(structure).expect("geometry");
    let point_count = geo.num_points();
    let tri_count = geo.indices.len() / 3;
    assert!(
        point_count > 50,
        "structure.data should load points, got {point_count}"
    );
    assert!(tri_count > 50, "triangle count {tri_count}");

    let _ = graph.set_param(
        structure,
        "file",
        Value::Str("/nonexistent/structure.obj".into()),
    );
    cook.cook_frame(&graph, &[structure], &ctx, &mut host)
        .expect("cook fallback");
    let geo2 = host.geometry(structure).expect("geometry after fallback");
    assert_eq!(
        geo2.num_points(),
        point_count,
        "nested sidecar fallback should still resolve protomarquee/structure.data"
    );
}

#[test]
fn protomarquee_chopexec_channels_and_chop() {
    let (graph, _) = import_fixture("protomarquee.tox", "protomarquee");
    let id = graph.find("/protomarquee/chopexec1").expect("chopexec1");
    assert_eq!(
        graph.node(id).params["channels"].value.as_str(),
        "Showlabel"
    );
    assert_eq!(graph.node(id).params["chop"].value.as_str(), "par1");
}

#[test]
fn protomarquee_geotext_text_is_parent_name_expression() {
    let (graph, _) = import_fixture("protomarquee.tox", "protomarquee");
    let id = graph.find("/protomarquee/geotext1").expect("geotext1");
    assert_eq!(graph.node(id).op_type, "geotextCOMP");
    let text = &graph.node(id).params["text"];
    assert_eq!(text.mode, otd_core::param::ParamMode::Expression);
    assert_eq!(text.expression, "parent().name");
    assert!(
        graph.node(id).flags.render,
        "geotext should import with render on"
    );
}

#[test]
fn protomarquee_math2_feeds_geo1_and_to_artnet() {
    let (graph, _) = import_fixture("protomarquee.tox", "protomarquee");
    let math2 = graph.find("/protomarquee/math2").expect("math2");
    let geo1 = graph.find("/protomarquee/geo1").expect("geo1");
    let artnet = graph.find("/protomarquee/toArtnet2").expect("toArtnet2");
    assert_eq!(
        wired_source(&graph, graph.node(geo1), 0),
        Some(math2),
        "geo1 in1 should be math2"
    );
    assert_eq!(
        wired_source(&graph, graph.node(artnet), 0),
        Some(math2),
        "toArtnet2 in1 should be math2"
    );
}

#[test]
fn protomarquee_locked_meshes_cook() {
    let (graph, _) = import_fixture("protomarquee.tox", "protomarquee");
    let mut sops = Vec::new();
    for (id, node) in graph.iter() {
        if node.family == Family::Sop {
            sops.push(id);
        }
    }
    let mut host = SopHost::new();
    let mut cook = CookEngine::new();
    cook.cook_frame(&graph, &sops, &CookContext::default(), &mut host)
        .expect("cook");
    let mesh = graph
        .find("/protomarquee/geo1/scale/bulb1/mesh/mesh")
        .expect("bulb mesh");
    let geo = host.geometry(mesh).expect("mesh geo");
    assert_eq!(geo.num_points(), 96);
    assert!(geo.indices.len() / 3 >= 25);
}

#[test]
fn yipman_import_keeps_unknown_nodes_and_loads_togs() {
    let (graph, _) = import_fixture("yipman1.tox", "yipman1");
    assert!(graph.find("/yipman1/targetCalc/express2").is_some());
    assert!(graph.find("/yipman1/object2").is_some());
    assert!(graph.find("/yipman1/lookat/rectangle2").is_some());
    assert!(graph.find("/yipman1/viz/arm/spk/center").is_some());
    assert_eq!(
        graph
            .node(graph.find("/yipman1/lookat/rectangle2").unwrap())
            .op_type,
        "rectangleSOP"
    );
    assert_eq!(
        graph
            .node(graph.find("/yipman1/targetCalc/express2").unwrap())
            .op_type,
        "expressCHOP"
    );

    let merge = graph.find("/yipman1/target/merge1").expect("merge");
    assert!(
        graph.node(merge).inputs.get(2).copied().flatten().is_some(),
        "mergeSOP should keep the third tube input"
    );

    let lookat = graph.find("/yipman1/lookat").expect("lookat");
    assert_eq!(
        graph.node(lookat).params["parentobj"].value.as_str(),
        "/yipman1/viz"
    );
    assert_eq!(
        graph.node(lookat).params["ty"].mode,
        otd_core::param::ParamMode::Expression
    );

    let tube = graph.find("/yipman1/target/tube1").expect("tube");
    assert!((graph.node(tube).params["rad1"].value.as_f64() - 4.0).abs() < 1e-6);

    let mut host = SopHost::new();
    let mut cook = CookEngine::new();
    let arm = graph.find("/yipman1/viz/arm/arm").expect("arm");
    cook.cook_frame(&graph, &[arm], &CookContext::default(), &mut host)
        .expect("cook arm");
    let geo = host.geometry(arm).expect("arm geo");
    assert_eq!(geo.num_points(), 446);
}
