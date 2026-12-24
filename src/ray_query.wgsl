enable wgpu_ray_query;
@group(0) @binding(6) var world:acceleration_structure;
@group(0) @binding(7) var<storage,read> indices:array<u32>;

// Keep closest-hit queries for strict distance tests at the light endpoint.
fn primary_figures(origin:vec3f,dir:vec3f,_is_any_hit:bool){
    if cfg.figure_count==0. || hit.t<=.0001 {return;}
    var query:ray_query;
    rayQueryInitialize(&query,world,RayDesc(0u,1u,.0001,hit.t,origin,dir));
    // Figure geometry is opaque to traversal. Glass is shaded after the closest hit.
    _ = rayQueryProceed(&query);
    let result=rayQueryGetCommittedIntersection(&query);
    if result.kind==1u {
        let figure=cfg.figures[result.instance_index];
        let i=u32(figure.root)+indices[3u*(result.instance_custom_data+result.primitive_index)];
        object_id=figure_id(result.instance_index);
        shade_triangle(i,figure,result.t,result.barycentrics.x,result.barycentrics.y);
    }
}
