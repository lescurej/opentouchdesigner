use super::material::{camera, light, material_of};
use super::types::{DrawItem, SceneDescription};
use crate::math::{self};
use crate::scene::{self, Scene};
use otd_core::{EvalContext, Graph, Node};

pub fn describe(
    graph: &Graph,
    render_node: &Node,
    ctx: &EvalContext,
    scene: &dyn Scene,
    aspect: f32,
) -> SceneDescription {
    let geometry_root = scene::s(render_node, ctx, "geometry");
    let items = collect_items(graph, geometry_root.trim(), ctx, scene);

    let camera_path = scene::s(render_node, ctx, "camera");
    let (view, camera_pos, projection) = camera(graph, camera_path.trim(), ctx, aspect);

    let (light_dir, light_color) = light(graph, scene::s(render_node, ctx, "light").trim(), ctx);

    SceneDescription {
        items,
        view_proj: math::mul(projection, view),
        camera_pos,
        // The view matrix's basis rows are the camera's axes in world space;
        // it is column-major, so they read down the columns.
        camera_right: [view[0][0], view[1][0], view[2][0]],
        camera_up: [view[0][1], view[1][1], view[2][1]],
        light_dir,
        light_color,
        background: scene::v4(render_node, ctx, "background"),
        ambient: scene::f(render_node, ctx, "ambient"),
        depth: scene::s(render_node, ctx, "output") == "depth",
        depth_near: scene::f(render_node, ctx, "depthnear"),
        depth_far: scene::f(render_node, ctx, "depthfar"),
        cull: match scene::menu(render_node, ctx, "cull") {
            1 => Some(wgpu::Face::Front),
            2 => None,
            _ => Some(wgpu::Face::Back),
        },
        wireframe: scene::b(render_node, ctx, "wireframe"),
    }
}

/// Every Geometry component under `root` — or the whole project when the
/// Render TOP names nothing, which is the useful default while patching.
pub(crate) fn collect_items(
    graph: &Graph,
    root: &str,
    ctx: &EvalContext,
    scene: &dyn Scene,
) -> Vec<DrawItem> {
    let start = if root.is_empty() {
        Some(graph.root())
    } else {
        graph.find(root)
    };
    let Some(start) = start else {
        return Vec::new();
    };

    let mut geometries = Vec::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        let Some(node) = graph.get(id) else { continue };
        if node.op_type == scene::GEOMETRY || node.op_type == "geotextCOMP" {
            geometries.push(id);
        }
        stack.extend(node.children.iter().copied());
    }
    // Stable order, so a two-object scene does not flicker between frames.
    geometries.sort_by_key(|id| graph.path(*id));

    geometries
        .into_iter()
        .filter_map(|id| {
            let node = graph.get(id)?;
            let geotext = node.op_type == "geotextCOMP";
            let sop_path = if geotext {
                graph.path(id)
            } else {
                let raw = scene::s(node, ctx, "sop");
                if raw.trim().is_empty() {
                    graph.path(id)
                } else if let Some(sop) = scene::presented_sop(graph, id) {
                    graph.path(sop)
                } else {
                    raw
                }
            };
            let geometry = scene.geometry_arc(sop_path.trim())?;
            if geometry.is_empty() {
                return None;
            }
            let surface = material_of(graph, &scene::s(node, ctx, "material"), ctx);
            let geometry = if surface.shading == scene::Shading::PointSprite {
                std::sync::Arc::new(billboards(&geometry))
            } else {
                geometry
            };
            let translate = if geotext {
                [
                    scene::f(node, ctx, "tx"),
                    scene::f(node, ctx, "ty"),
                    scene::f(node, ctx, "tz"),
                ]
            } else {
                scene::xform_translate(node, ctx)
            };
            let rotate = if geotext {
                [
                    scene::f(node, ctx, "rx"),
                    scene::f(node, ctx, "ry"),
                    scene::f(node, ctx, "rz"),
                ]
            } else {
                scene::xform_rotate(node, ctx)
            };
            let scale = if geotext {
                [1.0, 1.0, 1.0]
            } else {
                scene::xform_scale(node, ctx)
            };
            let local = {
                let look = scene::s(node, ctx, "lookat");
                if look.trim().is_empty() {
                    math::trs(translate, rotate, scale)
                } else if let Some(tid) = graph
                    .find(look.trim())
                    .or_else(|| node.parent.and_then(|p| graph.find_from(p, look.trim())))
                {
                    let target = scene::xform_translate(graph.node(tid), ctx);
                    let view = math::look_at(translate, target, [0.0, 1.0, 0.0]);
                    math::mul(invert_view(view), math::scaling(scale))
                } else {
                    math::trs(translate, rotate, scale)
                }
            };
            Some(DrawItem {
                geometry,
                model: world_model(graph, id, ctx, local),
                instances: scene::instances(node, ctx, scene),
                base_color: surface.base_color,
                material: surface.material,
                color_map: surface.color_map,
                shading: surface.shading,
                wireframe: surface.wireframe,
            })
        })
        .collect()
}

pub fn preview_geometry(
    graph: &Graph,
    root: &str,
    ctx: &EvalContext,
    scene: &dyn Scene,
) -> otd_sop::Geometry {
    let items = collect_items(graph, root, ctx, scene);
    let mut points = Vec::new();
    let mut indices = Vec::new();
    let mut topology = otd_sop::Topology::Triangles;
    let mut saw = false;
    for item in items {
        let instances = if item.instances.is_empty() {
            vec![scene::Instance::default()]
        } else {
            item.instances.into_iter().take(256).collect()
        };
        for inst in instances {
            let model = math::mul(
                item.model,
                math::trs(inst.translate, inst.rotate, inst.scale),
            );
            append_geometry(
                &mut points,
                &mut indices,
                &mut topology,
                &mut saw,
                &item.geometry,
                model,
            );
        }
    }
    otd_sop::Geometry {
        points,
        indices,
        topology,
        mat_path: String::new(),
    }
}

fn append_geometry(
    points: &mut Vec<otd_sop::Point>,
    indices: &mut Vec<u32>,
    topology: &mut otd_sop::Topology,
    saw: &mut bool,
    geo: &otd_sop::Geometry,
    model: math::Mat4,
) {
    if geo.points.is_empty() {
        return;
    }
    if !*saw {
        *topology = geo.topology;
        *saw = true;
    }
    let base = points.len() as u32;
    for p in &geo.points {
        let mut q = *p;
        q.position = math::transform_point(model, p.position);
        q.normal = math::transform_dir(model, p.normal);
        points.push(q);
    }
    if geo.indices.is_empty() {
        indices.extend(base..base + geo.points.len() as u32);
    } else {
        indices.extend(geo.indices.iter().map(|i| i + base));
    }
}

fn invert_view(v: math::Mat4) -> math::Mat4 {
    let mut r = math::IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = v[j][i];
        }
    }
    let t = [v[3][0], v[3][1], v[3][2]];
    r[3][0] = -(r[0][0] * t[0] + r[1][0] * t[1] + r[2][0] * t[2]);
    r[3][1] = -(r[0][1] * t[0] + r[1][1] * t[1] + r[2][1] * t[2]);
    r[3][2] = -(r[0][2] * t[0] + r[1][2] * t[1] + r[2][2] * t[2]);
    r
}

fn local_model(graph: &Graph, node: &Node, ctx: &EvalContext) -> math::Mat4 {
    let geotext = node.op_type == "geotextCOMP";
    let translate = if geotext {
        [
            scene::f(node, ctx, "tx"),
            scene::f(node, ctx, "ty"),
            scene::f(node, ctx, "tz"),
        ]
    } else {
        scene::xform_translate(node, ctx)
    };
    let rotate = if geotext {
        [
            scene::f(node, ctx, "rx"),
            scene::f(node, ctx, "ry"),
            scene::f(node, ctx, "rz"),
        ]
    } else {
        scene::xform_rotate(node, ctx)
    };
    let scale = if geotext {
        let s = scene::f(node, ctx, "scale").max(1e-4);
        [s, s, s]
    } else {
        scene::xform_scale(node, ctx)
    };
    let look = scene::s(node, ctx, "lookat");
    if look.trim().is_empty() {
        return math::trs(translate, rotate, scale);
    }
    let Some(tid) = graph
        .find(look.trim())
        .or_else(|| node.parent.and_then(|p| graph.find_from(p, look.trim())))
    else {
        return math::trs(translate, rotate, scale);
    };
    let target = scene::xform_translate(graph.node(tid), ctx);
    math::mul(
        invert_view(math::look_at(translate, target, [0.0, 1.0, 0.0])),
        math::scaling(scale),
    )
}

fn world_model(
    graph: &Graph,
    id: otd_core::NodeId,
    ctx: &EvalContext,
    local: math::Mat4,
) -> math::Mat4 {
    let mut model = local;
    let mut current = graph.get(id);
    let mut guard = 0;
    while let Some(node) = current {
        guard += 1;
        if guard > 64 {
            break;
        }
        let parent_path = scene::s(node, ctx, "parentobj");
        if !parent_path.trim().is_empty() {
            if let Some(pid) = graph.find(parent_path.trim()).or_else(|| {
                node.parent
                    .and_then(|p| graph.find_from(p, parent_path.trim()))
            }) {
                if let Some(parent) = graph.get(pid) {
                    model = math::mul(
                        world_model(graph, pid, ctx, local_model(graph, parent, ctx)),
                        model,
                    );
                    return model;
                }
            }
        }
        let Some(pid) = node.parent else { break };
        let Some(parent) = graph.get(pid) else { break };
        if parent.family == otd_core::Family::Comp && pid != graph.root() {
            model = math::mul(local_model(graph, parent, ctx), model);
        }
        current = Some(parent);
    }
    model
}

/// One quad per point, ready for the vertex shader to face at the camera.
///
/// Expanded on the CPU rather than in a geometry shader, which WebGPU does not
/// have, and rather than by instancing, which is already spoken for by the
/// Geometry COMP. The corner is carried in `uv` as 0..1 — which is also
/// exactly what a sprite texture wants, so it costs no extra attribute.
pub(crate) fn billboards(geometry: &otd_sop::Geometry) -> otd_sop::Geometry {
    let mut points = Vec::with_capacity(geometry.points.len() * 4);
    let mut indices = Vec::with_capacity(geometry.points.len() * 6);
    for p in &geometry.points {
        let base = points.len() as u32;
        for uv in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            points.push(otd_sop::Point { uv, ..*p });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    otd_sop::Geometry {
        points,
        indices,
        topology: otd_sop::Topology::Triangles,
        mat_path: geometry.mat_path.clone(),
    }
}

/// The three edges of every triangle, as index pairs for a line list.
///
/// Deduplicated, so a closed mesh does not draw each shared edge twice — at a
/// few thousand triangles that is half the work for an identical picture.
pub fn triangle_edges(geometry: &otd_sop::Geometry) -> Vec<u32> {
    let source: Vec<u32> = if geometry.indices.is_empty() {
        (0..geometry.num_points() as u32).collect()
    } else {
        geometry.indices.clone()
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(source.len() * 2);
    for tri in source.chunks(3) {
        if tri.len() < 3 {
            continue;
        }
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            if seen.insert(key) {
                out.extend([a, b]);
            }
        }
    }
    out
}
