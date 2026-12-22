use std::sync::{Arc, Mutex};

use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};
use crate::ops::ChopCtx;



pub(crate) struct MidiState {
    pub(crate) notes: Box<[f32; 128]>,
    pub(crate) ccs: Box<[f32; 128]>,
    pub(crate) seen_ccs: Vec<u8>,
    pub(crate) last_note: f32,
    pub(crate) velocity: f32,
    pub(crate) pitchbend: f32,
}

impl Default for MidiState {
    fn default() -> Self {
        MidiState {
            notes: Box::new([0.0; 128]),
            ccs: Box::new([0.0; 128]),
            seen_ccs: Vec::new(),
            last_note: 0.0,
            velocity: 0.0,
            pitchbend: 0.0,
        }
    }
}

pub(crate) struct MidiIn {
    _conn: midir::MidiInputConnection<()>,
    state: Arc<Mutex<MidiState>>,
    port: String,
}

impl MidiIn {
    fn open(requested: &str) -> Result<MidiIn, String> {
        let input = midir::MidiInput::new("OpenTouchDesigner").map_err(|e| e.to_string())?;
        let ports = input.ports();
        if ports.is_empty() {
            return Err("no MIDI input ports".into());
        }
        let port = if requested.trim().is_empty() {
            ports[0].clone()
        } else {
            ports
                .iter()
                .find(|p| {
                    input
                        .port_name(p)
                        .map(|n| n.contains(requested))
                        .unwrap_or(false)
                })
                .cloned()
                .ok_or_else(|| format!("no MIDI port matching `{requested}`"))?
        };
        let port_name = input.port_name(&port).unwrap_or_else(|_| "?".into());

        let state = Arc::new(Mutex::new(MidiState::default()));
        let sink = state.clone();
        let conn = input
            .connect(
                &port,
                "otd-midi-in",
                move |_stamp, message, _| {
                    let Ok(mut s) = sink.try_lock() else { return };
                    apply_midi(&mut s, message);
                },
                (),
            )
            .map_err(|e| e.to_string())?;
        Ok(MidiIn {
            _conn: conn,
            state,
            port: port_name,
        })
    }
}

/// Decode the handful of messages a visual patch actually uses.
pub(crate) fn apply_midi(s: &mut MidiState, message: &[u8]) {
    if message.len() < 2 {
        return;
    }
    let status = message[0] & 0xf0;
    let d1 = message[1] & 0x7f;
    let d2 = message.get(2).copied().unwrap_or(0) & 0x7f;
    match status {
        // Note on with zero velocity is a note off, by convention.
        0x90 if d2 > 0 => {
            s.notes[d1 as usize] = d2 as f32 / 127.0;
            s.last_note = d1 as f32;
            s.velocity = d2 as f32 / 127.0;
        }
        0x80 | 0x90 => {
            s.notes[d1 as usize] = 0.0;
            if s.last_note == d1 as f32 {
                s.velocity = 0.0;
            }
        }
        0xb0 => {
            s.ccs[d1 as usize] = d2 as f32 / 127.0;
            if !s.seen_ccs.contains(&d1) && s.seen_ccs.len() < 32 {
                s.seen_ccs.push(d1);
            }
        }
        0xe0 => {
            let raw = ((d2 as i32) << 7 | d1 as i32) - 8192;
            s.pitchbend = raw as f32 / 8192.0;
        }
        _ => {}
    }
}

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "device".into(),
        Param::str("").with_label("Port (blank = first)"),
    );
    m.insert(
        "notes".into(),
        Param::str("").with_label("Notes (e.g. 36 38 42)"),
    );
    m
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let requested = c
        .node
        .param("device")
        .map(|p| p.eval(c.eval).as_str())
        .unwrap_or_default();
    let wanted_notes: Vec<u8> = c
        .node
        .param("notes")
        .map(|p| p.eval(c.eval).as_str())
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    let path = c.path.to_string();
    let rate = c.rate();
    let n = slice_len(rate, c.time);

    let needs_open = match c.io.midi.get(&path) {
        Some(m) => !requested.trim().is_empty() && !m.port.contains(&requested),
        None => true,
    };
    if needs_open {
        match MidiIn::open(&requested) {
            Ok(m) => {
                c.io.clear_note(&path);
                c.io.midi.insert(path.clone(), m);
            }
            Err(e) => {
                c.io.note(&path, e);
                c.io.midi.remove(&path);
            }
        }
    }

    let mut channels = Vec::new();
    if let Some(midi) = c.io.midi.get(&path) {
        if let Ok(s) = midi.state.lock() {
            channels.push(Channel::constant("note", s.last_note, n));
            channels.push(Channel::constant("velocity", s.velocity, n));
            channels.push(Channel::constant("pitchbend", s.pitchbend, n));
            for cc in &s.seen_ccs {
                channels.push(Channel::constant(format!("cc{cc}"), s.ccs[*cc as usize], n));
            }
            for note in &wanted_notes {
                channels.push(Channel::constant(
                    format!("n{note}"),
                    s.notes[*note as usize % 128],
                    n,
                ));
            }
        }
    }
    if channels.is_empty() {
        channels.push(Channel::constant("note", 0.0, n));
        channels.push(Channel::constant("velocity", 0.0, n));
        channels.push(Channel::constant("pitchbend", 0.0, n));
        for note in &wanted_notes {
            channels.push(Channel::constant(format!("n{note}"), 0.0, n));
        }
    }
    ChopData::new(channels, rate, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_notes_and_controls_are_decoded() {
        let mut s = MidiState::default();
        apply_midi(&mut s, &[0x90, 60, 100]);
        assert_eq!(s.last_note, 60.0);
        assert!((s.velocity - 100.0 / 127.0).abs() < 1e-6);
        assert!(s.notes[60] > 0.0);

        apply_midi(&mut s, &[0x90, 60, 0]);
        assert_eq!(s.notes[60], 0.0);
        assert_eq!(s.velocity, 0.0);

        apply_midi(&mut s, &[0xb0, 74, 127]);
        assert_eq!(s.ccs[74], 1.0);
        assert_eq!(s.seen_ccs, vec![74]);
        apply_midi(&mut s, &[0xb0, 74, 0]);
        assert_eq!(s.seen_ccs, vec![74]);

        apply_midi(&mut s, &[0xe0, 0, 64]);
        assert!(s.pitchbend.abs() < 1e-6);
        apply_midi(&mut s, &[0xe0, 127, 127]);
        assert!(s.pitchbend > 0.99);
    }

    #[test]
    fn a_short_or_unknown_midi_message_is_ignored() {
        let mut s = MidiState::default();
        apply_midi(&mut s, &[0x90]);
        apply_midi(&mut s, &[]);
        apply_midi(&mut s, &[0xf8, 0, 0]);
        assert_eq!(s.last_note, 0.0);
    }
}
