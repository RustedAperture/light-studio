// A bit covers a contiguous range of shapes. Visit ranges in scene order
// so repeated crossings cannot change tie breaks or alpha sampling.
fn scene_shapes(){
    let count=u32(cfg.count);
    let span=(count+127u)/128u;
    var bits=vec4u(0u);
    var query:ray_query;
    // Rays starting inside a bound may exit beyond the closest surface.
    rayQueryInitialize(&query,world,RayDesc(0u,2u,0.,1e30,o,d));
    while rayQueryProceed(&query){
        let shape=rayQueryGetCandidateIntersection(&query).primitive_index/12u;
        let group=shape/span;
        bits[group/32u]|=1u<<(group%32u);
    }
    for(var word=0u;word<4u;word++){
        var mask=bits[word];
        while mask!=0u{
            let first=(32u*word+firstTrailingBit(mask))*span;
            for(var i=first;i<min(count,first+span);i++){test_shape(i);}
            mask&=mask-1u;
        }
    }
}
