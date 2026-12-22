use std::collections::HashMap;

use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::ChopData;
use crate::ops::ChopCtx;

pub(crate) struct MidiOut {
    conn: midir::MidiOutputConnection,
    port: String,
    /// The last 7-bit value sent per channel name. MIDI is an event
    /// protocol, unlike DMX: re-sending an unchanged control every frame
    /// floods the port, so only changes go on the wire.
    sent: HashMap<String, u8>,
}

impl MidiOut {
    fn open(requested: &str) -> Result<MidiOut, String> {
        let output = midir::MidiOutput::new("OpenTouchDesigner").map_err(|e| e.to_string())?;
        let ports = output.ports();
        if ports.is_empty() {
            return Err("no MIDI output ports".into());
        }
        let port = if requested.trim().is_empty() {
            ports[0].clone()
        } else {
            ports
                .iter()
                .find(|p| {
                    output
                        .port_name(p)
                        .map(|n| n.contains(requested))
                        .unwrap_or(false)
                })
                .cloned()
                .ok_or_else(|| format!("no MIDI port matching `{requested}`"))?
        };
        let port_name = output.port_name(&port).unwrap_or_else(|_| "?".into());
        let conn = output
            .connect(&port, "otd-midi-out")
            .map_err(|e| e.to_string())?;
        Ok(MidiOut {
            conn,
            port: port_name,
            sent: HashMap::new(),
        })
    }
}

/// What a channel name means on the wire. The naming mirrors MIDI In, so a
/// patch that listens on `n36` can drive another machine's `n36` by wiring
/// the same channels back out.
pub(crate) enum MidiMapping {
    Note(u8),
    Control(u8),
}

pub(crate) fn midi_mapping(name: &str) -> Option<MidiMapping> {
    if let Some(rest) = name.strip_prefix("cc") {
        return rest
            .parse::<u8>()
            .ok()
            .filter(|n| *n < 128)
            .map(MidiMapping::Control);
    }
    if let Some(rest) = name.strip_prefix('n') {
        return rest
            .parse::<u8>()
            .ok()
            .filter(|n| *n < 128)
            .map(MidiMapping::Note);
    }
    None
}

/// The messages a slice's worth of channel values implies, given what was
/// already sent. Pure, so the wire format is testable with no port open.
pub(crate) fn midi_messages(
    channel: u8,
    values: &[(String, f32)],
    sent: &mut HashMap<String, u8>,
) -> Vec<[u8; 3]> {
    let ch = (channel.saturating_sub(1)) & 0x0f;
    let mut out = Vec::new();
    for (name, value) in values {
        let Some(mapping) = midi_mapping(name) else {
            continue;
        };
        let level = (value.clamp(0.0, 1.0) * 127.0).round() as u8;
        let previous = sent.get(name).copied();
        if previous == Some(level) {
            continue;
        }
        match mapping {
            MidiMapping::Note(note) => {
                // A note is a threshold, not a level: crossing zero is the
                // event. Velocity is the value at the moment it crossed.
                let was_on = previous.unwrap_or(0) > 0;
                let is_on = level > 0;
                match (was_on, is_on) {
                    (false, true) => out.push([0x90 | ch, note, level]),
                    (true, false) => out.push([0x80 | ch, note, 0]),
                    // Still held: a change of pressure is not a new note.
                    _ => {}
                }
            }
            MidiMapping::Control(cc) => out.push([0xb0 | ch, cc, level]),
        }
        sent.insert(name.clone(), level);
    }
    out
}

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "device".into(),
        Param::str("").with_label("Port (blank = first)"),
    );
    m.insert(
        "channel".into(),
        Param::int(1).with_label("Channel").with_range(1.0, 16.0),
    );
    m.insert("active".into(), Param::bool(true).with_label("Active"));
    m
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0).clone();
    let get = |k: &str| c.node.param(k).map(|p| p.eval(c.eval));
    let requested = get("device").map(|v| v.as_str()).unwrap_or_default();
    let channel = get("channel").map(|v| v.as_i64()).unwrap_or(1).clamp(1, 16) as u8;
    let active = get("active").map(|v| v.as_bool()).unwrap_or(true);
    let path = c.path.to_string();

    if !active || input.num_channels() == 0 {
        return input;
    }

    let needs_open = match c.io.midi_out.get(&path) {
        Some(m) => !requested.trim().is_empty() && !m.port.contains(&requested),
        None => true,
    };
    if needs_open {
        match MidiOut::open(&requested) {
            Ok(m) => {
                c.io.clear_note(&path);
                c.io.midi_out.insert(path.clone(), m);
            }
            Err(e) => {
                c.io.note(&path, e);
                c.io.midi_out.remove(&path);
            }
        }
    }

    if let Some(out) = c.io.midi_out.get_mut(&path) {
        let values: Vec<(String, f32)> = input
            .channels
            .iter()
            .map(|ch| (ch.name.clone(), ch.last()))
            .collect();
        for message in midi_messages(channel, &values, &mut out.sent) {
            if let Err(e) = out.conn.send(&message) {
                c.io.note(&path, format!("MIDI send: {e}"));
                break;
            }
        }
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_out_sends_changes_and_only_changes() {
        let mut sent = HashMap::new();

        let on = midi_messages(1, &[("n36".into(), 1.0)], &mut sent);
        assert_eq!(on, vec![[0x90, 36, 127]]);

        assert!(midi_messages(1, &[("n36".into(), 0.5)], &mut sent).is_empty());

        let off = midi_messages(1, &[("n36".into(), 0.0)], &mut sent);
        assert_eq!(off, vec![[0x80, 36, 0]]);

        let cc = midi_messages(1, &[("cc74".into(), 0.5)], &mut sent);
        assert_eq!(cc, vec![[0xb0, 74, 64]]);
        assert!(midi_messages(1, &[("cc74".into(), 0.5)], &mut sent).is_empty());

        let ten = midi_messages(10, &[("cc1".into(), 1.0), ("chan1".into(), 1.0)], &mut sent);
        assert_eq!(ten, vec![[0xb9, 1, 127]]);
    }

    #[test]
    fn midi_out_names_mirror_midi_in() {
        assert!(matches!(midi_mapping("n60"), Some(MidiMapping::Note(60))));
        assert!(matches!(
            midi_mapping("cc127"),
            Some(MidiMapping::Control(127))
        ));
        assert!(midi_mapping("cc128").is_none());
        assert!(midi_mapping("note").is_none());
        assert!(midi_mapping("velocity").is_none());
    }
}

