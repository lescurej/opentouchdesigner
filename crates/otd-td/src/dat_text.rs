//! TouchDesigner `.text` sidecar bodies (binary header + script).

/// Decode a TD DAT `.text` sidecar into the script/source string.
pub fn decode_td_dat_text(bytes: &[u8]) -> String {
    if bytes.len() >= 3 && bytes[0] == b'2' && bytes[1] == b'\n' {
        // TD text DAT v2: `2\n*` + 24-byte header, optional length byte, then source.
        const V2_SOURCE: usize = 27;
        let body = if bytes.len() > V2_SOURCE {
            &bytes[V2_SOURCE..]
        } else {
            &[]
        };
        String::from_utf8_lossy(body)
            .trim_end_matches('\0')
            .to_string()
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.trim_end_matches('\0').to_string()
    } else {
        String::from_utf8_lossy(bytes)
            .trim_end_matches('\0')
            .to_string()
    }
}

pub fn decode_td_table(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 19 || !bytes.starts_with(b"1\n*") {
        return None;
    }
    let mut i = 3;
    let _flags = read_u32(bytes, &mut i)?;
    let rows = read_u32(bytes, &mut i)? as usize;
    let cols = read_u32(bytes, &mut i)? as usize;
    let _ = read_u32(bytes, &mut i)?;
    if rows == 0 || cols == 0 || rows > 1_000_000 || cols > 10_000 {
        return None;
    }
    let mut grid = Vec::with_capacity(rows);
    for _ in 0..rows {
        let mut row = Vec::with_capacity(cols);
        for _ in 0..cols {
            let _kind = read_u32(bytes, &mut i)?;
            let len = read_u32(bytes, &mut i)? as usize;
            if i + len > bytes.len() {
                return None;
            }
            row.push(String::from_utf8_lossy(&bytes[i..i + len]).into_owned());
            i += len;
        }
        grid.push(row.join("\t"));
    }
    Some(grid.join("\n"))
}

fn read_u32(bytes: &[u8], i: &mut usize) -> Option<u32> {
    let end = i.checked_add(4)?;
    let slice = bytes.get(*i..end)?;
    *i = end;
    Some(u32::from_be_bytes(slice.try_into().ok()?))
}

#[cfg(test)]
#[path = "tests/dat_text__tests.rs"]
mod tests;
