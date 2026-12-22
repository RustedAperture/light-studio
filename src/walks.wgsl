struct WalkQueue { count:atomic<u32>, segments:array<Segment,MAX_WALKS>, paths:array<Walk> }
@group(0) @binding(18) var<storage,read_write> queue:WalkQueue;

fn enqueue()->bool{
    let slot=atomicAdd(&queue.count,1u);
    if slot>=min(MAX_WALKS,arrayLength(&queue.paths)){return false;}
    queue.segments[slot]=segment;
    queue.paths[slot]=walk;
    return true;
}

@compute @workgroup_size(GROUP_SIZE)
fn scatter_walks(@builtin(global_invocation_id) pos:vec3u){
    if pos.x>=min(atomicLoad(&queue.count),arrayLength(&queue.paths)){return;}
    queue.segments[pos.x]=propagate(queue.segments[pos.x]);
}

@compute @workgroup_size(GROUP_SIZE)
fn resume(@builtin(global_invocation_id) pos:vec3u,@builtin(local_invocation_index) lane:u32){
    if pos.x>=min(atomicLoad(&queue.count),arrayLength(&queue.paths)){return;}
    media_lane=lane;
    segment=queue.segments[pos.x];
    walk=queue.paths[pos.x];
    is_resuming=true;
    camera_pixel(walk.pixel,textureDimensions(output));
}

// The display pass overwrites every pixel after this pass consumes the hints.
@group(0) @binding(19) var hints:texture_2d<f32>;
@compute @workgroup_size(ORDER_TILE,ORDER_TILE)
fn rebalance(@builtin(global_invocation_id) pos:vec3u,@builtin(workgroup_id) group:vec3u){
    let size=textureDimensions(order_out);
    let hint=textureLoad(hints,min(pos.xy,size-1u),0).x;
    place_pixel(pos.xy,group.xy,size,min(63u,u32(round(hint*255.))));
}
