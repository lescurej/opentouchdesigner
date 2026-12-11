use std::sync::Mutex;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};

const CACHE_TTL: Duration = Duration::from_secs(1);

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

struct Cache {
    at: Instant,
    output: Vec<String>,
    input: Vec<String>,
}

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_string())
}

fn listed(
    devices: Result<impl Iterator<Item = cpal::Device>, cpal::Error>,
    default: Option<cpal::Device>,
) -> Vec<String> {
    let mut names: Vec<String> = devices
        .map(|all| {
            all.filter_map(|device| device_name(&device))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if let Some(default) = default.and_then(|device| device_name(&device))
        && let Some(index) = names.iter().position(|name| name == &default)
        && index != 0
    {
        let name = names.remove(index);
        names.insert(0, name);
    }
    names
}

fn load() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    (
        listed(host.output_devices(), host.default_output_device()),
        listed(host.input_devices(), host.default_input_device()),
    )
}

pub fn refresh_audio_devices() {
    let mut slot = CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
    *slot = None;
}

fn cached() -> (Vec<String>, Vec<String>) {
    {
        let slot = CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(cache) = slot.as_ref()
            && cache.at.elapsed() < CACHE_TTL
        {
            return (cache.output.clone(), cache.input.clone());
        }
    }
    let (output, input) = load();
    let mut slot = CACHE.lock().unwrap_or_else(|poison| poison.into_inner());
    *slot = Some(Cache {
        at: Instant::now(),
        output: output.clone(),
        input: input.clone(),
    });
    (output, input)
}

pub fn output_device_names() -> Vec<String> {
    cached().0
}

pub fn input_device_names() -> Vec<String> {
    cached().1
}

pub fn resolve_output_device_name(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        output_device_names().into_iter().next().unwrap_or_default()
    } else {
        raw.to_string()
    }
}
