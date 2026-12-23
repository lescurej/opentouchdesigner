//! Cross-family cook implementation for [`crate::Engines`].

use otd_chop::engine::{ChannelStore, Network};
use otd_chop::ops::{INFO, PARAMETER};
use otd_core::{CookContext, CookError, Cooker, Family, Graph, NodeId};
use otd_dat::DatStore;
use otd_gpu::TopEngine;
use otd_sop::GeometryStore;

use crate::info;

use crate::engines::Engines;
use crate::geotext_comp;
use crate::network::FullNetwork;
use crate::scene_view::SceneView;
use crate::script_host::PythonScripts;

fn crossings(
    graph: &Graph,
    id: NodeId,
    top: &mut TopEngine,
    channels: &ChannelStore,
    dats: &DatStore,
    geometry: &GeometryStore,
    ctx: &CookContext,
) -> otd_core::Crossings {
    let node_path = graph.path(id);
    let net = Network::new(graph, channels);
    let eval = ctx.eval_for_node(graph, id, &net, &node_path);
    if let Some(cross) =
        info::crossing_from_converter_param_ctx(graph, id, top, channels, dats, geometry, &eval)
    {
        return vec![Some(cross)];
    }
    let Some(node) = graph.get(id) else {
        return Vec::new();
    };
    if node.input_families.iter().all(|f| *f == node.family) {
        return Vec::new();
    }
    node.inputs
        .iter()
        .enumerate()
        .map(|(i, _slot)| {
            let wanted = *node.input_families.get(i)?;
            if wanted == node.family {
                return None;
            }
            let src = graph.resolve_input_source(id, i)?;
            match wanted {
                Family::Dat => Some(otd_core::Crossing::Table(dats.get(src)?.rows.clone())),
                Family::Chop => {
                    let data = channels.get(src)?;
                    Some(otd_core::Crossing::Channels {
                        names: data.channels.iter().map(|c| c.name.clone()).collect(),
                        samples: data.channels.iter().map(|c| c.samples.clone()).collect(),
                        sample_rate: data.sample_rate,
                    })
                }
                Family::Sop => {
                    let geo = geometry.get(src)?;
                    // The attribute schema is the vertex layout, spelled out
                    // once here rather than duplicated in every converter.
                    let attrs = vec![
                        ("P".to_string(), 3),
                        ("N".to_string(), 3),
                        ("uv".to_string(), 2),
                        ("Cd".to_string(), 4),
                    ];
                    let mut data = Vec::with_capacity(geo.points.len() * 12);
                    for p in &geo.points {
                        data.extend_from_slice(&p.position);
                        data.extend_from_slice(&p.normal);
                        data.extend_from_slice(&p.uv);
                        data.extend_from_slice(&p.color);
                    }
                    Some(otd_core::Crossing::Points { attrs, data })
                }
                Family::Top => {
                    top.want_chop_pixel_readback(src);
                    let (width, height, rgba) = top.chop_pixel_cache(src)?;
                    Some(otd_core::Crossing::Pixels {
                        width,
                        height,
                        rgba,
                    })
                }
                Family::Mat | Family::Comp => None,
            }
        })
        .collect()
}

impl Cooker for Engines {
    fn extra_inputs(&self, graph: &Graph, id: NodeId) -> Vec<NodeId> {
        let mut deps = self.top.extra_inputs(graph, id);
        if graph.get(id).is_some_and(|n| n.op_type == "renderTOP") {
            let node_path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&node_path, &net);
            for src in otd_gpu::ops::render_dependencies_ctx(graph, graph.node(id), &eval) {
                if !deps.contains(&src) {
                    deps.push(src);
                }
            }
        }
        if graph
            .get(id)
            .is_some_and(|n| n.op_type == INFO || n.op_type == PARAMETER)
        {
            let node_path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&node_path, &net);
            let mut paths = vec![
                graph
                    .node(id)
                    .param("op")
                    .map(|p| p.eval(&eval).as_str())
                    .unwrap_or_default(),
            ];
            if graph.node(id).op_type == PARAMETER {
                if let Some(ops) = graph.node(id).param("ops") {
                    paths.push(ops.eval(&eval).as_str());
                }
            }
            for path in paths {
                for token in path.split_whitespace() {
                    if let Some(watch) = info::resolve_op_from(graph, id, token) {
                        if !deps.contains(&watch) {
                            deps.push(watch);
                        }
                    }
                }
            }
        }
        if graph
            .get(id)
            .is_some_and(|n| n.op_type == otd_chop::io::AUDIO_MOVIE)
        {
            let path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&path, &net);
            let top_path = graph
                .node(id)
                .param("top")
                .map(|p| p.eval(&eval).as_str())
                .unwrap_or_default();
            if let Some(watch) = info::resolve_op_from(graph, id, &top_path) {
                if !deps.contains(&watch) {
                    deps.push(watch);
                }
            }
        }
        if graph.get(id).is_some_and(|n| n.op_type == "selectCHOP") {
            let node_path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&node_path, &net);
            let paths = graph
                .node(id)
                .param("chop")
                .map(|p| p.eval(&eval).as_str())
                .unwrap_or_default();
            for src in info::resolve_chop_output_sources(graph, id, &paths) {
                if !deps.contains(&src) {
                    deps.push(src);
                }
            }
        }
        if graph
            .get(id)
            .is_some_and(|n| matches!(n.op_type.as_str(), "chopexecuteDAT" | "parameterexecuteDAT"))
        {
            let key = if graph.node(id).op_type == "chopexecuteDAT" {
                "chop"
            } else {
                "op"
            };
            let node_path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&node_path, &net);
            let path = graph
                .node(id)
                .param(key)
                .map(|p| p.eval(&eval).as_str())
                .unwrap_or_default();
            if let Some(watch) = info::resolve_op_from(graph, id, &path) {
                if !deps.contains(&watch) {
                    deps.push(watch);
                }
            }
        }
        let converter_path = graph.path(id);
        let converter_net = Network::new(graph, &self.channels);
        let converter_eval = self.live_eval(&converter_path, &converter_net);
        for src in info::converter_param_dependencies_ctx(graph, id, &converter_eval) {
            if !deps.contains(&src) {
                deps.push(src);
            }
        }
        if graph.get(id).is_some_and(|n| {
            matches!(
                n.family,
                Family::Chop | Family::Dat | Family::Top | Family::Sop
            )
        }) {
            let node_path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&node_path, &net);
            for param in graph.node(id).params.values() {
                if !param.is_path_ref() {
                    continue;
                }
                let path = param.eval(&eval).as_str();
                for token in path.split_whitespace() {
                    if token.is_empty() {
                        continue;
                    }
                    if let Some(watch) = info::resolve_op_from(graph, id, token) {
                        if watch != id && !deps.contains(&watch) {
                            deps.push(watch);
                        }
                    }
                }
            }
        }
        if graph
            .get(id)
            .is_some_and(|n| otd_gpu::scene::is_geometry_comp(&n.op_type))
        {
            let path = graph.path(id);
            let net = Network::new(graph, &self.channels);
            let eval = self.live_eval(&path, &net);
            for src in otd_gpu::scene::geometry_comp_dependencies_ctx(graph, id, &eval) {
                if src != id && !deps.contains(&src) {
                    deps.push(src);
                }
            }
        }
        deps
    }

    fn cook(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
    ) -> Result<otd_core::CookOutput, CookError> {
        let Some(family) = graph.get(id).map(|n| n.family) else {
            return Err(CookError::NoSuchNode);
        };
        let info_cook = otd_core::cook_engine();
        let Engines {
            top,
            chop,
            dat,
            dats,
            sop,
            geometry,
            channels,
            python,
            ..
        } = self;

        match family {
            Family::Chop => {
                if crate::audio_partition::skip_frame_chop_cook(
                    &self.audio_partition,
                    self.audio_rt.is_armed(),
                    id,
                ) {
                    chop.release_state(id);
                    if let Some(data) = self.audio_rt.tap_chop(id) {
                        channels.insert(id, data);
                        return Ok(otd_core::CookOutput::Updated);
                    }
                    return Ok(otd_core::CookOutput::Unchanged);
                }
                let mut foreign = crossings(graph, id, top, channels, dats, geometry, ctx);
                let data = {
                    let net = FullNetwork {
                        chops: Network::new(graph, channels),
                        dats,
                        python,
                    };
                    let path = graph.path(id);
                    let eval = ctx.eval_for_node(graph, id, &net, &path);
                    if graph.get(id).is_some_and(|n| n.op_type == INFO) {
                        if let Some(cross) = info::operator_info_crossing(
                            top,
                            info_cook,
                            graph,
                            channels,
                            dats,
                            geometry,
                            id,
                            &eval,
                            chop.device_info_table(),
                        ) {
                            foreign.push(Some(cross));
                        }
                    }
                    if graph
                        .get(id)
                        .is_some_and(|n| n.op_type == otd_chop::io::AUDIO_MOVIE)
                    {
                        if let Some(cross) =
                            info::audiomovie_playback_crossing(top, graph, id, &eval)
                        {
                            foreign.push(Some(cross));
                        }
                        if let Some(cross) =
                            info::audiomovie_soundtrack_crossing(top, graph, id, &eval)
                        {
                            foreign.push(Some(cross));
                        }
                    }
                    chop.cook_node(graph, id, ctx, &eval, channels, foreign)?
                };
                channels.insert(id, data);
                Ok(otd_core::CookOutput::Updated)
            }
            Family::Sop => {
                let data = {
                    let net = FullNetwork {
                        chops: Network::new(graph, channels),
                        dats,
                        python,
                    };
                    let path = graph.path(id);
                    let eval = ctx.eval_for_node(graph, id, &net, &path);
                    sop.cook_node_arc(graph, id, ctx, &eval, geometry)?
                };
                geometry.insert_arc(id, data);
                Ok(otd_core::CookOutput::Updated)
            }
            Family::Top => {
                let foreign = crossings(graph, id, top, channels, dats, geometry, ctx);
                let net = FullNetwork {
                    chops: Network::new(graph, channels),
                    dats,
                    python,
                };
                let path = graph.path(id);
                let eval = ctx.eval_for_node(graph, id, &net, &path);
                let mut pixels = std::collections::HashMap::new();
                for geo in graph.walk() {
                    if graph.node(geo).op_type != "geometryCOMP" {
                        continue;
                    }
                    let path = graph
                        .node(geo)
                        .param("instancetop")
                        .map(|p| p.eval(&eval).as_str())
                        .unwrap_or_default();
                    if path.trim().is_empty() {
                        continue;
                    }
                    if let Some(src) = graph.find(path.trim()) {
                        top.want_chop_pixel_readback(src);
                        if let Some(cached) = top.chop_pixel_cache(src) {
                            pixels.insert(src, cached);
                        }
                    }
                }
                let view = SceneView {
                    graph,
                    geometry,
                    channels,
                    pixels,
                    ctx: eval,
                };
                top.cook_top(graph, id, ctx, &eval, Some(&view), &foreign)
            }
            Family::Dat => {
                let foreign = crossings(graph, id, top, channels, dats, geometry, ctx);
                let keyboard_keys = chop.io.input.keys.clone();
                let data = {
                    let net = FullNetwork {
                        chops: Network::new(graph, channels),
                        dats,
                        python,
                    };
                    let path = graph.path(id);
                    let eval = ctx.eval_for_node(graph, id, &net, &path);
                    let scripts = PythonScripts { python };
                    let chop_table_src = info::choptodat_chop_table_src(graph, id, channels, &eval);
                    dat.cook_node(
                        graph,
                        id,
                        ctx,
                        &eval,
                        dats,
                        Some(&scripts),
                        foreign,
                        Some(&keyboard_keys),
                        chop_table_src,
                    )?
                };
                dats.insert(id, data);
                Ok(otd_core::CookOutput::Updated)
            }
            Family::Comp
                if graph
                    .get(id)
                    .is_some_and(|n| geotext_comp::is_geotext_type(&n.op_type)) =>
            {
                let net = FullNetwork {
                    chops: Network::new(graph, channels),
                    dats,
                    python,
                };
                let path = graph.path(id);
                let eval = ctx.eval_for_node(graph, id, &net, &path);
                let node = graph.node(id);
                let text = node
                    .param("text")
                    .map(|p| p.eval(&eval).as_str())
                    .unwrap_or_default();
                let scale = node
                    .param("scale")
                    .map(|p| p.eval(&eval).as_f64())
                    .unwrap_or(1.0) as f32;
                let aligny = node
                    .param("aligny")
                    .map(|p| p.eval(&eval).as_str())
                    .unwrap_or_else(|| "baseline".into());
                let alignymode = node
                    .param("alignymode")
                    .map(|p| p.eval(&eval).as_str())
                    .unwrap_or_else(|| "bbox".into());
                geometry.insert(
                    id,
                    otd_sop::geotext::cook_geometry(&text, scale, &aligny, &alignymode),
                );
                Ok(otd_core::CookOutput::Updated)
            }
            // COMPs hold sub-networks; the other families are later phases.
            _ => Ok(otd_core::CookOutput::Updated),
        }
    }
}
