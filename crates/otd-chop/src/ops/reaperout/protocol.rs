//! ReaStream UDP audio (`MRSR` packets) for the Reaper ReaStream plugin.

use std::net::{SocketAddr, UdpSocket};

pub const DEFAULT_PORT: u16 = 58710;
/// Largest audio payload per packet (bytes).
pub const MAX_AUDIO_BYTES: usize = 1200;

const MAGIC: &[u8; 4] = b"MRSR";
const HEADER_BYTES: usize = 4 + 4 + 32 + 1 + 4 + 2;
pub const MAX_CHANNELS: usize = 64;

/// `host:58710`, with `localhost` and an empty field meaning this machine.
pub fn target(host: &str) -> Result<SocketAddr, String> {
    let host = host.trim();
    let host = if host.eq_ignore_ascii_case("localhost") || host.is_empty() {
        "127.0.0.1"
    } else {
        host
    };
    format!("{host}:{DEFAULT_PORT}")
        .parse()
        .map_err(|_| format!("bad ReaStream address `{host}`"))
}

fn identifier_pad(identifier: &str) -> Result<[u8; 32], String> {
    if identifier.len() >= 32 {
        return Err("identifier must be shorter than 32 characters".into());
    }
    let mut id_pad = [0u8; 32];
    id_pad[..identifier.len()].copy_from_slice(identifier.as_bytes());
    Ok(id_pad)
}

fn frames_per_packet(nch: usize) -> Result<usize, String> {
    if nch > MAX_CHANNELS {
        return Err(format!(
            "ReaStream supports at most {MAX_CHANNELS} channels (got {nch})"
        ));
    }
    match MAX_AUDIO_BYTES / (nch.max(1) * 4) {
        0 => Err("too many channels for one ReaStream block".into()),
        n => Ok(n),
    }
}

fn write_packet(
    buf: &mut Vec<u8>,
    id_pad: &[u8; 32],
    sample_rate: u32,
    channels: &[&[f32]],
    offset: usize,
    chunk: usize,
) {
    let sblocklen = chunk * channels.len() * 4;
    buf.clear();
    buf.extend_from_slice(MAGIC);
    buf.extend_from_slice(&((HEADER_BYTES + sblocklen) as u32).to_le_bytes());
    buf.extend_from_slice(id_pad);
    buf.push(channels.len() as u8);
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sblocklen as u16).to_le_bytes());
    for ch in channels {
        for sample in &ch[offset..offset + chunk] {
            buf.extend_from_slice(&sample.to_le_bytes());
        }
    }
}

/// A non-blocking ReaStream socket for a caller that already runs at the
/// sample clock: every block goes out as soon as it is rendered, so the
/// stream is paced by whoever renders it and never by a second timer.
pub struct ReaStreamLink {
    socket: UdpSocket,
    target: SocketAddr,
    id_pad: [u8; 32],
    sample_rate: u32,
}

impl ReaStreamLink {
    pub fn open(host: &str, identifier: &str, sample_rate: u32) -> Result<Self, String> {
        let target = target(host)?;
        let id_pad = identifier_pad(identifier)?;
        let socket = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
            .map_err(|e| format!("ReaStream bind: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("ReaStream socket: {e}"))?;
        Ok(Self {
            socket,
            target,
            id_pad,
            sample_rate: sample_rate.max(1),
        })
    }

    /// Sends one block; `packet` is reused between calls. False when the
    /// network refused a packet, which is a dropped block, not a stall.
    pub fn send(&self, channels: &[&[f32]], packet: &mut Vec<u8>) -> bool {
        let Ok(per_packet) = frames_per_packet(channels.len()) else {
            return false;
        };
        let n = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut offset = 0usize;
        let mut sent = true;
        while offset < n {
            let chunk = (n - offset).min(per_packet);
            write_packet(
                packet,
                &self.id_pad,
                self.sample_rate,
                channels,
                offset,
                chunk,
            );
            sent &= self.socket.send_to(packet, self.target).is_ok();
            offset += chunk;
        }
        sent
    }
}

#[cfg(test)]
#[path = "../../tests/reastream__tests.rs"]
mod tests;
