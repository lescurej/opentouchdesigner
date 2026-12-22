use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData};
use crate::ops::ChopCtx;

const INTERFACES: &[&str] = &[
    "serial",
    "enttecusbpro",
    "enttecusbpromk2",
    "artnet",
    "sacn",
    "kinet",
];
const ARTNET: usize = 3;
const SACN: usize = 4;

pub(crate) struct DmxOut {
    socket: UdpSocket,
    sequence: u8,
    cid: [u8; 16],
    last_send: Option<Instant>,
}

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert("active".into(), Param::bool(true).with_label("Active"));
    m.insert(
        "interface".into(),
        Param::menu("artnet", INTERFACES).with_label("Interface"),
    );
    m.insert(
        "format".into(),
        Param::menu("packetpersample", &["packetpersample", "packetperchan"])
            .with_label("Format"),
    );
    m.insert(
        "rate".into(),
        Param::float(40.0)
            .with_label("Rate")
            .with_range(1.0, 120.0),
    );
    m.insert(
        "net".into(),
        Param::int(0).with_label("Net").with_range(0.0, 127.0),
    );
    m.insert(
        "subnet".into(),
        Param::int(0)
            .with_label("Subnet")
            .with_range(0.0, 15.0),
    );
    m.insert(
        "universe".into(),
        Param::int(0)
            .with_label("Universe")
            .with_range(0.0, 15.0),
    );
    m.insert(
        "address".into(),
        Param::str("").with_label("Address (blank = broadcast / multicast)"),
    );
    m
}

pub(crate) fn port_address(net: i64, subnet: i64, universe: i64) -> u16 {
    let net = net.clamp(0, 127) as u16;
    let subnet = subnet.clamp(0, 15) as u16;
    let universe = universe.clamp(0, 15) as u16;
    (net << 8) | (subnet << 4) | universe
}

pub(crate) fn frames(
    channels: &[Channel],
    per_channel: bool,
    universe: u16,
) -> Vec<(u16, Vec<u8>)> {
    if per_channel {
        channels
            .iter()
            .enumerate()
            .filter(|(_, ch)| !ch.samples.is_empty())
            .map(|(i, ch)| {
                let mut slots = vec![0u8; crate::dmx::UNIVERSE_SIZE];
                for (sample, value) in ch.samples.iter().enumerate() {
                    if sample >= slots.len() {
                        break;
                    }
                    slots[sample] = crate::dmx::to_slot(*value);
                }
                let used = ch.samples.len().min(crate::dmx::UNIVERSE_SIZE);
                let universe = universe.saturating_add(i as u16).min(0x7FFF);
                (universe, slots[..used].to_vec())
            })
            .collect()
    } else {
        let mut slots = vec![0u8; crate::dmx::UNIVERSE_SIZE];
        for (i, ch) in channels.iter().enumerate() {
            if i >= slots.len() {
                break;
            }
            slots[i] = crate::dmx::to_slot(ch.last());
        }
        let used = channels.len().min(crate::dmx::UNIVERSE_SIZE);
        vec![(universe, slots[..used].to_vec())]
    }
}

fn due(last: Option<Instant>, rate: f64, now: Instant) -> bool {
    let Some(last) = last else {
        return true;
    };
    if rate <= 0.0 {
        return false;
    }
    now.duration_since(last).as_secs_f64() >= 1.0 / rate
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0).clone();
    let path = c.path.to_string();
    if !c.b("active") || input.num_channels() == 0 {
        c.io.dmx.remove(&path);
        c.io.clear_note(&path);
        return input;
    }

    let interface = c.menu("interface");
    let sacn = interface == SACN;
    if interface != ARTNET && !sacn {
        c.io.dmx.remove(&path);
        let name = INTERFACES.get(interface).copied().unwrap_or("interface");
        c.io.note(
            &path,
            format!("{name} is not implemented; Art-Net and sACN are"),
        );
        return input;
    }

    let universe = port_address(c.i("net"), c.i("subnet"), c.i("universe"));
    let host = c.s("address");
    let per_channel = c.menu("format") == 1;
    let rate = c.f("rate") as f64;
    let frames = frames(&input.channels, per_channel, universe);
    if frames.is_empty() {
        return input;
    }

    let target_for = |universe: u16| -> Result<SocketAddr, String> {
        if host.trim().is_empty() {
            Ok(if sacn {
                SocketAddr::from((crate::dmx::sacn_multicast(universe), crate::dmx::SACN_PORT))
            } else {
                SocketAddr::from(([255, 255, 255, 255], crate::dmx::ARTNET_PORT))
            })
        } else {
            let port = if sacn {
                crate::dmx::SACN_PORT
            } else {
                crate::dmx::ARTNET_PORT
            };
            format!("{}:{port}", host.trim())
                .parse()
                .map_err(|_| format!("bad DMX address `{host}`"))
        }
    };

    if !c.io.dmx.contains_key(&path) {
        match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))) {
            Ok(socket) => {
                let _ = socket.set_broadcast(true);
                let mut cid = [0u8; 16];
                for (i, b) in path.bytes().take(16).enumerate() {
                    cid[i] = b;
                }
                c.io.clear_note(&path);
                c.io.dmx.insert(
                    path.clone(),
                    DmxOut {
                        socket,
                        sequence: 0,
                        cid,
                        last_send: None,
                    },
                );
            }
            Err(e) => c.io.note(&path, e.to_string()),
        }
    }

    let Some(out) = c.io.dmx.get_mut(&path) else {
        return input;
    };
    if !due(out.last_send, rate, Instant::now()) {
        return input;
    }

    let mut sent = false;
    for (universe, slots) in &frames {
        let target = match target_for(*universe) {
            Ok(target) => target,
            Err(e) => {
                c.io.note(&path, e);
                return input;
            }
        };
        out.sequence = out.sequence.wrapping_add(1);
        let cid = out.cid;
        let sequence = out.sequence;
        let packet = if sacn {
            crate::dmx::sacn_packet(*universe, sequence, "OpenTouchDesigner", &cid, slots)
        } else {
            crate::dmx::artnet_packet(*universe, sequence, slots)
        };
        if let Err(e) = out.socket.send_to(&packet, target) {
            c.io.note(&path, format!("DMX send: {e}"));
            return input;
        }
        sent = true;
    }
    if sent {
        out.last_send = Some(Instant::now());
        c.io.clear_note(&path);
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(name: &str, samples: &[f32]) -> Channel {
        Channel::new(name, samples.to_vec())
    }

    #[test]
    fn packet_per_sample_uses_the_last_sample_of_each_channel() {
        let channels = vec![
            channel("a", &[1.0, 255.0]),
            channel("b", &[128.0]),
        ];
        let frames = frames(&channels, false, 2);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].0, 2);
        assert_eq!(frames[0].1[..2], [255, 128]);
    }

    #[test]
    fn packet_per_channel_is_one_universe_per_channel() {
        let channels = vec![
            channel("u0", &[255.0, 0.0, 10.0]),
            channel("u1", &[1.0, 2.0]),
        ];
        let frames = frames(&channels, true, 4);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].0, 4);
        assert_eq!(frames[0].1[..3], [255, 0, 10]);
        assert_eq!(frames[1].0, 5);
        assert_eq!(frames[1].1[..2], [1, 2]);
    }

    #[test]
    fn net_subnet_and_universe_form_the_port_address() {
        assert_eq!(port_address(0, 0, 2), 2);
        assert_eq!(port_address(0, 1, 0), 16);
        assert_eq!(port_address(1, 0, 2), 258);
        assert_eq!(port_address(200, -1, 40), (127 << 8) | (0 << 4) | 15);
    }
}
