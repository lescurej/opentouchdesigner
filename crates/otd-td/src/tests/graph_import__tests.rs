use super::*;

use super::*;
    use otd_core::Node;
    use otd_core::{CookContext, CookEngine};
    use otd_engine::registry;
    use otd_sop::SopHost;

    fn wired_source(_graph: &Graph, node: &Node, input_index: usize) -> Option<NodeId> {
        node.inputs.get(input_index).copied().flatten()
    }

    #[test]
    fn protomarquee_structure_filein_uses_data_sidecar() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protomarquee.tox.dir");
        if !dir.is_dir() {
            return;
        }
        let files = crate::load_dir(&dir).expect("load");
        let reg = registry();
        let mut graph = Graph::new();
        let root = graph.root();
        import_into_graph(&mut graph, root, &files, &dir, &reg, "protomarquee").expect("import");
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
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protomarquee.tox.dir");
        if !dir.is_dir() {
            return;
        }
        let files = crate::load_dir(&dir).expect("load");
        let reg = registry();
        let mut graph = Graph::new();
        let root = graph.root();
        import_into_graph(&mut graph, root, &files, &dir, &reg, "protomarquee").expect("import");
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
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protomarquee.tox.dir");
        if !dir.is_dir() {
            return;
        }
        let files = crate::load_dir(&dir).expect("load fixture");
        let reg = registry();
        let mut graph = Graph::new();
        let parent = graph.root();
        import_into_graph(&mut graph, parent, &files, &dir, &reg, "protomarquee").expect("import");
        let id = graph.find("/protomarquee/chopexec1").expect("chopexec1");
        assert_eq!(
            graph.node(id).params["channels"].value.as_str(),
            "Showlabel"
        );
        assert_eq!(graph.node(id).params["chop"].value.as_str(), "par1");
    }

    #[test]
    fn protomarquee_geotext_text_is_parent_name_expression() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protomarquee.tox.dir");
        if !dir.is_dir() {
            return;
        }
        let files = crate::load_dir(&dir).expect("load fixture");
        let reg = registry();
        let mut graph = Graph::new();
        let parent = graph.root();
        import_into_graph(&mut graph, parent, &files, &dir, &reg, "protomarquee").expect("import");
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
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protomarquee.tox.dir");
        if !dir.is_dir() {
            return;
        }
        let files = crate::load_dir(&dir).expect("load fixture");
        let reg = registry();
        let base = dir.clone();
        let mut graph = Graph::new();
        let parent = graph.root();
        import_into_graph(&mut graph, parent, &files, &base, &reg, "protomarquee").expect("import");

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
