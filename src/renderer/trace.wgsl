enable wgpu_ray_query;
@group(0) @binding(0) var world: acceleration_structure;
@group(0) @binding(1) var<storage,read> rays: array<vec4f>;
@group(0) @binding(2) var<storage,read_write> distances: array<f32>;

@compute @workgroup_size(64)
fn trace(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    var q: ray_query;
    rayQueryInitialize(&q, world, RayDesc(0u,1u,.0001,100.,rays[2*i].xyz,rays[2*i+1].xyz));
    _ = rayQueryProceed(&q);
    let hit = rayQueryGetCommittedIntersection(&q);
    distances[i] = select(0.,hit.t,hit.kind == 1u);
}
