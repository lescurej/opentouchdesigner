use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::DatData;

use super::{spec as dat_spec, DatCtx, DatSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        // The table's contents live in the project file, so a cue list is
        // versioned with the patch that uses it.
        "text" => Param::str("name\tvalue\n").with_label("Contents"),
        "delimiter" => Param::menu("tab", &["tab", "comma"]).with_label("Delimiter"),
        "rows" => Param::int(0).with_label("Rows"),
        "cols" => Param::int(0).with_label("Columns"),
    }
}

fn delimiter_of(c: &DatCtx) -> char {
    if c.menu("delimiter") == 1 {
        ','
    } else {
        '\t'
    }
}

pub(crate) fn cook(c: &mut DatCtx) -> DatData {
    let mut data = DatData::from_delimited(&c.s("text"), delimiter_of(c));
    let rows = c.i("rows").max(0) as usize;
    let cols = c.i("cols").max(0) as usize;
    if rows > 0 {
        data.rows.truncate(rows);
        while data.rows.len() < rows {
            data.rows.push(Vec::new());
        }
    }
    if cols > 0 {
        for row in &mut data.rows {
            row.truncate(cols);
            while row.len() < cols {
                row.push(String::new());
            }
        }
    }
    data
}

// --------------------------------------------------------------- select
pub const TYPE_NAME: &str = "tableDAT";

pub fn spec() -> DatSpec {
    dat_spec(
        TYPE_NAME,
        "Table",
        &[],
        "A table of text, stored in the project file.",
        params,
        cook,
    )
}
