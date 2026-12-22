use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::DatData;

use super::{DatCtx, DatSpec, spec as dat_spec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "sop" => Param::str("").with_label("SOP").as_path_ref(),
    }
}

pub(crate) fn cook(c: &mut DatCtx) -> DatData {
    let Some(points) = c.foreign(0) else {
        return DatData::table(Vec::new());
    };
    let stride = points.point_stride();
    let otd_core::Crossing::Points { data, .. } = points else {
        return DatData::table(Vec::new());
    };
    if stride == 0 {
        return DatData::table(Vec::new());
    }
    let count = data.len() / stride;
    let mut rows = vec![vec![
        "P(0)".into(),
        "P(1)".into(),
        "P(2)".into(),
        "N(0)".into(),
        "N(1)".into(),
        "N(2)".into(),
    ]];
    let (p_off, _) = points.attr("P").unwrap_or((0, 3));
    let (n_off, _) = points.attr("N").unwrap_or((3, 3));
    for i in 0..count {
        let base = i * stride;
        let cell = |off: usize| format!("{}", data.get(base + off).copied().unwrap_or(0.0));
        rows.push(vec![
            cell(p_off),
            cell(p_off + 1),
            cell(p_off + 2),
            cell(n_off),
            cell(n_off + 1),
            cell(n_off + 2),
        ]);
    }
    DatData::table(rows)
}

pub const TYPE_NAME: &str = "soptoDAT";

pub fn spec() -> DatSpec {
    dat_spec(
        TYPE_NAME,
        "SOP to",
        &[],
        "Point attributes of a SOP as a table (TouchDesigner SOP to DAT).",
        params,
        cook,
    )
}
