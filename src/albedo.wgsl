// Directional single-scatter escape fractions for a white reflector and
// both sides of a dielectric. The two channels bracket specular strength.
@group(0) @binding(13) var lut:texture_storage_3d<rgba16float,write>;
var<workgroup> partial:array<vec2f,64>;
@compute @workgroup_size(64)
fn integrate_albedo(@builtin(workgroup_id) cell:vec3u,@builtin(local_invocation_index) lane:u32){
    let cosine=max(.0001,f32(cell.x)/64.);
    let rough=f32(cell.y)/32.;
    let a=rough*rough;
    let side=f32(cell.z)-31.;
    let ior=1.+side*side/288.;
    let eta=select(ior,1./ior,side<0.);
    let n=vec3f(0,0,1);
    let v=vec3f(sqrt(max(0.,1.-cosine*cosine)),0.,cosine);
    var value=vec2f(0.);
    for(var i=lane;i<2048u;i+=64u){
        let u=vec2f((f32(i)+.5)/2048.,f32(reverseBits(i))*2.3283064365386963e-10);
        let m=cap_normal(n,v,a,u);
        let r=reflect(-v,m).z;
        let reflection=select(0.,smith(max(r,1e-8),a),r>0.);
        if cell.z==0u{
            value+=vec2f(reflection);
        }else{
            let t=-refract(-v,m,eta).z;
            let transmission=select(0.,smith(max(t,1e-8),a),t>0.);
            let f=fresnel(dot(v,m),eta);
            value+=vec2f(mix(transmission,reflection,f),select(transmission,reflection,f==1.));
        }
    }
    partial[lane]=value;
    for(var step=32u;step>0u;step>>=1u){
        workgroupBarrier();
        if lane<step{partial[lane]+=partial[lane+step];}
    }
    if lane==0u{textureStore(lut,cell,vec4f(partial[0]/2048.,0.,0.));}
}
