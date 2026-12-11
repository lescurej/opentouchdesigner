use otd_engine::{CookHint, CookReport, GraphSync, ProjectRuntime, background_cook_loop};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use super::OtdApp;

pub(super) struct BackgroundEngine {
    stop: Arc<AtomicBool>,
    ui_owns: Arc<AtomicBool>,
    hint: Arc<Mutex<CookHint>>,
    reports: Arc<Mutex<Vec<CookReport>>>,
    join: Option<JoinHandle<()>>,
    graph_sync: GraphSync,
}

impl BackgroundEngine {
    pub(super) fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            ui_owns: Arc::new(AtomicBool::new(true)),
            hint: Arc::new(Mutex::new(CookHint::default())),
            reports: Arc::new(Mutex::new(Vec::new())),
            join: None,
            graph_sync: GraphSync::default(),
        }
    }

    pub(super) fn is_paused_for_ui(&self) -> bool {
        self.join.is_some() && self.ui_owns.load(Ordering::Acquire)
    }

    fn ensure_started(&mut self, runtime: Arc<Mutex<ProjectRuntime>>) {
        if self.join.is_some() {
            return;
        }
        let stop = self.stop.clone();
        let ui_owns = self.ui_owns.clone();
        let hint = self.hint.clone();
        let reports = self.reports.clone();
        let join = thread::Builder::new()
            .name("otd-cook".into())
            .spawn(move || background_cook_loop(runtime, stop, ui_owns, hint, reports))
            .expect("otd-cook thread");
        self.join = Some(join);
    }

    fn publish(&self, app: &OtdApp) {
        let mut hint = self.hint.lock().expect("cook hint");
        hint.time = app.time;
        hint.roots = app.cook_roots(false);
        hint.playback = crate::engine_ui::playback_from_app(
            app.transport.playing,
            app.transport.looping,
            app.transport.scrubbing,
            app.transport.loop_range,
        );
        hint.input = app.input_state.clone();
        hint.fps = app.time.fps;
        hint.audio_ring_buffers = app.audio_ring_buffers();
        hint.defer_gpu_submit = app.transport.playing;
        hint.max_time_slice_ms = app.settings.max_time_slice_ms;
        hint.advance_timeline = true;
    }

    fn drain(&self) -> Vec<CookReport> {
        std::mem::take(&mut *self.reports.lock().expect("cook reports"))
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl OtdApp {
    pub(super) fn cook_in_background(&mut self) {
        self.background_engine
            .ensure_started(self.engine.runtime().clone());
        self.sync_graph_with_cook_thread();
        self.drain_background_reports();
        self.background_engine.publish(self);
        self.background_engine
            .ui_owns
            .store(false, Ordering::Release);
    }

    pub(super) fn take_cook_back(&mut self) {
        if !self.background_engine.ui_owns.swap(true, Ordering::AcqRel) {
            self.sync_graph_with_cook_thread();
            self.background_engine.graph_sync = GraphSync::default();
        }
        self.drain_background_reports();
    }

    fn sync_graph_with_cook_thread(&mut self) {
        let runtime = self.engine.runtime().clone();
        let cook_wrote = {
            let mut rt = runtime.lock().expect("engine runtime lock");
            self.background_engine
                .graph_sync
                .sync(&mut self.graph, &mut rt.graph)
        };
        if cook_wrote {
            self.repair_app_graph_pointers();
        }
    }

    fn drain_background_reports(&mut self) {
        let pending = self.background_engine.drain();
        if !pending.is_empty() {
            self.frame_perf_probe.did_cook = true;
        }
        for report in &pending {
            self.time = report.time;
            self.apply_engine_frame(&report.result);
        }
        if let Some(report) = pending.last() {
            self.transport.scrubbing = report.scrubbing;
        }
    }

    pub(super) fn shutdown_background_engine(&mut self) {
        self.background_engine.shutdown();
        self.playback_activity.set_playing(false);
    }
}
