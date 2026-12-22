use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use otd_core::indexmap::IndexMap;
use otd_core::stop_io;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};
use crate::ops::ChopCtx;



pub(crate) struct DmxIn {
    slots: Arc<Mutex<[u8; crate::dmx::UNIVERSE_SIZE]>>,
    stop: Arc<AtomicBool>,
    _thread: Option<JoinHandle<()>>,
    key: String,
}

impl Drop for DmxIn {
    fn drop(&mut self) {
        stop_io(&self.stop, &mut self._thread);
    }
}

fn dmx_listener_key(sacn: bool, universe: u16, local: &str) -> String {
    format!("{sacn}\0{universe}\0{}", local.trim())
}

fn bind_dmx_socket(port: u16, local: &str) -> Result<UdpSocket, String> {
    let addr = if local.trim().is_empty() {
        SocketAddr::from(([0, 0, 0, 0], port))
    } else {
        format!("{}:{port}", local.trim())
            .parse()
            .map_err(|_| format!("bad local address `{local}:{port}`"))?
    };
    let socket = UdpSocket::bind(addr).map_err(|e| format!("DMX bind {addr}: {e}"))?;
    socket
        .set_read_timeout(Some(std::time::Duration::from_millis(200)))
        .map_err(|e| e.to_string())?;
    Ok(socket)
}

impl DmxIn {
    fn open(sacn: bool, universe: u16, local: &str) -> Result<DmxIn, String> {
        let port = if sacn {
            crate::dmx::SACN_PORT
        } else {
            crate::dmx::ARTNET_PORT
        };
        let socket = bind_dmx_socket(port, local)?;
        if sacn {
            let group = crate::dmx::sacn_multicast(universe);
            let iface = if local.trim().is_empty() {
                Ipv4Addr::UNSPECIFIED
            } else {
                local
                    .trim()
                    .parse()
                    .map_err(|_| format!("bad local address `{local}`"))?
            };
            socket
                .join_multicast_v4(&group, &iface)
                .map_err(|e| format!("DMX multicast join {group}: {e}"))?;
        }

        let slots: Arc<Mutex<[u8; crate::dmx::UNIVERSE_SIZE]>> =
            Arc::new(Mutex::new([0u8; crate::dmx::UNIVERSE_SIZE]));
        let sink = slots.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let key = dmx_listener_key(sacn, universe, local);
        let watch = universe;

        let thread = std::thread::Builder::new()
            .name(format!("otd-dmx-in-{port}"))
            .spawn(move || {
                let mut buf = [0u8; 1200];
                while !stop_flag.load(Ordering::Relaxed) {
                    let Ok((len, _)) = socket.recv_from(&mut buf) else {
                        continue;
                    };
                    let slice = &buf[..len];
                    let parsed = if sacn {
                        crate::dmx::parse_sacn_dmx(slice)
                    } else {
                        crate::dmx::parse_artnet_dmx(slice)
                    };
                    let Some((u, data)) = parsed else {
                        continue;
                    };
                    if u != watch {
                        continue;
                    }
                    let Ok(mut slots) = sink.lock() else {
                        break;
                    };
                    let n = data.len().min(slots.len());
                    slots[..n].copy_from_slice(&data[..n]);
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(DmxIn {
            slots,
            stop,
            _thread: Some(thread),
            key,
        })
    }
}

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "protocol".into(),
        Param::menu("artnet", &["artnet", "sacn"]).with_label("Protocol"),
    );
    m.insert(
        "address".into(),
        Param::str("").with_label("Local Address (blank = all interfaces)"),
    );
    m.insert(
        "universe".into(),
        Param::int(0)
            .with_label("Universe")
            .with_range(0.0, 32767.0),
    );
    m.insert(
        "start".into(),
        Param::int(1)
            .with_label("Start Channel")
            .with_range(1.0, 512.0),
    );
    m.insert(
        "channels".into(),
        Param::int(64).with_label("Channels").with_range(1.0, 512.0),
    );
    m.insert("active".into(), Param::bool(true).with_label("Active"));
    m
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let rate = c.rate();
    let n = slice_len(rate, c.time);
    let path = c.path.to_string();

    if !c.b("active") {
        c.io.dmx_in.remove(&path);
        return ChopData::new(vec![Channel::constant("chan1", 0.0, n)], rate, true);
    }

    let sacn = c.menu("protocol") == 1;
    let universe = c.i("universe").clamp(0, 32767) as u16;
    let start = c.i("start").clamp(1, 512) as usize;
    let count = c.i("channels").clamp(1, 512) as usize;
    let local = c.s("address");
    let key = dmx_listener_key(sacn, universe, &local);

    let needs_open = c.io.dmx_in.get(&path).map(|d| d.key != key).unwrap_or(true);
    if needs_open {
        c.io.dmx_in.remove(&path);
        match DmxIn::open(sacn, universe, &local) {
            Ok(d) => {
                c.io.clear_note(&path);
                c.io.dmx_in.insert(path.clone(), d);
            }
            Err(e) => c.io.note(&path, e),
        }
    }

    let mut channels = Vec::with_capacity(count);
    if let Some(dmx) = c.io.dmx_in.get(&path) {
        if let Ok(slots) = dmx.slots.lock() {
            for i in 0..count {
                let slot = start - 1 + i;
                let value = if slot < slots.len() {
                    crate::dmx::from_slot(slots[slot])
                } else {
                    0.0
                };
                channels.push(Channel::constant(format!("chan{}", i + 1), value, n));
            }
        }
    }
    if channels.is_empty() {
        channels.push(Channel::constant("chan1", 0.0, n));
    }
    ChopData::new(channels, rate, true)
}
