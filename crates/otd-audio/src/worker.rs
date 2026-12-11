use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SupportedBufferSize, SupportedStreamConfig};
use rtrb::{Producer, RingBuffer};

use crate::executor::AudioExecutor;
use crate::plan::AudioPlan;
use crate::resample::LinearResampler;
use crate::swap::{PlanSender, plan_channel};
use crate::thread_qos::{promote_audio_thread, promote_current_thread_interactive};

pub const BLOCK_FRAMES: usize = 256;
const PLAN_QUEUE: usize = 4;
const DEVICE_BUFFER_FRAMES: u32 = 128;

/// Owns the thread that renders plans. With a device, the worker waits for
/// the callback to report its real length, then renders that many frames into
/// a lock-free ring. The ring holds `ring_buffers` of the largest callback the
/// device allows. The callback only copies. Without a device, the worker
/// paces itself on a wall clock. Plans always run at the rate asked for: a
/// device that cannot open at that rate is fed through a resampler.
pub struct AudioWorker {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    _stream: Option<cpal::Stream>,
    plans: PlanSender,
    sample_rate: f64,
    channels: usize,
    underruns: Arc<AtomicU64>,
    callback_frames: Arc<AtomicU32>,
    ring_frames: usize,
    ring_buffers: u32,
    max_callback_frames: usize,
    backlog_frames: Arc<AtomicUsize>,
}

impl AudioWorker {
    pub fn start_device(
        device_name: &str,
        want_channels: usize,
        sample_rate: f64,
        ring_buffers: u32,
    ) -> Result<Self, String> {
        let device = find_output_device(device_name)?;
        let sample_rate = sample_rate.max(1.0);
        let config = pick_f32_output(&device, want_channels, sample_rate.round() as u32)?;
        let hw_frames = device_buffer_frames(&config);
        let ring_buffers = ring_buffers.clamp(2, 16);
        match launch_device(
            &device,
            &config,
            hw_frames,
            sample_rate,
            ring_buffers,
            BufferSize::Fixed(hw_frames),
        ) {
            Ok(worker) => Ok(worker),
            Err(fixed_err) => launch_device(
                &device,
                &config,
                hw_frames,
                sample_rate,
                ring_buffers,
                BufferSize::Default,
            )
            .map_err(|e| format!("{fixed_err}; default buffer: {e}")),
        }
    }

    pub fn start_clock(sample_rate: f64, channels: usize) -> Result<Self, String> {
        let sample_rate = sample_rate.max(1.0);
        let channels = channels.max(1);
        let (plans, rx) = plan_channel(PLAN_QUEUE);
        let mut executor = AudioExecutor::new(Box::new(AudioPlan::empty(BLOCK_FRAMES)), Some(rx));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_w = stop.clone();
        let underruns = Arc::new(AtomicU64::new(0));
        let late = underruns.clone();
        let period = Duration::from_secs_f64(BLOCK_FRAMES as f64 / sample_rate);
        let join = thread::Builder::new()
            .name("otd-audio-clock".into())
            .spawn(move || {
                if let Err(error) = promote_current_thread_interactive() {
                    log::warn!("audio clock priority: {error}");
                }
                let mut scratch = vec![0.0f32; BLOCK_FRAMES * channels];
                let mut deadline = Instant::now();
                while !stop_w.load(Ordering::Relaxed) {
                    executor.render(&mut scratch, channels);
                    deadline += period;
                    let now = Instant::now();
                    if deadline > now {
                        thread::sleep(deadline - now);
                    } else if now - deadline > period * 4 {
                        late.fetch_add(1, Ordering::Relaxed);
                        deadline = now;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            join: Some(join),
            _stream: None,
            plans,
            sample_rate,
            channels,
            underruns,
            callback_frames: Arc::new(AtomicU32::new(0)),
            ring_frames: 0,
            ring_buffers: 0,
            max_callback_frames: 0,
            backlog_frames: Arc::new(AtomicUsize::new(0)),
        })
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub fn take_underruns(&self) -> u64 {
        self.underruns.swap(0, Ordering::Relaxed)
    }

    pub fn callback_frames(&self) -> u32 {
        self.callback_frames.load(Ordering::Acquire)
    }

    pub fn ring_frames(&self) -> usize {
        self.ring_frames
    }

    pub fn ring_buffers(&self) -> u32 {
        self.ring_buffers
    }

    pub fn max_callback_frames(&self) -> usize {
        self.max_callback_frames
    }

    pub fn output_backlog_frames(&self) -> usize {
        self.backlog_frames.load(Ordering::Relaxed)
    }

    /// `plan` must already be prepared at [`Self::sample_rate`].
    pub fn publish(&mut self, plan: Box<AudioPlan>) -> Result<(), Box<AudioPlan>> {
        self.plans.publish(plan)
    }

    pub fn collect_retired(&mut self) {
        self.plans.collect_retired();
    }
}

impl Drop for AudioWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn device_buffer_frames(config: &SupportedStreamConfig) -> u32 {
    match config.buffer_size() {
        SupportedBufferSize::Range { min, max } => DEVICE_BUFFER_FRAMES.clamp(*min, *max),
        SupportedBufferSize::Unknown => DEVICE_BUFFER_FRAMES,
    }
}

fn max_callback_frames(config: &SupportedStreamConfig) -> usize {
    match config.buffer_size() {
        SupportedBufferSize::Range { max, .. } => (*max).max(1) as usize,
        SupportedBufferSize::Unknown => 8192,
    }
}

fn launch_device(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    hw_frames: u32,
    sample_rate: f64,
    ring_buffers: u32,
    buffer: BufferSize,
) -> Result<AudioWorker, String> {
    let channels = config.channels().max(1) as usize;
    let device_rate = f64::from(config.sample_rate());
    let hw_frames = hw_frames.max(1) as usize;
    let ring_buffers = ring_buffers.clamp(2, 16);
    let max_block = max_callback_frames(config).max(hw_frames);
    let cap_frames = max_block * ring_buffers as usize;
    let ring_samples = cap_frames * channels + channels;
    let resampler = ((device_rate - sample_rate).abs() > 0.5)
        .then(|| LinearResampler::new(sample_rate, device_rate, channels));
    let (producer, consumer) = RingBuffer::<f32>::new(ring_samples);
    let backlog_frames = Arc::new(AtomicUsize::new(0));
    let underruns = Arc::new(AtomicU64::new(0));
    let started = Arc::new(AtomicBool::new(false));
    let observed = Arc::new(AtomicU32::new(0));
    let wake: Arc<Mutex<Option<Thread>>> = Arc::new(Mutex::new(None));
    let stream = open_output(
        device,
        config,
        buffer,
        OutputCallback {
            consumer,
            underruns: underruns.clone(),
            started: started.clone(),
            observed: observed.clone(),
            wake: wake.clone(),
        },
    )?;
    let (plans, rx) = plan_channel(PLAN_QUEUE);
    let executor = AudioExecutor::new(Box::new(AudioPlan::empty(BLOCK_FRAMES)), Some(rx));
    let stop = Arc::new(AtomicBool::new(false));
    let period = Duration::from_secs_f64(hw_frames as f64 / device_rate.max(1.0));
    let join = spawn_device_thread(DeviceRender {
        producer,
        executor,
        resampler,
        stop: stop.clone(),
        started,
        observed: observed.clone(),
        wake,
        channels,
        max_block_frames: max_block,
        ring_buffers,
        ring_samples,
        period,
        backlog_frames: backlog_frames.clone(),
    })?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(AudioWorker {
        stop,
        join: Some(join),
        _stream: Some(stream),
        plans,
        sample_rate,
        channels,
        underruns,
        callback_frames: observed,
        ring_frames: cap_frames,
        ring_buffers,
        max_callback_frames: max_block,
        backlog_frames,
    })
}

fn project_frames_for(resampler: &LinearResampler, hw_frames: usize) -> usize {
    let mut frames = 1;
    while resampler.max_output_frames(frames) < hw_frames && frames < hw_frames * 8 {
        frames += 1;
    }
    while frames > 1 && resampler.max_output_frames(frames) > hw_frames {
        frames -= 1;
    }
    frames.max(1)
}

struct OutputCallback {
    consumer: rtrb::Consumer<f32>,
    underruns: Arc<AtomicU64>,
    started: Arc<AtomicBool>,
    observed: Arc<AtomicU32>,
    wake: Arc<Mutex<Option<Thread>>>,
}

fn open_output(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    buffer: BufferSize,
    mut callback: OutputCallback,
) -> Result<cpal::Stream, String> {
    let mut stream_config = config.config();
    let channels = stream_config.channels.max(1) as usize;
    stream_config.buffer_size = buffer;
    device
        .build_output_stream(
            stream_config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let frames = data.len() / channels;
                if frames > 0 {
                    callback.observed.store(frames as u32, Ordering::Release);
                }
                let (_filled, rest) = callback.consumer.pop_partial_slice(data);
                if !rest.is_empty() {
                    rest.fill(0.0);
                    if callback.started.load(Ordering::Relaxed) {
                        callback.underruns.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if let Ok(slot) = callback.wake.try_lock() {
                    if let Some(thread) = slot.as_ref() {
                        thread.unpark();
                    }
                }
            },
            |err| log::warn!("audio output error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

struct DeviceRender {
    producer: Producer<f32>,
    executor: AudioExecutor,
    resampler: Option<LinearResampler>,
    stop: Arc<AtomicBool>,
    started: Arc<AtomicBool>,
    observed: Arc<AtomicU32>,
    wake: Arc<Mutex<Option<Thread>>>,
    channels: usize,
    max_block_frames: usize,
    ring_buffers: u32,
    ring_samples: usize,
    period: Duration,
    backlog_frames: Arc<AtomicUsize>,
}

fn queued_frames(ring_samples: usize, free_samples: usize, channels: usize) -> usize {
    let channels = channels.max(1);
    ring_samples.saturating_sub(free_samples) / channels
}

fn at_output_depth(queued_frames: usize, callback_frames: usize, ring_buffers: u32) -> bool {
    queued_frames >= callback_frames.max(1) * ring_buffers as usize
}

fn spawn_device_thread(mut render: DeviceRender) -> Result<JoinHandle<()>, String> {
    thread::Builder::new()
        .name("otd-audio-worker".into())
        .spawn(move || {
            if let Err(error) = promote_audio_thread(render.period) {
                log::warn!("audio thread priority: {error}");
            }
            if let Ok(mut slot) = render.wake.lock() {
                *slot = Some(thread::current());
            }
            let mut scratch = vec![0.0f32; render.max_block_frames * render.channels];
            let mut converted = Vec::with_capacity(render.max_block_frames * render.channels);
            while !render.stop.load(Ordering::Relaxed) {
                let seen = render.observed.load(Ordering::Acquire) as usize;
                if seen == 0 {
                    thread::park_timeout(render.period);
                    continue;
                }
                let free = render.producer.slots();
                let backlog = queued_frames(render.ring_samples, free, render.channels);
                render.backlog_frames.store(backlog, Ordering::Relaxed);
                if at_output_depth(backlog, seen, render.ring_buffers) {
                    thread::park_timeout(render.period);
                    continue;
                }
                let quantum_frames = seen.min(render.max_block_frames).max(1);
                let quantum = quantum_frames * render.channels;
                if free < quantum {
                    thread::park_timeout(render.period);
                    continue;
                }
                let project = match render.resampler.as_ref() {
                    Some(resampler) => project_frames_for(resampler, quantum_frames),
                    None => quantum_frames,
                };
                let samples = project * render.channels;
                if scratch.len() < samples {
                    scratch.resize(samples, 0.0);
                }
                render
                    .executor
                    .render(&mut scratch[..samples], render.channels);
                let rendered = match render.resampler.as_mut() {
                    Some(resampler) => {
                        converted.clear();
                        resampler.process(&scratch[..samples], &mut converted);
                        converted.as_slice()
                    }
                    None => &scratch[..samples],
                };
                if rendered.is_empty() {
                    thread::park_timeout(render.period);
                    continue;
                }
                let (written, _) = render.producer.push_partial_slice(rendered);
                if !written.is_empty() {
                    render.started.store(true, Ordering::Relaxed);
                }
            }
        })
        .map_err(|e| e.to_string())
}

fn find_output_device(name: &str) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    let resolved = name.trim();
    let first;
    let want = if resolved.is_empty() {
        first = crate::output_device_names().into_iter().next();
        first.as_deref().unwrap_or("")
    } else {
        resolved
    };
    if want.is_empty() {
        return host
            .default_output_device()
            .ok_or_else(|| "no default audio output device".to_string());
    }
    host.output_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.description().ok().is_some_and(|desc| desc.name() == want))
        .ok_or_else(|| format!("no audio output device called `{want}`"))
}

fn pick_f32_output(
    device: &cpal::Device,
    want_channels: usize,
    want_rate: u32,
) -> Result<SupportedStreamConfig, String> {
    let ranges: Vec<_> = device
        .supported_output_configs()
        .map_err(|e| e.to_string())?
        .filter(|r| r.sample_format() == cpal::SampleFormat::F32)
        .collect();
    if ranges.is_empty() {
        return Err("audio output device has no f32 configuration".into());
    }
    let max_ch = ranges
        .iter()
        .map(|r| r.channels() as usize)
        .max()
        .unwrap_or(1);
    let target = want_channels.clamp(1, max_ch) as u16;
    let pool: Vec<_> = ranges.iter().filter(|r| r.channels() == target).collect();
    let pool = if pool.is_empty() {
        ranges.iter().collect()
    } else {
        pool
    };
    let range = pool
        .iter()
        .find(|r| r.min_sample_rate() <= want_rate && want_rate <= r.max_sample_rate())
        .or_else(|| pool.first())
        .ok_or("no output configuration")?;
    let rate = want_rate.clamp(range.min_sample_rate(), range.max_sample_rate());
    Ok(range.with_sample_rate(rate))
}

#[cfg(test)]
mod tests {
    use super::{at_output_depth, queued_frames};

    #[test]
    fn output_depth_is_callback_length_times_buffer_count() {
        assert!(!at_output_depth(255, 128, 2));
        assert!(at_output_depth(256, 128, 2));
        assert!(at_output_depth(300, 128, 2));
    }

    #[test]
    fn queued_frames_come_from_ring_free_space() {
        let channels = 2;
        let ring_samples = 10 * channels;
        assert_eq!(queued_frames(ring_samples, ring_samples, channels), 0);
        assert_eq!(queued_frames(ring_samples, ring_samples - 4, channels), 2);
    }
}
