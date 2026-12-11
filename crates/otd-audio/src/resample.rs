pub struct LinearResampler {
    step: f64,
    pos: f64,
    prev: Vec<f32>,
}

impl LinearResampler {
    pub fn new(from_rate: f64, to_rate: f64, channels: usize) -> Self {
        Self {
            step: from_rate / to_rate,
            pos: 0.0,
            prev: vec![0.0; channels.max(1)],
        }
    }

    pub fn max_output_frames(&self, input_frames: usize) -> usize {
        (input_frames as f64 / self.step).ceil() as usize + 1
    }

    pub fn process(&mut self, block: &[f32], out: &mut Vec<f32>) {
        let channels = self.prev.len();
        let frames = block.len() / channels;
        if frames == 0 {
            return;
        }
        while self.pos < frames as f64 - 1.0 {
            let before = self.pos.floor();
            let blend = (self.pos - before) as f32;
            let next = (before + 1.0) as usize * channels;
            for c in 0..channels {
                let a = match next.checked_sub(channels) {
                    Some(at) => block[at + c],
                    None => self.prev[c],
                };
                out.push(a + (block[next + c] - a) * blend);
            }
            self.pos += self.step;
        }
        self.pos -= frames as f64;
        self.prev
            .copy_from_slice(&block[(frames - 1) * channels..frames * channels]);
    }
}
