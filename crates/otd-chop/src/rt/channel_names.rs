use std::sync::Mutex;

use crate::data::{Channel, ChopData};

#[derive(Default)]
pub struct ChannelNames(Mutex<Vec<String>>);

impl ChannelNames {
    pub fn record(&self, data: &ChopData) {
        let Ok(mut names) = self.0.lock() else {
            return;
        };
        if !names.iter().eq(data.channels.iter().map(|c| &c.name)) {
            *names = data.names();
        }
    }

    pub fn count(&self) -> usize {
        self.0.lock().map(|names| names.len()).unwrap_or(0)
    }

    pub fn apply(&self, channels: &mut [Channel]) {
        let Ok(names) = self.0.lock() else {
            return;
        };
        for (channel, name) in channels.iter_mut().zip(names.iter()) {
            if channel.name != *name {
                channel.name.clone_from(name);
            }
        }
    }
}
