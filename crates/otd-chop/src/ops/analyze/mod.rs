use otd_core::indexmap::IndexMap;
use otd_core::Param;
use crate::data::{Channel, ChopData};

use super::{ChopCtx, ChopSpec};

const FUNCTIONS: &[&str] = &[
    "average",
    "maximum",
    "minimum",
    "maximumindex",
    "minimumindex",
    "sum",
    "rmspower",
    "firstpeakvalue",
    "firstpeakindex",
    "lastpeakvalue",
    "lastpeakindex",
    "highestpeakvalue",
    "highestpeakindex",
    "lowestpeakvalue",
    "lowestpeakindex",
    "totalpeaks",
    "duplicates",
    "length",
    "median",
    "rms",
];

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "function" => Param::menu("average", FUNCTIONS)
            .with_label("Function")
            .with_page("Analyze"),
        "allowstart" => Param::bool(false)
            .with_label("Allow Start Peaks")
            .with_page("Analyze"),
        "allowend" => Param::bool(false)
            .with_label("Allow End Peaks")
            .with_page("Analyze"),
        "nopeakvalue" => Param::float(-1.0)
            .with_label("No Peak Value")
            .with_page("Analyze"),
        "valleys" => Param::bool(false)
            .with_label("Valleys")
            .with_page("Analyze"),
        "timeslice" => Param::bool(false)
            .with_label("Time Slice")
            .with_page("Common"),
        "scope" => Param::str("*")
            .with_label("Scope")
            .with_page("Common"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let func_name = c.s("function");
    let func = canonical_function(&func_name);
    let scope = c.s("scope");
    let allow_start = c.b("allowstart");
    let allow_end = c.b("allowend");
    let valleys = c.b("valleys");
    let missing = c.f("nopeakvalue");
    let time_sliced = c.b("timeslice");
    let input = c.input(0);

    if func == "duplicates" {
        return cook_duplicates(input, &scope, time_sliced);
    }

    let channels = input
        .channels
        .iter()
        .map(|ch| {
            let v = if otd_core::pattern_matches_channel(&scope, &ch.name) {
                reduce(ch.as_slice(), func, allow_start, allow_end, valleys, missing)
            } else {
                ch.last()
            };
            Channel::new(ch.name.clone(), vec![v])
        })
        .collect();
    ChopData::new(channels, input.sample_rate, time_sliced)
}

fn canonical_function(func: &str) -> &str {
    match func {
        "rms" => "rmspower",
        other => other,
    }
}

fn reduce(
    samples: &[f32],
    func: &str,
    allow_start: bool,
    allow_end: bool,
    valleys: bool,
    missing: f32,
) -> f32 {
    let n = samples.len();
    let denom = n.max(1) as f32;
    match func {
        "maximum" => samples.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        "minimum" => samples.iter().copied().fold(f32::INFINITY, f32::min),
        "maximumindex" => extreme_index(samples, true),
        "minimumindex" => extreme_index(samples, false),
        "sum" => samples.iter().copied().sum(),
        "rmspower" => (samples.iter().map(|v| v * v).sum::<f32>() / denom).sqrt(),
        "length" => n as f32,
        "median" => median(samples),
        "totalpeaks" => {
            peak_indices(samples, allow_start, allow_end, valleys).len() as f32
        }
        "firstpeakvalue" | "firstpeakindex" | "lastpeakvalue" | "lastpeakindex"
        | "highestpeakvalue" | "highestpeakindex" | "lowestpeakvalue" | "lowestpeakindex" => {
            peak_value(samples, func, allow_start, allow_end, valleys, missing)
        }
        _ => samples.iter().copied().sum::<f32>() / denom,
    }
}

fn extreme_index(samples: &[f32], maximum: bool) -> f32 {
    let mut best_i = 0usize;
    let mut best = if maximum {
        f32::NEG_INFINITY
    } else {
        f32::INFINITY
    };
    for (i, v) in samples.iter().copied().enumerate() {
        let win = if maximum { v > best } else { v < best };
        if win {
            best = v;
            best_i = i;
        }
    }
    best_i as f32
}

fn median(samples: &[f32]) -> f32 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

fn steeper(a: f32, b: f32, valleys: bool) -> bool {
    if valleys { a < b } else { a > b }
}

fn peak_indices(samples: &[f32], allow_start: bool, allow_end: bool, valleys: bool) -> Vec<usize> {
    let n = samples.len();
    if n < 2 {
        return Vec::new();
    }
    let mut peaks = Vec::new();
    if allow_start && steeper(samples[0], samples[1], valleys) {
        peaks.push(0);
    }
    for i in 1..n - 1 {
        if steeper(samples[i], samples[i - 1], valleys) && steeper(samples[i], samples[i + 1], valleys)
        {
            peaks.push(i);
        }
    }
    if allow_end && steeper(samples[n - 1], samples[n - 2], valleys) {
        peaks.push(n - 1);
    }
    peaks
}

fn peak_value(
    samples: &[f32],
    func: &str,
    allow_start: bool,
    allow_end: bool,
    valleys: bool,
    missing: f32,
) -> f32 {
    let peaks = peak_indices(samples, allow_start, allow_end, valleys);
    let picked = match func {
        "firstpeakvalue" | "firstpeakindex" => peaks.first().copied(),
        "lastpeakvalue" | "lastpeakindex" => peaks.last().copied(),
        "highestpeakvalue" | "highestpeakindex" => extreme_peak(&peaks, samples, true),
        "lowestpeakvalue" | "lowestpeakindex" => extreme_peak(&peaks, samples, false),
        _ => None,
    };
    match picked {
        Some(i) if func.ends_with("index") => i as f32,
        Some(i) => samples[i],
        None => missing,
    }
}

fn extreme_peak(peaks: &[usize], samples: &[f32], highest: bool) -> Option<usize> {
    peaks.iter().copied().max_by(|&a, &b| {
        let order = samples[a]
            .partial_cmp(&samples[b])
            .unwrap_or(std::cmp::Ordering::Equal);
        if highest { order } else { order.reverse() }
    })
}

fn cook_duplicates(input: &ChopData, scope: &str, time_sliced: bool) -> ChopData {
    let mut channels = Vec::new();
    for ch in &input.channels {
        if !otd_core::pattern_matches_channel(scope, &ch.name) {
            channels.push(Channel::new(ch.name.clone(), ch.copy_samples()));
            continue;
        }
        let (values, counts, indexes) = distinct_values(ch.as_slice());
        channels.push(Channel::new(ch.name.clone(), values));
        channels.push(Channel::new(format!("{}_count", ch.name), counts));
        channels.push(Channel::new(format!("{}_index", ch.name), indexes));
    }
    let len = channels
        .iter()
        .map(|ch| ch.as_slice().len())
        .max()
        .unwrap_or(0)
        .max(1);
    for ch in &mut channels {
        if ch.as_slice().len() < len {
            ch.samples_mut().resize(len, 0.0);
        }
    }
    ChopData::new(channels, input.sample_rate, time_sliced)
}

fn distinct_values(samples: &[f32]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut values = Vec::new();
    let mut counts = Vec::new();
    let mut indexes = Vec::new();
    for (i, v) in samples.iter().copied().enumerate() {
        if let Some(slot) = values.iter().position(|u| *u == v) {
            counts[slot] += 1.0;
        } else {
            values.push(v);
            counts.push(1.0);
            indexes.push(i as f32);
        }
    }
    (values, counts, indexes)
}

pub const TYPE_NAME: &str = "analyzeCHOP";

pub fn spec() -> ChopSpec {
    super::on_frame_clock(super::spec(
        TYPE_NAME,
        "Analyze",
        &["in"],
        "Reduce each channel to one number.",
        params,
        cook,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peaks(samples: &[f32]) -> Vec<usize> {
        peak_indices(samples, false, false, false)
    }

    #[test]
    fn scalar_functions_match_the_channel() {
        let s = [1.0, 3.0, 2.0, 3.0];
        assert!((reduce(&s, "average", false, false, false, -1.0) - 2.25).abs() < 1e-6);
        assert_eq!(reduce(&s, "maximum", false, false, false, -1.0), 3.0);
        assert_eq!(reduce(&s, "minimum", false, false, false, -1.0), 1.0);
        assert_eq!(reduce(&s, "maximumindex", false, false, false, -1.0), 1.0);
        assert_eq!(reduce(&s, "minimumindex", false, false, false, -1.0), 0.0);
        assert_eq!(reduce(&s, "sum", false, false, false, -1.0), 9.0);
        assert_eq!(reduce(&s, "length", false, false, false, -1.0), 4.0);
        let rms = reduce(&s, "rmspower", false, false, false, -1.0);
        assert!((rms - (23.0f32 / 4.0).sqrt()).abs() < 1e-6);
        assert_eq!(reduce(&s, "median", false, false, false, -1.0), 3.0);
    }

    #[test]
    fn a_peak_is_strictly_above_both_neighbours() {
        let s = [0.0, 2.0, 0.0, 4.0, 1.0, 4.0, 0.0];
        assert_eq!(peaks(&s), vec![1, 3, 5]);
        assert_eq!(reduce(&s, "firstpeakindex", false, false, false, -1.0), 1.0);
        assert_eq!(reduce(&s, "firstpeakvalue", false, false, false, -1.0), 2.0);
        assert_eq!(reduce(&s, "lastpeakindex", false, false, false, -1.0), 5.0);
        assert_eq!(reduce(&s, "lastpeakvalue", false, false, false, -1.0), 4.0);
        assert_eq!(reduce(&s, "highestpeakindex", false, false, false, -1.0), 5.0);
        assert_eq!(reduce(&s, "highestpeakvalue", false, false, false, -1.0), 4.0);
        assert_eq!(reduce(&s, "lowestpeakindex", false, false, false, -1.0), 1.0);
        assert_eq!(reduce(&s, "lowestpeakvalue", false, false, false, -1.0), 2.0);
        assert_eq!(reduce(&s, "totalpeaks", false, false, false, -1.0), 3.0);
    }

    #[test]
    fn tied_highest_and_lowest_peaks_use_the_last_index() {
        let s = [0.0, 5.0, 0.0, 5.0, 1.0];
        assert_eq!(reduce(&s, "highestpeakindex", false, false, false, -1.0), 3.0);
        assert_eq!(reduce(&s, "lowestpeakindex", false, false, false, -1.0), 3.0);
    }

    #[test]
    fn start_and_end_samples_are_peaks_only_when_allowed() {
        let rising = [0.0, 1.0, 2.0];
        assert!(peaks(&rising).is_empty());
        assert_eq!(
            peak_indices(&rising, false, true, false),
            vec![2]
        );
        let falling = [3.0, 1.0, 2.0, 0.0];
        assert_eq!(peak_indices(&falling, true, false, false), vec![0, 2]);
        assert_eq!(
            reduce(&rising, "firstpeakvalue", false, false, false, -1.0),
            -1.0
        );
        assert_eq!(
            reduce(&rising, "totalpeaks", false, false, false, -1.0),
            0.0
        );
    }

    #[test]
    fn valleys_invert_the_peak_test() {
        let s = [3.0, 1.0, 4.0, 0.0, 2.0];
        assert_eq!(peak_indices(&s, false, false, true), vec![1, 3]);
        assert_eq!(reduce(&s, "lowestpeakvalue", false, false, true, -1.0), 0.0);
        assert_eq!(reduce(&s, "highestpeakindex", false, false, true, -1.0), 1.0);
    }

    #[test]
    fn duplicates_keep_first_seen_order() {
        let (values, counts, indexes) = distinct_values(&[1.0, 2.0, 1.0, 3.0, 2.0]);
        assert_eq!(values, vec![1.0, 2.0, 3.0]);
        assert_eq!(counts, vec![2.0, 2.0, 1.0]);
        assert_eq!(indexes, vec![0.0, 1.0, 3.0]);
    }
}
