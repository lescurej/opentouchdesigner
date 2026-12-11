use super::*;

fn receive(socket: &UdpSocket) -> Vec<u8> {
    let mut buf = [0u8; 2048];
    let n = socket.recv(&mut buf).unwrap();
    buf[..n].to_vec()
}

fn link_to(receiver: &UdpSocket, identifier: &str, sample_rate: u32) -> ReaStreamLink {
    let mut link = ReaStreamLink::open("127.0.0.1", identifier, sample_rate).unwrap();
    link.target = receiver.local_addr().unwrap();
    link
}

fn receiver() -> UdpSocket {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    socket
}

#[test]
fn stereo_packet_matches_libreastream_layout() {
    let ch0 = [0.42_f32, -0.95, -1.0];
    let ch1 = [0.11_f32, 0.0, -0.5];
    let receiver = receiver();
    assert!(link_to(&receiver, "test", 44100).send(&[&ch0, &ch1], &mut Vec::new()));
    let p = receive(&receiver);
    assert_eq!(&p[0..4], MAGIC);
    let packet_size = u32::from_le_bytes(p[4..8].try_into().unwrap());
    assert_eq!(packet_size as usize, p.len());
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(b"test");
    assert_eq!(&p[8..40], &id);
    assert_eq!(p[40], 2);
    assert_eq!(u32::from_le_bytes(p[41..45].try_into().unwrap()), 44100);
    let sblocklen = u16::from_le_bytes(p[45..47].try_into().unwrap());
    assert_eq!(sblocklen as usize, 24);
    let mut floats = Vec::new();
    for chunk in p[47..].chunks_exact(4) {
        floats.push(f32::from_le_bytes(chunk.try_into().unwrap()));
    }
    assert_eq!(floats, vec![0.42, -0.95, -1.0, 0.11, 0.0, -0.5]);
}

#[test]
fn large_blocks_split_across_packets() {
    let ch = vec![0.0_f32; 400];
    let receiver = receiver();
    assert!(link_to(&receiver, "default", 48000).send(&[&ch], &mut Vec::new()));
    let mut frames = 0;
    while frames < ch.len() {
        let p = receive(&receiver);
        let sblocklen = u16::from_le_bytes(p[45..47].try_into().unwrap()) as usize;
        assert!(sblocklen <= MAX_AUDIO_BYTES);
        frames += sblocklen / 4;
    }
    assert_eq!(frames, ch.len());
}

#[test]
fn an_identifier_too_long_for_the_header_is_refused() {
    assert!(ReaStreamLink::open("127.0.0.1", &"x".repeat(32), 48000).is_err());
}
