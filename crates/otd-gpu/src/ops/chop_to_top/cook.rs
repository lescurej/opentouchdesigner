use otd_core::{ChannelView, EvalContext, Node};

pub(crate) enum ChopPicture {
    Empty,
    Texels {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    },
}

pub(crate) fn picture(
    node: &Node,
    eval: &EvalContext,
    channels: Option<ChannelView<'_>>,
) -> ChopPicture {
    let Some((_, samples, _)) = channels else {
        return ChopPicture::Empty;
    };
    let rgba = node
        .param("layout")
        .map(|p| p.eval(eval).as_str() == "rgba")
        .unwrap_or(false);
    let width = samples.iter().map(|s| s.len()).max().unwrap_or(0).max(1) as u32;
    let per_row = if rgba { 4 } else { 1 };
    let rows = samples.len().div_ceil(per_row).max(1);
    let mut texels = vec![0.0f32; rows * width as usize * 4];
    for (ci, chan) in samples.iter().enumerate() {
        let (row, comp) = if rgba {
            (ci / 4, ci % 4)
        } else {
            (ci, usize::MAX)
        };
        if row >= rows {
            break;
        }
        for x in 0..width as usize {
            let v = chan
                .get(x)
                .copied()
                .or_else(|| chan.last().copied())
                .unwrap_or(0.0);
            let base = (row * width as usize + x) * 4;
            if comp == usize::MAX {
                texels[base] = v;
                texels[base + 1] = v;
                texels[base + 2] = v;
                texels[base + 3] = 1.0;
            } else {
                texels[base + comp] = v;
            }
        }
    }
    let halves: Vec<u16> = texels.iter().copied().map(crate::f32_to_f16).collect();
    ChopPicture::Texels {
        width,
        height: rows as u32,
        bytes: bytemuck::cast_slice(&halves).to_vec(),
    }
}
