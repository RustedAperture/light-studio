@group(0) @binding(0) var<storage,read> source:array<vec4f>;
@group(0) @binding(1) var guides:texture_2d_array<u32>;
@group(0) @binding(2) var<storage,read_write> result:array<vec4f>;

fn normal(bits:u32)->vec3f{
    let p=unpack2x16snorm(bits);
    let z=1.-abs(p.x)-abs(p.y);
    return normalize(vec3f(p+select(vec2f(1.),vec2f(-1.),p>=vec2f(0.))*max(-z,0.),z));
}

fn tolerance(pixel:vec2u,center:vec4f)->f32{
    let m2=bitcast<f32>(textureLoad(guides,pixel,2,0).x);
    let sigma=sqrt(m2/max(1.,center.a*(center.a-1.)));
    return select(.4+.5*length(center.rgb),.025+4.*sigma+.08*length(center.rgb),center.a>1.);
}

@compute @workgroup_size(8,8)
fn filter_image(@builtin(global_invocation_id) pos:vec3u){
    let size=textureDimensions(guides);
    if any(pos.xy>=size){return;}
    let index=pos.y*size.x+pos.x;
    let center=source[index];
    let hit=textureLoad(guides,pos.xy,0,0).xy;
    let surface=textureLoad(guides,pos.xy,1,0).xy;
    let properties=unpack2x16float(surface.y);
    let depth=bitcast<f32>(hit.y);
    let threshold=tolerance(pos.xy,center);
    // Symmetric exchanges conserve total radiance even at boundaries and silhouettes.
    var total=center.rgb;
    for(var y=-1;y<=1;y++){
        for(var x=-1;x<=1;x++){
            if x==0 && y==0{continue;}
            let q=vec2i(pos.xy)+vec2i(x,y)*STRIDE;
            if any(q<vec2i(0)) || any(q>=vec2i(size)){continue;}
            let neighbour=textureLoad(guides,q,1,0).xy;
            if surface.x!=neighbour.x{continue;}
            let geometry=textureLoad(guides,q,0,0).xy;
            let dz=abs(bitcast<f32>(geometry.y)-depth)/max(.001,max(depth,bitcast<f32>(geometry.y)));
            let cosine=clamp(dot(normal(hit.x),normal(geometry.x)),0.,1.);
            let tap=source[u32(q.y)*size.x+u32(q.x)];
            let delta=length(tap.rgb-center.rgb)/sqrt(threshold*tolerance(vec2u(q),tap));
            var weight=exp(-delta*delta-40.*dz/f32(STRIDE)-24.*(1.-cosine));
            if GLOSSY {
                let other=unpack2x16float(neighbour.y);
                let distance=other.y;
                let gap=abs(distance-properties.y)/max(.01,max(distance,properties.y));
                weight*=mix(exp(-4.*gap)*.35,1.,min(properties.x,other.x));
            }
            total+=(tap.rgb-center.rgb)*weight*select(.125,.0625,x*y!=0);
        }
    }
    result[index]=vec4f(total,center.a);
}
