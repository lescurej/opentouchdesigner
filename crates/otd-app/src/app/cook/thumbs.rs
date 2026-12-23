use super::super::NativeTopView;
use super::{VIEWER_THUMB_CAP, VIEWER_THUMB_MAX, VIEWER_THUMB_MAX_PLAYING};
use egui::TextureId;
use otd_core::NodeId;

impl super::super::OtdApp {
    pub fn thumbnail(&mut self, id: NodeId) -> Option<(TextureId, [u32; 2])> {
        let (w, h) = self.snapshot_top_meta(id).or_else(|| {
            self.engine
                .top_output_meta(&self.graph, id)
                .map(|(w, h, _)| (w, h))
        })?;
        let version = self.snapshot_output_version(id);
        let size = [w, h];
        self.thumb_sizes.insert(id, size);
        let floor = if self.transport.playing {
            VIEWER_THUMB_MAX_PLAYING
        } else {
            VIEWER_THUMB_MAX
        };
        let cap = self.viewer_thumb_cap(id, floor);
        let (want_w, want_h) = thumb_fit(w, h, cap);
        let (tid, needs_sync) = match self.thumbs.get(&id) {
            Some(thumb)
                if thumb.version == version
                    && thumb.texture.width() == want_w
                    && thumb.texture.height() == want_h =>
            {
                (thumb.egui_id, false)
            }
            Some(thumb) => (thumb.egui_id, true),
            None => {
                if self.wants_live_thumbnail(id) {
                    self.queue_texture_sync(id);
                }
                return None;
            }
        };
        if needs_sync {
            if self.wants_live_thumbnail(id) {
                self.queue_texture_sync(id);
            } else if let Some(thumb) = self.thumbs.get(&id) {
                return Some((thumb.egui_id, size));
            }
        }
        Some((tid, size))
    }

    pub(crate) fn queue_texture_sync(&mut self, id: NodeId) {
        if !self.pending_texture_sync.contains(&id) {
            self.pending_texture_sync.push(id);
        }
    }

    pub(crate) fn sync_playing_display_blits(&mut self, ctx: &egui::Context) {
        if !self.transport.playing {
            return;
        }
        if self.frame_perf_probe.did_cook && self.background_engine.is_paused_for_ui() {
            return;
        }
        let queue: Vec<NodeId> = self
            .canvas
            .visible
            .iter()
            .copied()
            .filter(|id| self.wants_live_thumbnail(*id))
            .collect();
        for id in queue {
            self.queue_texture_sync(id);
        }
        self.run_thumb_blit_batch(ctx, VIEWER_THUMB_MAX_PLAYING, true);
    }

    pub(crate) fn sync_pending_textures(&mut self, ctx: &egui::Context) {
        if self.transport.playing {
            return;
        }
        self.run_thumb_blit_batch(ctx, VIEWER_THUMB_MAX, true);
    }

    fn viewer_thumb_cap(&self, id: NodeId, floor: u32) -> u32 {
        let size = crate::canvas::node_world_size(self, id);
        let view_zoom = self
            .canvas
            .viewer_top_zoom
            .get(&id)
            .copied()
            .unwrap_or(1.0)
            .max(1.0);
        let px = size.x.max(size.y)
            * self.canvas.view.zoom.max(0.01)
            * view_zoom
            * self.ui_pixels_per_point.max(1.0);
        (px.round() as u32).clamp(floor, VIEWER_THUMB_CAP)
    }

    fn run_thumb_blit_batch(&mut self, ctx: &egui::Context, thumb_cap: u32, update_probe: bool) {
        let sync_started = std::time::Instant::now();
        let batch = self.take_texture_sync_batch();
        let batch_len = batch.len() as u32;
        if batch.is_empty() {
            if update_probe {
                self.frame_perf_probe.sync_ms = sync_started.elapsed().as_secs_f64() * 1000.0;
                self.frame_perf_probe.sync_blits = 0;
            }
            return;
        }

        let versions: Vec<(NodeId, u64)> = batch
            .iter()
            .map(|id| (*id, self.snapshot_output_version(*id)))
            .collect();
        for id in &batch {
            let cap = self.viewer_thumb_cap(*id, thumb_cap);
            if !self.prepare_thumb_rgba_target(ctx, *id, cap) {
                self.free_thumbnail(*id);
            }
        }

        let time = self.time;
        let blit_targets: Vec<(NodeId, wgpu::TextureView)> = batch
            .iter()
            .filter_map(|id| self.thumbs.get(id).map(|t| (*id, t.view.clone())))
            .collect();
        let mut rt = self.engine.runtime.lock().expect("engine runtime lock");
        rt.engines.flush_deferred_gpu_submit();
        rt.engines.top.begin_frame();
        let mut ok_ids = Vec::new();
        let graph = &self.graph;
        for (id, dst) in &blit_targets {
            let blit_ok = match rt.engines.top.output(graph, *id).cloned() {
                None => false,
                Some(src) => rt
                    .engines
                    .top
                    .blit_to_rgba8_unorm(graph, &src, dst, &time)
                    .is_ok(),
            };
            if blit_ok {
                ok_ids.push(*id);
            }
        }
        rt.engines.finish_thumb_blit_frame();
        drop(rt);

        let ok: std::collections::HashSet<_> = ok_ids.into_iter().collect();
        for id in batch {
            if !ok.contains(&id) {
                self.free_thumbnail(id);
                continue;
            }
            let version = versions
                .iter()
                .find(|(nid, _)| *nid == id)
                .map(|(_, v)| *v)
                .unwrap_or(0);
            if let Some(thumb) = self.thumbs.get_mut(&id) {
                thumb.version = version;
            }
        }
        if update_probe {
            self.frame_perf_probe.sync_ms = sync_started.elapsed().as_secs_f64() * 1000.0;
            self.frame_perf_probe.sync_blits = batch_len;
        }
    }

    fn prepare_thumb_rgba_target(
        &mut self,
        _ctx: &egui::Context,
        id: NodeId,
        thumb_cap: u32,
    ) -> bool {
        let (src_w, src_h) = match self.snapshot_top_meta(id).or_else(|| {
            self.engine
                .top_output_meta(&self.graph, id)
                .map(|(w, h, _)| (w, h))
        }) {
            Some(dim) => dim,
            None => return false,
        };
        let (w, h) = thumb_fit(src_w, src_h, thumb_cap);
        self.thumb_sizes.insert(id, [src_w, src_h]);

        let need_alloc = self
            .thumbs
            .get(&id)
            .map(|t| t.texture.width() != w || t.texture.height() != h)
            .unwrap_or(true);
        if !need_alloc {
            return true;
        }

        let device = self.render_state.device.clone();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("otd viewer rgba8"),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let egui_id = if let Some(old) = self.thumbs.get(&id) {
            self.render_state
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    &device,
                    &view,
                    wgpu::FilterMode::Linear,
                    old.egui_id,
                );
            old.egui_id
        } else {
            self.render_state.renderer.write().register_native_texture(
                &device,
                &view,
                wgpu::FilterMode::Linear,
            )
        };
        self.thumbs.insert(
            id,
            NativeTopView {
                texture,
                view,
                egui_id,
                version: 0,
            },
        );
        true
    }

    pub(crate) fn sop_viewer_image(&self, id: NodeId) -> Option<TextureId> {
        self.sop_thumbs.get(&id).map(|thumb| thumb.egui_id)
    }

    pub(crate) fn sync_sop_viewers(&mut self, ctx: &egui::Context) {
        let wanted = self.sop_viewer_ids();
        let staged: Vec<(NodeId, otd_gpu::OrbitCamera)> = wanted
            .iter()
            .map(|id| {
                (
                    *id,
                    self.canvas
                        .viewer_sop_orbit
                        .get(id)
                        .copied()
                        .unwrap_or_default(),
                )
            })
            .collect();
        let orbits: Vec<(NodeId, otd_gpu::OrbitCamera)> = {
            let mut rt = self.engine_rt();
            staged
                .into_iter()
                .filter(|(id, _)| rt.engines.preview_has_points(&self.graph, *id))
                .collect()
        };
        let keep: Vec<NodeId> = orbits.iter().map(|(id, _)| *id).collect();
        let gone: Vec<NodeId> = self
            .sop_thumbs
            .keys()
            .copied()
            .filter(|id| !keep.contains(id))
            .collect();
        for id in gone {
            self.free_sop_viewer(id);
        }
        if orbits.is_empty() {
            let mut rt = self.engine_rt();
            rt.engines.drop_sop_previews_except(&[]);
            return;
        }

        let ppp = ctx.pixels_per_point();
        let sizes: Vec<(NodeId, u32, u32)> = orbits
            .iter()
            .map(|(id, _)| {
                let (w, h) = sop_preview_px(self, *id, ppp);
                (*id, w, h)
            })
            .collect();
        for (id, w, h) in &sizes {
            self.prepare_sop_viewer_target(*id, *w, *h);
        }
        let targets: Vec<(NodeId, wgpu::TextureView, otd_gpu::OrbitCamera, u32, u32)> = orbits
            .iter()
            .filter_map(|(id, orbit)| {
                let (_, w, h) = sizes.iter().find(|(sid, _, _)| sid == id).copied()?;
                self.sop_thumbs
                    .get(id)
                    .map(|thumb| (*id, thumb.view.clone(), *orbit, w, h))
            })
            .collect();
        let time = self.time;
        let mut failed = Vec::new();
        {
            let mut rt = self.engine.runtime.lock().expect("engine runtime lock");
            rt.engines.flush_deferred_gpu_submit();
            rt.engines.top.begin_frame();
            let keep_ids: Vec<NodeId> = targets.iter().map(|(id, _, _, _, _)| *id).collect();
            rt.engines.drop_sop_previews_except(&keep_ids);
            for (id, dst, orbit, width, height) in &targets {
                let rendered =
                    rt.engines
                        .render_stored_sop_preview(&self.graph, *id, orbit, *width, *height);
                let src = rt.engines.top.sop_preview_texture(*id).cloned();
                let blitted = rendered.is_ok()
                    && src.is_some_and(|src| {
                        rt.engines
                            .top
                            .blit_to_rgba8_unorm(&self.graph, &src, dst, &time)
                            .is_ok()
                    });
                if !blitted {
                    failed.push(*id);
                }
            }
            rt.engines.finish_thumb_blit_frame();
        }
        for id in failed {
            self.free_sop_viewer(id);
        }
    }

    fn sop_viewer_ids(&self) -> Vec<NodeId> {
        let mut ids = Vec::new();
        for &id in &self.canvas.visible {
            if !self.graph.contains(id) {
                continue;
            }
            let node = self.graph.node(id);
            if (node.family == otd_core::Family::Sop
                || otd_gpu::scene::is_geometry_comp(&node.op_type))
                && node.flags.viewer
            {
                ids.push(id);
            }
        }
        if self.graph.contains(self.canvas.current) {
            for id in crate::canvas::comp_display::background_display_nodes(
                &self.graph,
                self.canvas.current,
            ) {
                let node = self.graph.node(id);
                if (node.family == otd_core::Family::Sop
                    || otd_gpu::scene::is_geometry_comp(&node.op_type))
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
        }
        ids
    }

    fn prepare_sop_viewer_target(&mut self, id: NodeId, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let need_alloc = self
            .sop_thumbs
            .get(&id)
            .map(|thumb| thumb.texture.width() != w || thumb.texture.height() != h)
            .unwrap_or(true);
        if !need_alloc {
            return;
        }
        let device = self.render_state.device.clone();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("otd sop viewer"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let egui_id = if let Some(old) = self.sop_thumbs.get(&id) {
            self.render_state
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    &device,
                    &view,
                    wgpu::FilterMode::Linear,
                    old.egui_id,
                );
            old.egui_id
        } else {
            self.render_state.renderer.write().register_native_texture(
                &device,
                &view,
                wgpu::FilterMode::Linear,
            )
        };
        self.sop_thumbs.insert(
            id,
            NativeTopView {
                texture,
                view,
                egui_id,
                version: 0,
            },
        );
    }
}

fn thumb_fit(src_w: u32, src_h: u32, thumb_cap: u32) -> (u32, u32) {
    let longest = src_w.max(src_h).max(1);
    if longest > thumb_cap {
        let s = thumb_cap as f32 / longest as f32;
        (
            (src_w as f32 * s).round().max(1.0) as u32,
            (src_h as f32 * s).round().max(1.0) as u32,
        )
    } else {
        (src_w, src_h)
    }
}

fn sop_preview_px(app: &crate::app::OtdApp, id: NodeId, ppp: f32) -> (u32, u32) {
    let size = crate::canvas::node_world_size(app, id);
    let zoom = app.canvas.view.zoom.max(0.01) * ppp;
    let mut w = (size.x * zoom).max(1.0);
    let mut h = (size.y * zoom).max(1.0);
    let longest = w.max(h);
    let min = otd_gpu::engine::SOP_PREVIEW_SIZE as f32;
    let max = otd_gpu::engine::SOP_PREVIEW_MAX as f32;
    if longest > max {
        let s = max / longest;
        w *= s;
        h *= s;
    } else if longest < min {
        let s = min / longest;
        w *= s;
        h *= s;
    }
    (w.round().max(1.0) as u32, h.round().max(1.0) as u32)
}
