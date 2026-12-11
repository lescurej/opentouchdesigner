use std::sync::Arc;

use otd_audio::TapReader;
use otd_core::NodeId;

use crate::data::{Channel, ChopData};

use super::channel_names::ChannelNames;

pub struct NodeTap {
    pub id: NodeId,
    pub channels: usize,
    pub names: Arc<ChannelNames>,
    pub reader: TapReader,
}

impl NodeTap {
    pub fn drain(&mut self, scratch: &mut Vec<f32>, sample_rate: f64) -> Option<ChopData> {
        scratch.clear();
        if self.reader.drain_into(scratch) == 0 {
            return None;
        }
        let ch = self.channels.max(1);
        let frames = scratch.len() / ch;
        let mut channels: Vec<Channel> = (0..ch)
            .map(|c| {
                let samples = (0..frames).map(|fi| scratch[fi * ch + c]).collect();
                Channel::new(format!("chan{}", c + 1), samples)
            })
            .collect();
        self.names.apply(&mut channels);
        Some(ChopData::new(channels, sample_rate, true))
    }
}
