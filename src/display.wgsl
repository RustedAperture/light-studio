override check_linear:bool=false;
struct Display { gain:vec3f, curve:f32, grey:f32, auto_gain:f32, warnings:f32, denoise:f32 }
@group(0) @binding(0) var<uniform> settings:Display;
@group(0) @binding(1) var output:texture_storage_2d<rgba8unorm,write>;
@group(0) @binding(2) var<storage,read> linear:array<vec4f>;
@group(0) @binding(3) var<storage,read_write> adjustment:f32;
const Y=vec3f(.2126,.7152,.0722);
@group(0) @binding(4) var meter_hits:texture_2d<u32>;
var<workgroup> levels:array<vec4f,256>;

@compute @workgroup_size(16,16)
fn meter(@builtin(local_invocation_id) id:vec3u,@builtin(local_invocation_index) i:u32){
    let size=textureDimensions(output);
    let grid=min(size,textureDimensions(meter_hits));
    let cell=min(id.xy,grid-1u);
    let p=(2u*cell+1u)*size/(2u*grid);
    let y=dot(linear[p.y*size.x+p.x].rgb,Y);
    let hit=textureLoad(meter_hits,cell,0).x!=0u;
    let sample=select(vec2f(0.),vec2f(log2(max(1e-6,y)),1.),y>1e-6 && all(id.xy<grid));
    levels[i]=vec4f(select(vec2f(0.),sample,hit),sample);
    for(var stride=128u;stride>0u;stride>>=1u){
        workgroupBarrier();
        if i<stride{levels[i]+=levels[i+stride];}
    }
    if i==0u{
        // Use the panorama only when there are no lit surfaces in the meter grid.
        let sum=select(levels[0].zw,levels[0].xy,levels[0].y>0.);
        let mean=exp2(sum.x/max(sum.y,1.));
        adjustment=select(1.,.18/mean,sum.y>0. && settings.auto_gain>0.);
    }
}

@compute @workgroup_size(8,8)
fn display(@builtin(global_invocation_id) id:vec3u){
    let size=textureDimensions(output);
    if any(id.xy>=size){return;}
    let center=linear[id.y*size.x+id.x].rgb;
    var c=center;
    if settings.denoise>0.{
        var total=1.;
        for(var y=-1;y<=1;y++){
            for(var x=-1;x<=1;x++){
                if x==0 && y==0{continue;}
                let p=vec2i(id.xy)+vec2i(x,y);
                if any(p<vec2i(0)) || any(p>=vec2i(size)){continue;}
                let neighbour=linear[u32(p.y)*size.x+u32(p.x)].rgb;
                let delta=(neighbour-center)/(.04+center+neighbour);
                let weight=exp2(-.75*f32(x*x+y*y)-5.*dot(delta,delta));
                c+=weight*neighbour;
                total+=weight;
            }
        }
        c/=total;
    }
    c*=settings.gain;
    if settings.auto_gain>0.{c*=adjustment;}
    if check_linear {
        // Preserve one float through the existing RGBA8 readback for the camera check.
        textureStore(output,id.xy,unpack4x8unorm(bitcast<u32>(c.x)));
        return;
    }
    if settings.grey>0.{c=vec3f(dot(c,Y));}
    if settings.curve==0.{c=c/(c+.54);}
    if settings.curve==2.{
        c=min(c,vec3f(1000.));
        c=(c*(2.51*c+.03))/(c*(2.43*c+.59)+.14);
    }
    let encoded=select(12.92*c,1.055*pow(c,vec3f(1./2.4))-.055,c>vec3f(.0031308));
    let warning=settings.warnings>0. && any(encoded>=vec3f(.999));
    textureStore(output,id.xy,vec4f(select(encoded,vec3f(1.,0.,.35),warning),1.));
}
