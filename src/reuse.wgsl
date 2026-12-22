@group(0) @binding(14) var old_paths:texture_2d<u32>;
@group(0) @binding(15) var new_paths:texture_storage_2d<rg32uint,write>;
struct PathReservoir {key:u32,score:f32,total:f32}
fn path_hash(value:u32)->u32{
    var x=(value^(value>>16u))*0x7feb352du;
    x=(x^(x>>15u))*0x846ca68bu;
    return x^(x>>16u);
}

// GRIS random replay shifts the seed, with unit Jacobian. A dark path
// needs positive support because its neighbour may see a light instead.
fn update_path(r:ptr<function,PathReservoir>,key:u32,value:vec3f,weight:f32,u:f32){
    let luminance=max(0.,dot(value,vec3f(.2126,.7152,.0722)));
    let score=1.+0.5*(luminance/(1.+luminance));
    let mass=score*weight;
    (*r).total+=mass;
    if u*(*r).total<mass{
        (*r).key=key;
        (*r).score=score;
    }
}
