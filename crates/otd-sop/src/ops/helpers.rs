use otd_core::Param;
use otd_core::indexmap::IndexMap;

macro_rules! params {
    ($($key:expr => $param:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut m: IndexMap<String, Param> = IndexMap::new();
        $( m.insert($key.into(), $param); )*
        m
    }};
}

pub(crate) fn params_missing() -> IndexMap<String, Param> {
    otd_core::missing::missing_params()
}

pub(crate) fn no_params() -> IndexMap<String, Param> {
    params! {}
}

use crate::Geometry;

use super::SopCtx;

pub(crate) fn load_geometry_path(path: &std::path::Path) -> Geometry {
    if path.as_os_str().is_empty() || !path.is_file() {
        return Geometry::default();
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "obj" => crate::obj::load(path, "").unwrap_or_default(),
        "tog" | "data" => crate::btog::load(path).unwrap_or_default(),
        _ => {
            if let Ok(bytes) = std::fs::read(path) {
                if crate::btog::is_btog(&bytes) {
                    return crate::btog::parse(&bytes).unwrap_or_default();
                }
            }
            Geometry::default()
        }
    }
}

pub(crate) fn pick_f(c: &super::SopCtx, td: &str, otd: &str, default: f32) -> f32 {
    let td_v = c.f(td);
    if (td_v - default).abs() > 1e-8 {
        td_v
    } else {
        c.f(otd)
    }
}

pub(crate) fn sop_center(c: &super::SopCtx) -> [f32; 3] {
    if c.node.params.contains_key("tx")
        && (c.f("tx") != 0.0 || c.f("ty") != 0.0 || c.f("tz") != 0.0)
    {
        [c.f("tx"), c.f("ty"), c.f("tz")]
    } else {
        c.v3("center")
    }
}

pub(crate) fn normalise(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-8 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

pub(crate) fn try_locked_sidecar_geometry(c: &SopCtx) -> Option<Geometry> {
    if !c.node.flags.lock {
        return None;
    }
    let path = c.resolve_data_sidecar();
    let geo = cached_geometry_path(&path);
    if geo.is_empty() { None } else { Some(geo) }
}

pub(crate) fn cached_geometry_path(path: &std::path::Path) -> Geometry {
    cached_geometry_arc(path).as_ref().clone()
}

type GeometryFileCache = std::sync::Mutex<
    std::collections::HashMap<
        std::path::PathBuf,
        (std::time::SystemTime, std::sync::Arc<Geometry>),
    >,
>;

pub fn cached_geometry_arc(path: &std::path::Path) -> std::sync::Arc<Geometry> {
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;
    static CACHE: OnceLock<GeometryFileCache> = OnceLock::new();
    let stamp = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((seen, geo)) = guard.get(path) {
            if *seen == stamp {
                return geo.clone();
            }
        }
    }
    let geo = std::sync::Arc::new(load_geometry_path(path));
    if let Ok(mut guard) = cache.lock() {
        guard.insert(path.to_path_buf(), (stamp, geo.clone()));
    }
    geo
}
