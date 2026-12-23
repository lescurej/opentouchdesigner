//! Scene trait for TOP cooking.

use std::collections::HashMap;
use std::sync::Arc;

use otd_chop::engine::ChannelStore;
use otd_core::{EvalContext, Graph, NodeId};
use otd_sop::{Geometry, GeometryStore};

pub(crate) struct SceneView<'a> {
    pub(crate) graph: &'a Graph,
    pub(crate) geometry: &'a GeometryStore,
    pub(crate) channels: &'a ChannelStore,
    pub(crate) pixels: HashMap<NodeId, (u32, u32, Arc<Vec<f32>>)>,
    pub(crate) ctx: EvalContext<'a>,
}

impl otd_gpu::scene::Scene for SceneView<'_> {
    fn geometry(&self, path: &str) -> Option<&Geometry> {
        let id = self.graph.find(path)?;
        if self
            .graph
            .get(id)
            .is_some_and(|n| n.op_type == "geotextCOMP")
        {
            return self.geometry.get(id);
        }
        if self
            .graph
            .get(id)
            .is_some_and(|n| n.op_type == otd_gpu::scene::GEOMETRY)
        {
            let sop = otd_gpu::scene::presented_sop_ctx(self.graph, id, &self.ctx)?;
            let sop = self.graph.resolve_output(sop).unwrap_or(sop);
            return self.geometry.get(sop);
        }
        let id = self.graph.resolve_output(id)?;
        self.geometry.get(id)
    }

    fn geometry_arc(&self, path: &str) -> Option<std::sync::Arc<Geometry>> {
        let id = self.graph.find(path)?;
        if self
            .graph
            .get(id)
            .is_some_and(|n| n.op_type == "geotextCOMP")
        {
            return self.geometry.get_arc(id);
        }
        if self
            .graph
            .get(id)
            .is_some_and(|n| n.op_type == otd_gpu::scene::GEOMETRY)
        {
            let sop = otd_gpu::scene::presented_sop_ctx(self.graph, id, &self.ctx)?;
            let sop = self.graph.resolve_output(sop).unwrap_or(sop);
            return self.geometry.get_arc(sop);
        }
        let id = self.graph.resolve_output(id)?;
        self.geometry.get_arc(id)
    }

    fn channels(&self, path: &str) -> Option<Vec<(String, std::sync::Arc<Vec<f32>>)>> {
        let id = self.graph.resolve_output(self.graph.find(path)?)?;
        let data = self.channels.get(id)?;
        Some(
            data.channels
                .iter()
                .map(|c| (c.name.clone(), c.samples.clone()))
                .collect(),
        )
    }

    fn top_pixels(&self, path: &str) -> Option<(u32, u32, Arc<Vec<f32>>)> {
        let id = self.graph.resolve_output(self.graph.find(path)?)?;
        self.pixels.get(&id).cloned()
    }
}
