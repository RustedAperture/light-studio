struct Lamp {
    position:vec4f, power:vec4f, axis:vec4f,
    horizontal:vec4f, vertical:vec4f, stencil:vec4f,
    sharpness:f32, falloff:f32, inner_radius:f32, show_source:f32,
}
struct Figure { placement:vec4f, surface:vec4f, finish:f32, ior:f32, root:f32, offset:f32 }
struct Layers {
    under:vec3f, absorption:f32,
    reflectivity:f32, translucency:f32, specular:f32, scattering:f32,
    depth:f32, coat:f32, coat_roughness:f32, tint_strength:f32, emission:vec4f, coat_optics:vec4f, diffuse_roughness:f32, solid_index:f32,
    edge:vec4f, tint:vec4f, volume:vec4f, radius_scale:vec4f, fuzz:vec4f, finish_options:vec4f,
}
struct Settings {
    lamp_count:f32, depth: f32, sample_id: f32, hide_sky: f32,
    optics: f32, demo_ior: f32, count:f32, figure_count:f32,
    camera:vec4f, forward:vec4f, right:vec3f, ao:f32, up:vec3f, backdrop_scale:f32,
    sun:vec4f, sun_direction:vec3f, sky_turn:f32, sky:vec3f, grid_width:f32,
    floor_surface:vec4f, finishes:vec4f,
    lamps:array<Lamp,8>, figures:array<Figure,8>,
    figure_layers:array<Layers,8>, floor_layer:Layers, floor_half:vec2f, photon_radius:f32, connection_id:f32, sensor:vec2f,
    corners:f32, ceiling:f32, outline:array<vec4f,128>, camera_row:u32, solid_count:f32, glass_figures:f32, adaptive:f32, reconnect:f32, builder_grid:f32, grid_gain:f32, cutouts:f32, pupil_radius:f32, focus_distance:f32, fast_refinement:f32,
}
@group(0) @binding(0) var<uniform> cfg: Settings;
@group(0) @binding(1) var output: texture_storage_2d<rgba8unorm,write>;
@group(0) @binding(2) var<storage,read_write> history: array<vec4f>;
@group(0) @binding(3) var<storage,read> mask: array<f32>;
var<private> seed: u32;
// Ahmed, Pharr & Huang (2026), Fig. 15. Apply the common O2m3
// transform to all axes together, with a per-pixel digital shift.
fn primary_sample(pixel:u32,sample_id:u32)->vec3f{
    let v=reverseBits(sample_id);
    let adjacent=((v>>1u)&0x45145145u)^((v<<1u)&0x8a28a28au);
    var q=vec3u(v,adjacent^(v&0xb5eb5eb5u),adjacent^(v&0x7ad7ad7au));
    q^=((q<<vec3u(2))&vec3u(0xf3cf3cf3u))^((q<<vec3u(3))&vec3u(0x41041041u));
    q^=(q<<vec3u(4))&vec3u(0x3f03f03fu);
    q^=(q<<vec3u(8))&vec3u(0x0fff000fu);
    q^=(q<<vec3u(16))&vec3u(0x00ffffffu);
    var shift=3u*vec3u(pixel)+vec3u(1,2,3);
    shift=(shift^(shift>>vec3u(16)))*0x7feb352du;
    shift=(shift^(shift>>vec3u(15)))*0x846ca68bu;
    shift^=shift>>vec3u(16);
    return vec3f((q^shift)>>vec3u(8))/16777216.;
}

var<private> sky_pixel:u32;
var<private> budget_sample:u32;
var<private> is_sky_sampled:bool;
fn sky_dimensions()->vec3f{
    if is_sky_sampled{return vec3f(random(),random(),random());}
    is_sky_sampled=true;
    // Shuffle within aligned blocks to break camera/sky correlations
    // without changing the O2m3 point set at multiples of 16 samples.
    let i=select(u32(cfg.sample_id),budget_sample,BUDGET);
    let block=i&0xfffffff0u;
    let key=(sky_pixel^block)*0x9e3779b9u;
    let j=((i*(1u|key)+(key>>16u))&15u);
    let shuffled=j^(j>>2u);
    let q=primary_sample(sky_pixel^0x80000000u,block+shuffled);
    // A nested permutation preserves binary strata while decorrelating
    // the fine jitter from discontinuities in the sky distribution.
    var bits=reverseBits(vec3u(q*16777216.)<<vec3u(8));
    bits^=bits*0x3d20adeau;
    bits+=vec3u(key);
    bits*=vec3u(1u|key);
    bits^=bits*0x05526c56u;
    bits^=bits*0x53a22864u;
    return vec3f(reverseBits(bits)>>vec3u(8))/16777216.;
}

var<private> first_dimension:f32 = -1.;
fn random()->f32{
    if first_dimension>=0.{
        let value=first_dimension;
        first_dimension=-1.;
        return value;
    }
    seed=seed*1664525u+1013904223u;
    var x=seed;
    x=(x^(x>>16u))*2246822519u;
    return f32((x^(x>>13u))>>8u)/16777216.;
}
@group(0) @binding(9) var<storage,read> pictures:array<u32>;
fn texel(base:u32,ij:vec2i,size:vec2i)->vec4f{
    var x=clamp(ij.x,0,size.x-1);
    if base==0u{x=(ij.x+size.x)%size.x;}
    let packed=pictures[base+2u+u32(clamp(ij.y,0,size.y-1)*size.x+x)];
    let rgba=unpack4x8unorm(packed);
    if base==0u || (pictures[base]&0x80000000u)!=0u{
        let scale=exp2(clamp(f32(packed>>24u)-128.,-32.,24.))*255./128.;
        return vec4f(rgba.rgb*scale,1.);
    }
    let linear=select(pow((rgba.rgb+.055)/1.055,vec3f(2.4)),rgba.rgb/12.92,rgba.rgb<=vec3f(.04045));
    return vec4f(linear*rgba.a,rgba.a);
}
fn picture(base:u32,uv:vec2f)->vec4f{
    let size=vec2i(vec2u(pictures[base]&0x7fffffffu,pictures[base+1u]));
    let p=uv*vec2f(size)-.5;
    let i=vec2i(floor(p));
    let f=fract(p);
    return mix(mix(texel(base,i,size),texel(base,i+vec2i(1,0),size),f.x),
               mix(texel(base,i+vec2i(0,1),size),texel(base,i+vec2i(1),size),f.x),f.y);
}
fn sky_uv(ray:vec3f)->vec2f{
    return vec2f(fract(.5+cfg.sky_turn+atan2(ray.x,-ray.z)/6.283185307),atan2(length(ray.xz),ray.y)*INV_PI);
}
fn environment(ray:vec3f)->vec3f{
    if pictures[0]==0u{return cfg.sky;}
    let uv=sky_uv(ray);
    return cfg.sky*picture(0u,uv).rgb;
}

struct Hit { t:f32, n:vec3f, surface:vec4f, kind:u32, ior:f32, radius:f32 }
var<private> hit:Hit;
var<private> face:vec3f;
// Reserve 0 for the backdrop and mirror, 1 for the floor, then primitives,
// the demo sphere and a distinct ID per visible figure on both backends.
fn figure_id(i:u32)->u32{return 3u+u32(cfg.count)+i;}
var<private> object_id:u32;
var<private> o:vec3f;
var<private> d:vec3f;
fn ball(c:vec3f,r:f32,col:vec4f,k:u32,ior:f32){
    let v=o-c;
    let b=dot(v,d);
    let h=b*b-dot(v,v)+r*r;
    if h<0.{return;}
    var t=-b-sqrt(h);
    if t<.0001{t=-b+sqrt(h);}
    if t>.0001 && t<hit.t{hit=Hit(t,(v+t*d)/r,col,k,ior,r);}
}
@group(0) @binding(4) var<storage,read> mannequin: array<vec4f>;

fn shade_triangle(i:u32,figure:Figure,t:f32,u:f32,w:f32){
    let n=normalize((1.-u-w)*mannequin[i+1].xyz+u*mannequin[i+3].xyz+w*mannequin[i+5].xyz);
    let finish=u32(figure.finish);
    let a=mannequin[i].xyz;
    let g=normalize(cross(mannequin[i+2].xyz-a,mannequin[i+4].xyz-a));
    face=select(g,-g,dot(g,n)<0.);
    hit=Hit(t,select(n,-n,finish!=2u && dot(n,d)>0.),figure.surface,finish,figure.ior,0.);
}

struct Primitive {center:vec3f,kind:f32,half_size:vec3f,finish:f32,color:vec4f,u:vec4f,v:vec4f,layer:Layers}
@group(0) @binding(5) var<storage,read> shapes:array<Primitive>;
fn primitive(shape:Primitive){
    let r=shape.half_size;
    let p=o-shape.center;
    if shape.kind==3.{
        let n=cross(shape.u.xyz,shape.v.xyz);
        let den=dot(n,d);
        if abs(den)<1e-7{return;}
        let t=-dot(n,p)/den;
        if !(t>.0001 && t<hit.t){return;}
        let q=p+t*d;
        if abs(dot(q,shape.u.xyz))<=r.x && abs(dot(q,shape.v.xyz))<=r.y{
            var color=shape.color;
            if !DIRECT_STUDIO && shape.v.w>0.{
                let uv=.5+vec2f(dot(q,shape.u.xyz),-dot(q,shape.v.xyz))/(2.*r.xy);
                let pixel=picture(u32(shape.v.w),uv);
                if pixel.a<=0. || (pixel.a<1. && random()>=pixel.a){return;}
                color=vec4f(color.rgb*pixel.rgb/pixel.a,color.w);
            }
            hit=Hit(t,n,color,select(u32(shape.finish),3u,shape.finish==2.),shape.u.w,0.);
        }
        return;
    }
    if shape.kind==1.{ball(shape.center,r.x,shape.color,u32(shape.finish),shape.u.w);return;}
    let basis=mat3x3f(shape.u.xyz,shape.v.xyz,cross(shape.u.xyz,shape.v.xyz));
    let local=transpose(basis)*p;
    let ray=transpose(basis)*d;
    let inv=1./select(ray,vec3f(1e-12),abs(ray)<vec3f(1e-12));
    let a=(-r-local)*inv;
    let b=( r-local)*inv;
    let lo=min(a,b);
    let hi=max(a,b);
    let near=max(lo.x,max(lo.y,lo.z));
    let far=min(hi.x,min(hi.y,hi.z));
    if near>far || near>=hit.t || far<.0001{return;}
    if shape.kind==0.{
        let entering=near>.0001;
        let t=select(far,near,entering);
        if t<hit.t {
            let n=select(sign(ray)*step(hi,vec3f(t)),-sign(ray)*step(vec3f(t),lo),entering);
            var color=shape.color;
            if shape.v.w<0. && n.z<0. {color=vec4f(shape.layer.under,color.w);}
            hit=Hit(t,basis*normalize(n),color,u32(shape.finish),shape.u.w,0.);
        }
        return;
    }
    // Intersect the infinite cylinder's interval with the two cap planes.
    let v=dot(ray.xz,ray.xz);
    let q=dot(local.xz,ray.xz);
    let c=dot(local.xz,local.xz)-r.x*r.x;
    let det=q*q-v*c;
    if det<0. || (v==0. && c>0.){return;}
    let side0=select(-1e12,(-q-sqrt(det))/v,v>0.);
    let side1=select(1e12,(-q+sqrt(det))/v,v>0.);
    let start=max(side0,lo.y);
    let end=min(side1,hi.y);
    let t=select(end,start,start>.0001);
    if start<=end && t>.0001 && t<hit.t{
        let pt=local+t*ray;
        var n=vec3f(0,sign(pt.y),0);
        if t!=lo.y && t!=hi.y{n=normalize(vec3f(pt.x,0,pt.z));}
        hit=Hit(t,basis*n,shape.color,u32(shape.finish),shape.u.w,0.);
    }
}
fn test_shape(i:u32){
    let old=hit.t;
    primitive(shapes[i]);
    if hit.t<old{object_id=2u+i;}
}

fn crosses_edge(q:vec2f,a:vec2f,b:vec2f)->bool{
    return (a.y>q.y)!=(b.y>q.y) && q.x < a.x+(b.x-a.x)*(q.y-a.y)/(b.y-a.y);
}
fn in_floor(q:vec2f)->bool{
    if cfg.corners==4.{
        let a=cfg.outline[0].xy;
        let b=cfg.outline[1].xy;
        let c=cfg.outline[2].xy;
        let d=cfg.outline[3].xy;
        return (crosses_edge(q,d,a)!=crosses_edge(q,a,b))!=(crosses_edge(q,b,c)!=crosses_edge(q,c,d));
    }
    if cfg.corners==0.{return cfg.floor_half.x==0. || all(abs(q)<=cfg.floor_half);}
    var inside=false;
    var a=cfg.outline[u32(cfg.corners)-1u].xy;
    for(var i=0u;i<u32(cfg.corners);i++){
        let b=cfg.outline[i].xy;
        if crosses_edge(q,a,b){inside=!inside;}
        a=b;
    }
    return inside;
}
fn slab_corner(i:u32)->vec2f{
    if cfg.corners>0.{return cfg.outline[i].xy;}
    return cfg.floor_half*vec2f(select(-1.,1.,i==1u || i==2u),select(-1.,1.,i>=2u));
}
// The planar photon map and floor emitter sampler cover only the upper face.
fn is_floor_top(id:u32,h:Hit)->bool{
    return id==1u && h.n.y>0.;
}
fn slab_hit(t:f32,n:vec3f,is_ground:bool){
    object_id=0u;
    hit=Hit(t,n,vec4f(.75,.75,.75,1),0u,1.,0.);
    if is_ground{
        object_id=1u;
        hit=Hit(t,n,cfg.floor_surface,select(u32(cfg.finishes.x),3u,cfg.finishes.x==2.),cfg.finishes.y,0.);
    }
}
fn slab(bottom:f32,top:f32,is_ground:bool){
    if (o.y>top && d.y>=0.) || (o.y<bottom && d.y<=0.){return;}
    if abs(d.y)>1e-7{
        let between=o.y>bottom && o.y<top;
        let is_top=(d.y<0.)!=between;
        let height=select(bottom,top,is_top);
        let t=(height-o.y)/d.y;
        if t>.0001 && t<hit.t && in_floor(o.xz+t*d.xz){
            slab_hit(t,vec3f(0,select(-1.,1.,is_top),0),is_ground);
            // Between the caps a nearer edge may precede the exit face.
            if !between{return;}
        }
    }
    if cfg.corners==0. && cfg.floor_half.x==0.{return;}
    let edges=select(4u,u32(cfg.corners),cfg.corners>0.);
    var a=slab_corner(edges-1u);
    for(var i=0u;i<edges;i++){
        let b=slab_corner(i);
        let edge=b-a;
        let n=vec2f(-edge.y,edge.x);
        let den=dot(d.xz,n);
        if abs(den)>1e-7{
            let t=dot(a-o.xz,n)/den;
            let y=o.y+d.y*t;
            if t>.0001 && t<hit.t && y>=bottom && y<=top{
                let along=dot(o.xz+t*d.xz-a,edge);
                if along>=0. && along<=dot(edge,edge){
                    slab_hit(t,normalize(vec3f(n.x,0,n.y))*-sign(den),is_ground);
                }
            }
        }
        a=b;
    }
}
fn trace_analytic(origin:vec3f,dir:vec3f){
    o=origin;d=dir;object_id=0u;
    hit=Hit(1000.,vec3f(0),vec4f(0),0u,1.,0.);
    slab(-ROOM_THICKNESS,0.,true);
    if cfg.ceiling>0.{slab(cfg.ceiling,cfg.ceiling+ROOM_THICKNESS,false);}
    if cfg.corners==0. && pictures[0]==0u && d.z<0. && o.z> -1.7{
        let t=(-1.7-o.z)/d.z;
        if t<hit.t{object_id=0u;hit=Hit(t,vec3f(0,0,1),vec4f(.32,.36,.42,1),0u,1.,0.);}
    }
    scene_shapes();
    if !DIRECT_STUDIO && cfg.optics>0.{
        let n=normalize(vec3f(-.59,0,.81));
        let v=vec3f(1.27,1.13,-.59)-o;
        let t=dot(v,n)/dot(d,n);
        let q=t*d-v;
        if t>.0001 && t<hit.t && abs(q.y)<1.13 && abs(dot(q,vec3f(n.z,0,-n.x)))<.65{
            object_id=0u;hit=Hit(t,n,vec4f(vec3f(.93),0),1u,0.,0.);
        }
        let previous=hit.t;
        ball(vec3f(.85,.365,.51),.365,vec4f(.98,1,1,0),2u,cfg.demo_ior);
        if hit.t<previous{object_id=2u+u32(cfg.count);}
    }
    face=hit.n;
}
fn primary_trace(origin:vec3f,dir:vec3f)->Hit{
    trace_analytic(origin,dir);
    primary_figures(origin,dir,false);
    return hit;
}
fn trace(origin:vec3f,dir:vec3f)->Hit{
    trace_analytic(origin,dir);
    figures(origin,dir,false);
    return hit;
}
fn scatter_exit_distance(origin:vec3f,dir:vec3f,distance:f32)->f32{
    trace_analytic(origin,dir);
    // Bound mesh traversal after alpha-tested planes consume their random samples.
    // Pad by the ray epsilon so a hit exactly at the step endpoint still qualifies.
    hit.t=min(hit.t,distance+.0001);
    figures(origin,dir,false);
    return hit.t;
}
// Store log transmittance per unit in the medium so the same tint
// applies to all segments, including paths returning from nested glass.
fn log_tint(tint:vec3f)->vec3f{
    return log(.05+.95*clamp(tint,vec3f(0.),vec3f(1.)));
}
// The slider is the absorbed fraction at a diffuse interaction. In a
// volume, map its odds to optical density per scene unit. Keep 1 finite
// so a zero-length path cannot multiply infinity by zero.
fn log_filter(colour:vec3f,tint_strength:f32,amount:f32)->vec3f{
    let density=amount/max(1.-amount,1e-6);
    return log_tint(colour)*tint_strength-vec3f(density);
}

fn absorption(coefficient:vec3f,thickness:f32)->vec3f{
    return exp(coefficient*max(thickness,0.));
}

// A sheet has no exit hit. Use a virtual slab, accounting for the
// refracted angle when measuring the path between its parallel faces.
fn sheet_filter(h:Hit,m:Layers,cosine:f32,eta:f32)->vec3f{
    let inside_cos=sqrt(max(1e-6,1.-eta*eta*(1.-cosine*cosine)));
    let depth=select(.1,m.finish_options.w,m.finish_options.w>0.);
    return absorption(log_filter(select(h.surface.rgb,m.tint.rgb,m.tint.w>0.),m.tint_strength,m.absorption),depth/inside_cos);
}
fn medium(id:u32)->Layers{
    if id>=figure_id(0u){return cfg.figure_layers[id-figure_id(0u)];}
    if id>=2u && id<2u+u32(cfg.count){return shapes[id-2u].layer;}
    var empty:Layers;
    return empty;
}
// Sample one wavelength band per path so a second refracting boundary uses the same IOR.
fn band()->u32{return (sky_pixel+select(u32(cfg.sample_id),budget_sample,BUDGET))%3u;}
fn band_weight()->vec3f{
    var v=vec3f(0.);
    v[band()]=3.;
    return v;
}
fn index_for_band(ior:f32,m:Layers)->f32{
    return max(1.,ior+(f32(band())-1.)*.5*(ior-1.)*m.volume.z);
}
fn scatter_distance(density:f32)->f32{
    return -log(max(1e-7,1.-random()))/density;
}
fn phase_direction(axis:vec3f,g:f32)->vec3f{
    if abs(g)<.001{return sphere_direction();}
    let x=(1.-g*g)/(1.-g+2.*g*random());
    let c=clamp((1.+g*g-x*x)/(2.*g),-1.,1.);
    let phi=6.283185307*random();
    let t=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
    return c*axis+sqrt(max(0.,1.-c*c))*(cos(phi)*t+sin(phi)*cross(axis,t));
}

const MAX_STEPS=18u;
const SHADOW_STEPS=12u;
const AIR=vec4f(0.,0.,0.,1.);
// Each lane owns separate camera and shadow stacks. Workgroup memory keeps
// dynamically indexed IDs out of the ray's registers, with no cross-lane reads.
var<workgroup> medium_ids:array<array<u32,TILE_WIDTH*CAMERA_HEIGHT>,MAX_STEPS+SHADOW_STEPS>;
var<private> media_lane:u32;
struct Media {
    base:u32,
    count:u32,
    current:vec4f,
}
struct Boundary { eta:f32, next:vec4f, slot:u32 }
fn glass(id:u32)->vec4f{
    if id>=figure_id(0u){
        let figure=cfg.figures[id-figure_id(0u)];
        let m=cfg.figure_layers[id-figure_id(0u)];
        return vec4f(log_filter(m.tint.rgb,m.tint_strength,m.absorption),index_for_band(figure.ior,m));
    }
    if id==2u+u32(cfg.count){return vec4f(log_tint(vec3f(.98,1,1)),cfg.demo_ior);}
    let shape=shapes[id-2u];
    return vec4f(log_filter(shape.layer.tint.rgb,shape.layer.tint_strength,shape.layer.absorption),index_for_band(shape.u.w,shape.layer));
}

// Trace backwards from the actual ray origin, including orthographic offsets.
// A back-facing first crossing means the origin is inside that solid. Replay
// those entries from farthest to nearest so inner media take precedence.
fn initialize_media(media:ptr<function,Media>,start:vec3f,ray:vec3f){
    (*media).current=AIR;
    var distances:array<f32,MAX_STEPS>;
    if cfg.solid_count==0. && cfg.glass_figures==0. && cfg.optics==0.{return;}
    let solids=u32(cfg.solid_count);
    for(var slot=0u;slot<solids+1u+u32(cfg.figure_count);slot++){
        var id=2u+u32(cfg.count)+slot-solids;
        if slot<solids{id=2u+u32(shapes[slot].layer.solid_index);}
        o=start;
        d=-ray;
        hit.t=1000.;
        var normal=vec3f(0.);
        if id>=figure_id(0u){
            let figure=cfg.figures[id-figure_id(0u)];
            if figure.finish!=2.{continue;}
            o=(start-figure.placement.xyz)/figure.placement.w;
            let root=u32(figure.root);
            if any(o<mannequin[root].xyz) || any(o>mannequin[root+1u].xyz){continue;}
            d=-ray/figure.placement.w;
            trace_mesh(figure,false);
            normal=face;
        }else if id==2u+u32(cfg.count){
            if cfg.optics==0.{continue;}
            ball(vec3f(.85,.365,.51),.365,vec4f(.98,1,1,0),2u,cfg.demo_ior);
            normal=hit.n;
        }else{
            let shape=shapes[id-2u];
            if shape.finish!=2. || shape.kind==3.{continue;}
            primitive(shape);
            normal=hit.n;
        }
        if hit.t>=1000. || dot(normal,d)<=0.{continue;}
        var j=(*media).count;
        if j==MAX_STEPS{break;}
        while j>0u && distances[j-1u]<hit.t{
            distances[j]=distances[j-1u];
            medium_ids[(*media).base+j][media_lane]=medium_ids[(*media).base+j-1u][media_lane];
            j--;
        }
        distances[j]=hit.t;
        medium_ids[(*media).base+j][media_lane]=id;
        (*media).count++;
    }
    if (*media).count>0u{(*media).current=glass(medium_ids[(*media).base+(*media).count-1u][media_lane]);}
}

// The most recently entered solid takes precedence in an overlap.
// Compute the transition before lighting() traces its own shadow rays,
// but only commit it if the ray actually crosses the surface.
fn boundary(media:ptr<function,Media>,h:Hit,id:u32,entering:bool)->Boundary{
    let count=(*media).count;
    let current=(*media).current;
    if entering{
        let next=glass(id);return Boundary(current.w/next.w,next,count);
    }
    var slot=count;
    while slot>0u{
        slot--;
        if medium_ids[(*media).base+slot][media_lane]!=id{continue;}
        if slot+1u<count{return Boundary(1.,current,slot);}
        var next=AIR;
        if slot>0u{next=glass(medium_ids[(*media).base+slot-1u][media_lane]);}
        return Boundary(current.w/next.w,next,slot);
    }
    // An unmatched exit can occur at open seams.
    return Boundary(h.ior/current.w,current,count);
}
fn cross_surface(media:ptr<function,Media>,b:Boundary,id:u32,entering:bool){
    if entering{
        if b.slot>=MAX_STEPS{return;}
        medium_ids[(*media).base+b.slot][media_lane]=id;
        (*media).count++;
    }else if b.slot<(*media).count{
        (*media).count--;
        for(var i=b.slot;i<(*media).count;i++){
            medium_ids[(*media).base+i][media_lane]=medium_ids[(*media).base+i+1u][media_lane];
        }
    }
    (*media).current=b.next;
}

// Approximate a spherical caustic by projecting concentric incident
// annuli through both interfaces onto the receiver's axial distance.
fn sphere_gain(h:Hit,dir:vec3f,light_distance:f32)->f32{
    let to_center=h.t*dir-h.radius*h.n;
    let from_light=to_center-light_distance*dir;
    let distance=length(from_light);
    if distance<=h.radius || h.ior==1.{return 1.;}
    let axis=from_light/distance;
    let z=dot(-to_center,axis)/h.radius;
    let projection=light_distance/distance;
    let r=length(cross(axis,to_center))/h.radius;
    let blur=.04+h.surface.w*h.surface.w*z;
    let low=max(0.,r-blur);
    let high=r+blur;
    var previous=0.;
    var flux=0.;
    for(var j=1;j<=16;j++){
        let b=f32(j)/16.;
        let bend=2.*(asin(b)-asin(b/h.ior))-asin(b*h.radius/distance);
        let current=(b-z*sin(bend))/max(.01,cos(bend));
        let inner=min(previous,current);
        let outer=max(previous,current);
        let overlap=max(0.,min(outer,high)-max(inner,low))+max(0.,min(outer,-low)-max(inner,-high));
        flux+=f32(2*j-1)/256.*overlap/max(.00001,outer-inner);
        previous=current;
    }
    let gain=flux*projection*projection/(high*high-low*low);
    return mix(min(gain,24.),1.,h.surface.w*h.surface.w);
}

fn visibility(p:vec3f,dir:vec3f,distance:f32,focus:bool)->vec3f{
    var transmission=vec3f(1.);
    var travelled=0.;
    var media:Media;
    media.current=AIR;
    media.base=MAX_STEPS;
    let is_mesh_opaque=cfg.glass_figures==0. && cfg.cutouts==0.;
    for(var i=0u;i<SHADOW_STEPS;i++){
        let origin=p+travelled*dir;
        trace_analytic(origin,dir);
        // A closer opaque figure would give the same zero transmission.
        if is_mesh_opaque && hit.kind<2u && travelled+hit.t<distance{return vec3f(0);}
        // Only the initial segment can use a strict distance bound without
        // changing the rounding of the accumulated path length.
        let is_any_hit=is_mesh_opaque && i==0u;
        if is_any_hit{hit.t=min(hit.t,distance);}
        figures(origin,dir,is_any_hit);
        var h=hit;
        if media.count>0u{
            let density=medium(medium_ids[media.base+media.count-1u][media_lane]).volume.x;
            transmission*=exp(-density*min(h.t,distance-travelled));
        }
        if any(media.current.rgb!=vec3f(0.)){
            transmission*=absorption(media.current.rgb,min(h.t,distance-travelled));
        }
        travelled+=h.t;
        if travelled>=distance{return transmission;}
        if cfg.cutouts>0. && layers(object_id,h).finish_options.z<=random(){travelled+=.0005;continue;}
        if h.kind<2u{return vec3f(0);}
        // A light subpath owns this connection through the dielectric.
        if focus && (receiver || is_projected || (is_connecting && object_id==u32(cfg.connection_id))) && h.kind==2u{return vec3f(0);}
        let cosine=dot(face,dir);
        let layer=layers(object_id,h);
        h.surface.w=coated_roughness(layer,h.surface.w,layer.coat_optics.w);
        let path=coat_path(layer,cosine,h.kind==2u && cosine>0.,h.kind==3u);
        transmission*=transmission_fraction(layer,h,cosine)*coat_filter(path,-abs(cosine));
        let strength=layer.specular;
        if focus && h.radius>0. && cosine<0.{
            transmission*=sphere_gain(h,dir,distance-travelled+h.t);
        }
        if h.kind==3u{
            let eta=media.current.w/h.ior;
            let f=fresnel(abs(cosine),eta);
            transmission*=sheet_filter(h,layer,cosine,eta)*(1.-reflection_probability(f,strength,true));
        }else{
            let b=boundary(&media,h,object_id,cosine<0.);
            // Straight shadow rays approximate the angle on the low-index side.
            transmission*=1.-reflection_probability(fresnel(abs(cosine),min(b.eta,1./b.eta)),strength,false);
            cross_surface(&media,b,object_id,cosine<0.);
        }
        travelled+=.0005;
    }
    return vec3f(0);
}

var<private> receiver:bool;
var<private> is_connecting:bool;
var<private> is_projected:bool;
fn lighting(path:CoatPath,p:vec3f,n:vec3f,view:vec3f,h:Hit,eta:f32,strength:f32)->vec3f{
    var l=vec3f(0.);
    receiver=(h.kind==0u || (h.kind==1u && h.surface.w>0.)) && is_floor_top(object_id,h) && cfg.finishes.z>0. && all(abs(p.xz)*CELLS_PER_UNIT<vec2f(cfg.grid_width*.5-1.));
    if receiver {l+=floor_radiance(path,p.xz,n,view,h);}
    is_connecting=BIDIRECTIONAL && cfg.connection_id>0. && !receiver && h.kind==0u && object_id!=u32(cfg.connection_id);
    if is_connecting {l+=connect_light(path,p,n,view,h);}
    if any(cfg.sun.rgb>vec3f(0.)){
        if h.kind!=0u && h.surface.w==0.{
            // A perfectly smooth surface sees the solar disc directly.
            let reflected=reflect(-view,n);
            let radius=cfg.sun.w;
            if radius>0. && dot(reflected,cfg.sun_direction)>sqrt(1.-radius*radius){
                let f=fresnel(dot(view,n),eta);
                let spec=select(vec3f(reflection_probability(f,strength,h.kind==3u)),reflectance(h.surface.rgb,dot(view,n)),h.kind==1u);
                l+=coat_filter(path,dot(reflected,n))*INV_PI*spec*cfg.sun.rgb*visibility(p,reflected,1000.,true)/(radius*radius);
            }
        }else{
            let sun=sunlight();
            if dot(n,sun)>0.{
                l+=coat_filter(path,dot(n,sun))*cfg.sun.rgb/max(dot(cfg.sun_direction,sun),1e-6)*dot(n,sun)*visibility(p,sun,1000.,true)*response(h.surface,n,view,sun,h.kind,eta,strength);
            }
        }
    }

    for(var i=0u;i<u32(cfg.lamp_count);i++){
        let lamp=cfg.lamps[i];
        if all(lamp.power.rgb==vec3f(0.)){continue;}
        if h.kind!=0u && h.surface.w==0.{continue;}
        let source=direct_sample(lamp,p);
        let d=source.xyz-p;
        let r2=dot(d,d);
        if r2<1e-8{continue;}
        let dir=d*inverseSqrt(r2);
        let cosine=dot(n,dir);
        let forward=emitter_cosine(lamp,-dir);
        if cosine<=0. || (lamp.position.w>=0. && forward<=0.){continue;}
        let factor=source.w*lamp_factor(lamp,i,source.xyz,-dir,forward);
        if factor>0.{
            var balance=1.;
            if h.kind!=0u{
                let pdf=lamp_pdf(lamp,p,sqrt(r2),forward);
                if pdf>0.{balance=mis(pdf,reflection_pdf(h,n,view,dir,eta,strength));}
            }
            l+=coat_filter(path,cosine)*balance*lamp.power.rgb*factor*cosine/r2*visibility(p,dir,sqrt(r2),true)*response(h.surface,n,view,dir,h.kind,eta,strength);
        }
    }
    return l;
}

fn is_blocked(origin:vec3f,dir:vec3f,distance:f32)->bool{
    // Nonterminal sky samples compete with unbroken camera segments. Skip
    // uncovered surface hits, but leave refracted paths to camera continuation.
    if cfg.cutouts>0.{
        var travelled=0.;
        for(var i=0u;i<SHADOW_STEPS;i++){
            let h=trace(origin+travelled*dir,dir);
            travelled+=h.t;
            if travelled>=distance{return false;}
            let coverage=layers(object_id,h).finish_options.z;
            if coverage>=1. || random()<coverage{return true;}
            travelled+=.0005;
        }
        return true;
    }
    trace_analytic(origin,dir);
    if hit.t<distance{return true;}
    hit.t=distance;
    figures(origin,dir,true);
    return hit.t<distance;
}
fn direct_sky(path:CoatPath,p:vec3f,g:vec3f,n:vec3f,view:vec3f,h:Hit,eta:f32,strength:f32,terminal:bool)->vec3f{
    if pictures[0]==0u || all(cfg.sky==vec3f(0.)) || (h.kind!=0u && h.surface.w==0.){return vec3f(0.);}
    let sky=sample_sky();
    let wi=sky.direction;
    let cosine=dot(n,wi);
    let pdf=sky.pdf;
    if pdf<=0. || dot(g,wi)*cosine<=0.{return vec3f(0.);}
    if cosine<0.{
        let bsdf=transmission_pdf(h,n,view,wi,eta,strength);
        if bsdf<=0. || is_blocked(p-.0005*g,wi,1000.){return vec3f(0.);}
        // The same density cancels in sample_surface for camera continuation.
        let weight=eta*eta*smith(-cosine,h.surface.w*h.surface.w);
        return coat_filter(path,cosine)*mis(pdf,bsdf)*(bsdf/pdf)*weight*(cfg.sky*picture(0u,sky.uv).rgb);
    }
    // At the diffuse limit both MIS strategies use straight transmittance.
    var transmittance=vec3f(1.);
    if terminal{
        transmittance=visibility(p+.0005*g,wi,1000.,false);
    }else if is_blocked(p+.0005*g,wi,1000.){return vec3f(0.);}
    let balance=mis(pdf,reflection_pdf(h,n,view,wi,eta,strength));
    return coat_filter(path,cosine)*transmittance*balance*cosine/pdf*(cfg.sky*picture(0u,sky.uv).rgb)*response(h.surface,n,view,wi,h.kind,eta,strength);

}
fn sphere_direction()->vec3f{
    let z=2.*random()-1.;
    let phi=6.283185*random();
    let r=sqrt(1.-z*z);
    return vec3f(r*cos(phi),r*sin(phi),z);
}

fn layers(id:u32,h:Hit)->Layers{
    if id==1u{return cfg.floor_layer;}
    if id>=figure_id(0u){return cfg.figure_layers[id-figure_id(0u)];}
    if id>=2u && id<2u+u32(cfg.count){return shapes[id-2u].layer;}
    // The built-in studio wall and demonstration props have no material records.
    return Layers(h.surface.rgb,0.,select(0.,1.,h.kind==1u),select(0.,1.,h.kind==2u),1.,0.,0.,0.,0.,1.,vec4f(0.),vec4f(1.),h.surface.w,0.,vec4f(1,1,1,0),vec4f(0.),vec4f(0.),vec4f(1,1,1,0),vec4f(0.),vec4f(0,0,1,0));
}

// OpenPBR (2025), eq. 86. The reflected path crosses the coat twice.
fn coated_roughness(m:Layers,rough:f32,ior:f32)->f32{
    if m.coat==0. || m.coat_roughness==0. || ior<=1.{return rough;}
    let a=rough*rough;
    let coat=m.coat_roughness*m.coat_roughness;
    let variance=a*a+2.*(1.-1./ior)*coat*coat;
    return mix(rough,sqrt(sqrt(min(1.,variance))),m.coat);
}

// OpenPBR section 5.2. The tint is specified for a normal-incidence
// round trip. Only the exterior side of a solid carries a coat.
struct CoatPath {optics:vec4f, coverage:f32, length:f32, side:f32}
fn coat_crossing(mu:f32,ior:f32)->f32{
    // OpenPBR eq. 85. Use the angle inside the coating for Beer attenuation.
    let c=min(1.,abs(mu));
    return .5*inverseSqrt(max(1e-10,1.-(1.-c*c)/(ior*ior)));
}
fn coated_emission(m:Layers,mu:f32)->vec3f{
    // Emitter selection uses the unfiltered power. Only radiance traverses the coat.
    if m.coat==0.{return m.emission.rgb;}
    let tint=pow(m.coat_optics.rgb,vec3f(coat_crossing(mu,m.coat_optics.w)));
    return m.emission.rgb*mix(vec3f(1.),tint,m.coat);
}
fn coat_path(m:Layers,mu:f32,is_exit:bool,is_sheet:bool)->CoatPath{
    let side=select(select(1.,-1.,is_exit),0.,is_sheet);
    return CoatPath(m.coat_optics,m.coat,select(coat_crossing(mu,m.coat_optics.w),0.,is_exit),side);
}
fn coat_filter(path:CoatPath,mu:f32)->vec3f{
    if path.coverage==0. || all(path.optics.rgb==vec3f(1.)){return vec3f(1.);}
    var distance=path.length;
    if path.side*mu>=0.{distance+=coat_crossing(mu,path.optics.w);}
    if distance==0.{return vec3f(1.);}
    return mix(vec3f(1.),pow(path.optics.rgb,vec3f(distance)),path.coverage);
}

fn coat_fraction(m:Layers,cosine:f32,ior:f32)->f32{
    if m.coat==0.{return 0.;}
    return m.coat*m.specular*fresnel(cosine,1./ior);
}

// The same mixture probabilities attenuate direct shadows and focused photons.
// Count the base once per solid, with Fresnel losses at both boundaries.
fn transmission_fraction(m:Layers,h:Hit,cosine:f32)->f32{
    if cosine>=0. && h.kind==2u{return 1.;}
    let coat=coat_fraction(m,abs(cosine),m.coat_optics.w);
    return (1.-coat)*(1.-m.reflectivity*m.specular)*m.translucency;
}

// Jensen et al. (2001), eq. 4. Choose a real or virtual source and
// sample its unattenuated radial profile in one of the RGB channels.
struct DiffusionSample { radius:f32, weight:vec3f }
fn dipole_sample(depth:f32,sigma_a:vec3f,ior:f32,u:vec2f)->DiffusionSample{
    let f=select(clamp(.668+.0636*ior+.71/ior-1.44/(ior*ior),0.,.999),0.,ior==1.);
    let scale=select(1.,1.+4.*(1.+f)/(3.*(1.-f)),u.x>=.5);
    let alpha=1./(1.+depth*sigma_a);
    let z=scale*alpha;
    let channel=min(2u,u32(fract(2.*u.x)*3.));
    let t=1.-u.y;
    let radius=z[channel]*sqrt(max(0.,1.-t*t))/t;
    let distance=sqrt(z*z+radius*radius);
    let pdf=z/(distance*distance*distance);
    let tau=distance*sqrt(3.*(depth*sigma_a)*(1.+depth*sigma_a));
    let w=alpha*(1.+tau)*exp(-tau)*pdf/dot(pdf,vec3f(1./3.));
    return DiffusionSample(radius*depth,w);
}

fn sheet_point(id:u32,p:vec3f,depth:f32)->vec3f{
    let radius=depth*sqrt(-2.*log(max(1.-random(),1e-6)));
    let phi=6.283185*random();
    let offset=radius*vec2f(cos(phi),sin(phi));
    let sheet=shapes[id-2u];
    let u=sheet.u.xyz;
    let v=sheet.v.xyz;
    let q=p-sheet.center;
    let local=vec2f(dot(q,u),dot(q,v));
    let coord=clamp(local+offset,-sheet.half_size.xy,sheet.half_size.xy);
    return sheet.center+coord.x*u+coord.y*v;
}

fn ambient_shading(p:vec3f,n:vec3f)->f32{
    let blocker=trace(p,normalize(n+sphere_direction()));
    if blocker.t>=.4{return 1.;}
    let opacity=1.-layers(object_id,blocker).translucency;
    return exp(-cfg.ao*opacity*(1.-smoothstep(0.,.4,blocker.t)));
}

// Resume at the hit, before lobe selection. Replaying that choice requires
// the random state after intersection, including any alpha-tested planes.
struct Segment {
    point:vec3f, depth:f32, normal:vec3f, eta:f32, ray:vec3f, strength:f32,
    id:u32, rng:u32, travel:f32, ballistic:u32, steps:u32,
}
var<private> segment:Segment;

fn propagate(entry:Segment)->Segment{
    var result=entry;
    let depth=entry.depth;let id=entry.id;let strength=entry.strength;
    let eta=entry.eta;
    var q=entry.point;
    var inside=refract(entry.ray,entry.normal,eta);
    if dot(inside,inside)==0.{return entry;}
    // Lobe selection has already consumed the primary random dimension.
    seed=entry.rng;
    let g=medium(id).radius_scale.w;
    var collided=false;
    var escaped=false;
    for(var j=0;j<32;j++){
        result.steps++;
        let distance=-log(1.-random())*depth;
        let exit_distance=scatter_exit_distance(q,inside,distance);
        if exit_distance<=distance {
            if object_id!=id || exit_distance>=1000.{break;}
            result.travel+=exit_distance;
            q+=inside*exit_distance;
            let normal=select(-face,face,dot(face,inside)>0.);
            if !collided{
                let f=fresnel(dot(inside,normal),1./eta);
                if random()<reflection_probability(f,strength,false){
                    inside=reflect(inside,normal);
                    continue;
                }
                result.ray=refract(inside,-normal,1./eta);
                result.ballistic=1u;
            }
            result.point=q;
            result.normal=normal;
            escaped=true;
            break;
        }
        collided=true;
        q+=inside*distance;
        result.travel+=distance;
        inside=phase_direction(inside,g);
    }
    // Unresolved walks and open seams use local diffuse lighting
    // instead of losing the sample to a black termination.
    if !escaped {result.travel=max(result.travel,depth);}
    result.rng=seed;
    return result;
}

struct Walk {
    pixel:u32, rng:u32, dimension:f32, id:u32,
    surface:Hit, normal:vec3f, step:u32,
    origin:vec3f, diffuse:f32, ray:vec3f, previous_pdf:f32,
    light:vec3f, sky_pdf:f32, weight:vec3f, lamp_pdf:f32,
    flags:u32, count:u32, ids:array<u32,MAX_STEPS>, current:vec4f,
}
var<private> walk:Walk;
var<private> is_resuming:bool;
var<private> is_pending:bool;
@group(0) @binding(20) var meter_hits:texture_storage_2d<r32uint,write>;
var<private> primary_id:u32;
var<private> path_step:u32;
var<private> scatter_steps:u32;

const CACHE_LAYER=select(0,6,PER_PIXEL);
const FRESH=0u;
const NEARBY=1u;
const INDIRECT=2u;
const CAUSTIC=3u;
const STABLE=4u;
var<private> strategy:u32;
var<private> direct_light:vec3f;
var<private> guide_normal:u32;
var<private> guide_depth:f32=1000.;
var<private> guide_id:u32=65535u;
var<private> guide_roughness:f32=1.;
var<private> guide_distance:f32=1000.;
var<private> reuse_depth:f32;
var<private> reuse_normal:u32;
var<private> reuse_id:u32;

fn nearby_light(pixel:vec2u,depth:f32,n:vec3f,id:u32)->vec4f{
    var sum=vec4f(0.);
    let offsets=array(vec2i(-1,0),vec2i(1,0),vec2i(0,-1),vec2i(0,1));
    for(var j=0u;j<4u;j++){
        let pos=vec2i(pixel)+offsets[j];
        if any(vec2u(pos)>=textureDimensions(old_paths)){continue;}
        let geometry=textureLoad(old_paths,pos,CACHE_LAYER,0);
        if abs(bitcast<f32>(geometry.x)-depth)>.03*depth || dot(unpack_unit(geometry.y),n)<.98{continue;}
        let rgb=textureLoad(old_paths,pos,CACHE_LAYER+1,0);
        if rgb.y>>16u!=id{continue;}
        sum+=vec4f(unpack2x16float(rgb.x),unpack2x16float(rgb.y).x,1.);
    }
    return sum;
}

fn radiance(start:vec3f,dir:vec3f,backdrop:vec3f)->vec3f{
    let bounce_limit=select(cfg.depth,0.,DIRECT_STUDIO);
    var origin=start;var ray=dir;
    var light=vec3f(0);var weight=vec3f(1);
    var diffuse=0.;
    var previous_pdf=0.;
    var sky_path_pdf=0.;
    var lamp_path_pdf=0.;
    var is_floor_path=false;
    var is_photon_path=false;
    var is_banded=false;
    var media:Media;
    var first=0u;
    if QUEUED && is_resuming{
        first=walk.step;
        origin=walk.origin;ray=walk.ray;
        light=walk.light;weight=walk.weight;
        diffuse=walk.diffuse;previous_pdf=walk.previous_pdf;
        sky_path_pdf=walk.sky_pdf;lamp_path_pdf=walk.lamp_pdf;
        seed=walk.rng;first_dimension=walk.dimension;
        is_floor_path=(walk.flags&1u)!=0u;
        is_photon_path=(walk.flags&2u)!=0u;
        is_sky_sampled=(walk.flags&4u)!=0u;
        is_banded=(walk.flags&8u)!=0u;
        media.current=walk.current;media.count=walk.count;
        for(var k=0u;k<media.count;k++){medium_ids[k][media_lane]=walk.ids[k];}
    }else{
        initialize_media(&media,start,dir);
        if media.count>0u && medium(medium_ids[media.count-1u][media_lane]).volume.z>0.{
            weight*=band_weight();is_banded=true;
        }
    }
    for(var i=first;i<MAX_STEPS;i++){
        var h:Hit;
        if QUEUED && is_resuming && i==first{
            h=walk.surface;face=walk.normal;object_id=walk.id;
        }else if (RECONNECT || PER_PIXEL) && i==1u && selected_path.weight>0.{
            h=selected_path.surface;face=selected_path.normal;object_id=selected_path.id;
        }else if HYBRID && i==0u{h=primary_trace(origin,ray);}
        else{h=trace(origin,ray);}
        // Keep the same surface selection throughout refinement, even when auto is enabled later.
        if i==0u && cfg.sample_id==0. {
            let size=textureDimensions(output);
            let pixel=vec2u(sky_pixel%size.x,sky_pixel/size.x);
            let grid=min(size,textureDimensions(meter_hits));
            let cell=(2u*pixel+1u)*grid/(2u*size);
            if all(pixel==(2u*cell+1u)*size/(2u*grid)){
                textureStore(meter_hits,cell,vec4u(u32(h.t<1000.)));
            }
        }
        if GUIDED && i==1u{guide_distance=h.t;}
        if PER_PIXEL && i==1u && any(current_receiver.n!=vec3f(0.)) && (u32(cfg.sample_id)&1u)==0u {
            selected_path=DiffusePath(h,face,object_id,ray,seed,1.);
        }
        if QUEUED {
            if i==0u{primary_id=object_id;}
            path_step=i;
        }
        if media.count>0u && !(QUEUED && is_resuming && i==first){
            let volume=medium(medium_ids[media.count-1u][media_lane]).volume;
            if volume.x>0.{
                let travel=scatter_distance(volume.x);
                if travel<h.t{
                    weight*=absorption(media.current.rgb,travel);
                    origin+=ray*travel;
                    ray=phase_direction(ray,volume.y);
                    previous_pdf=0.;sky_path_pdf=0.;lamp_path_pdf=0.;
                    continue;
                }
            }
        }
        let surface=h;let rng=seed;let dimension=first_dimension;
        let incoming=weight;let accumulated=light;let was_banded=is_banded;
        if diffuse==0. {
            let emitter=source_hit(origin,ray,h.t,i==0u,lamp_path_pdf);
            if emitter.w<h.t{
                if !is_photon_path {light+=weight*absorption(media.current.rgb,emitter.w)*emitter.rgb;}
                break;
            }
        }
        if i==0u && cfg.builder_grid>0. && ray.y<0. {
            let t=-origin.y/ray.y;
            if t>=0. && t<=h.t+0.00001 {
                let point=(origin+t*ray).xz;
                let distance=abs(point-round(point/cfg.builder_grid)*cfg.builder_grid);
                // Project one pixel onto each floor axis at the current camera pitch.
                let span=length(cfg.up)/f32(textureDimensions(output).y);
                let footprint=span*sqrt(vec2f(1.)+ray.xz*ray.xz/(ray.y*ray.y));
                let pixels=distance/footprint;
                let alpha=.34*clamp(1.-min(pixels.x,pixels.y),0.,1.);
                light+=weight*alpha*cfg.grid_gain*vec3f(.105,.115,.14);
                weight*=1.-alpha;
            }
        }
        if h.t>=1000.{
            if PER_PIXEL && i==0u {reuse_depth=-1.;}
            if i>0u || cfg.hide_sky==0.{
                var balance=1.;
                if sky_path_pdf>0.{balance=mis(sky_path_pdf,sky_pdf(ray));}
                light+=weight*balance*environment(select(ray,backdrop,i==0u));
            }
            break;
        }
        if any(media.current.rgb!=vec3f(0.)){weight*=absorption(media.current.rgb,h.t);}
        var p=origin+h.t*ray;
        let entering=dot(face,ray)<0.;
        let geometric=select(-face,face,entering);
        var outward=shading_normal(h.n,geometric,ray);
        let id=object_id;
        if is_floor_top(id,h) && cfg.hide_sky==0. && i==0u && pictures[0]!=0u && cfg.floor_half.x==0. && cfg.corners==0. {
            // Blend the distant floor into the panorama beyond all caustic grids.
            let horizon=smoothstep(18.,60.,length(p.xz));
            if horizon>0.{
                light+=weight*horizon*environment(backdrop);
                weight*=1.-horizon;
            }
        }
        let layer=layers(id,h);
        if GUIDED && i==0u {
            guide_normal=pack_unit(outward);
            guide_depth=h.t;
            guide_id=id;
            guide_roughness=select(h.surface.w,1.,h.kind==0u);
        }
        if SELECTIVE && i==0u && cfg.reconnect>0. && cfg.cutouts==0. && h.kind==0u && layer.depth==0. && layer.translucency==0. && id<65536u {
            reuse_depth=h.t;
            reuse_normal=pack_unit(outward);
            reuse_id=id;
        }
        if layer.finish_options.z<1. && random()>=layer.finish_options.z{
            origin=p+.0005*ray;
            continue;
        }
        if layer.volume.z>0. && h.kind==2u && entering && !is_banded{
            weight*=band_weight();is_banded=true;
        }
        let emission=layer.emission;
        if (id!=1u || cfg.floor_half.x>0. || cfg.corners>0.) && any(emission.rgb>vec3f(0.)) && (entering || emission.w>0.){
            var balance=1.;
            if previous_pdf>0. && (id!=1u || is_floor_top(id,h)){balance=mis(previous_pdf,surface_pdf(emission,h.t,abs(dot(face,ray))));}
            light+=weight*coated_emission(layer,dot(face,ray))*balance;
        }
        h.surface.w=coated_roughness(layer,h.surface.w,layer.coat_optics.w);
        let strength=layer.specular;
        let is_exit=h.kind==2u && !entering;
        var path=coat_path(layer,dot(outward,-ray),is_exit,h.kind==3u);
        stretch=vec2f(1.);
        grain_angle=layer.volume.w;
        var scatter=false;
        if !is_exit {
            // Select a single lobe per sample. The clear coat reflects the
            // incident colour independently of the pigmented surface below.
            let mu=clamp(dot(outward,-ray),0.,1.);
            let coat=coat_fraction(layer,mu,layer.coat_optics.w);
            // Oversample faint coat reflections to reduce grain at low sample counts.
            let probability=sqrt(coat);
            let sheen=layer.fuzz.w*pow(1.-mu,mix(5.,.5,layer.finish_options.x));
            if sheen>0. && random()<sheen{
                h.kind=0u;
                h.surface=vec4f(layer.fuzz.rgb,layer.finish_options.x);
                path.coverage=0.;
            }else if probability>0. && random()<probability {
                path.coverage=0.;
                weight*=probability;
                h.kind=1u;
                stretch=aspect(layer.finish_options.y);
                h.surface=vec4f(vec3f(1.),layer.coat_roughness);
            }else{
                weight*=1.+probability;
                if layer.reflectivity>0. && random()<layer.reflectivity*strength {
                    h.kind=1u;
                    stretch=aspect(layer.edge.w);
                    weight*=mix(vec3f(1.),layer.edge.rgb,pow(1.-mu,5.));
                }else if h.kind<2u || random()>=layer.translucency {
                    // Only diffuse energy enters the scattering layer. Sample
                    // surface highlights along the actual microfacet reflection.
                    let shine=sqrt(strength*fresnel(dot(outward,-ray),1./max(h.ior,1.)));
                    if shine>0. && random()<shine {
                        weight*=shine;
                        h.kind=1u;
                        stretch=aspect(layer.edge.w);
                        h.surface=vec4f(vec3f(1.),h.surface.w);
                    }else{
                        weight*=1.+shine;
                        h.kind=0u;
                        h.surface.w=layer.diffuse_roughness;
                        scatter=layer.depth>0. && random()<layer.scattering;
                        if !scatter {weight*=1.-layer.absorption;}
                    }
                }
            }
        }
        if scatter {
            if any(layer.radius_scale.rgb!=vec3f(1.)) && !is_banded{weight*=band_weight();is_banded=true;}
            let depth=layer.depth*layer.radius_scale[band()];
            let coefficient=log_filter(h.surface.rgb,3.,layer.absorption);
            var travel=0.;
            var ballistic=false;
            let is_plane=id>=2u && id<2u+u32(cfg.count) && shapes[id-2u].kind==3.;
            if is_floor_top(id,h){
                let profile=dipole_sample(depth,-coefficient,max(1.,h.ior),vec2f(random(),random()));
                let phi=6.283185307*random();
                p+=profile.radius*vec3f(cos(phi),0,sin(phi));
                if !in_floor(p.xz){break;}
                weight*=profile.weight;
            }else if !is_plane && layer.finish_options.w==0. {
                let is_saved=QUEUED && is_resuming && i==first;
                if !is_saved{
                    segment=Segment(p,depth,outward,media.current.w/max(1.,h.ior),ray,strength,id,seed,0.,0u,0u);
                }
                if QUEUED && !is_resuming {
                    walk.pixel=sky_pixel;walk.step=i;walk.id=id;
                    walk.surface=surface;walk.normal=face;
                    walk.origin=origin;walk.ray=ray;
                    walk.weight=incoming;walk.light=accumulated;
                    walk.diffuse=diffuse;walk.previous_pdf=previous_pdf;
                    walk.sky_pdf=sky_path_pdf;walk.lamp_pdf=lamp_path_pdf;
                    walk.rng=rng;walk.dimension=dimension;
                    walk.flags=select(0u,1u,is_floor_path)|select(0u,2u,is_photon_path)|select(0u,4u,is_sky_sampled)|select(0u,8u,was_banded);
                    walk.current=media.current;walk.count=media.count;
                    for(var k=0u;k<media.count;k++){walk.ids[k]=medium_ids[k][media_lane];}
                    if enqueue(){is_pending=true;return vec3f(0.);}
                }
                if !is_saved{
                    segment=propagate(segment);
                }
                if segment.steps==0u{break;}
                p=segment.point;ray=segment.ray;outward=segment.normal;
                travel=segment.travel;ballistic=segment.ballistic!=0u;
                object_id=id;seed=segment.rng;scatter_steps+=segment.steps;
            }else{
                // A plane has no exit geometry. Keep its virtual thickness
                // and split the transmitted and scattered energy by optical depth.
                let thickness=select(.01,layer.finish_options.w,layer.finish_options.w>0.)/max(.0001,abs(dot(ray,outward)));
                ballistic=random()<exp(-thickness/depth);
                travel=thickness;
                if ballistic{outward=-outward;}
                else{
                    var sample_point=p;
                    if is_plane{sample_point=sheet_point(id,p,depth);}
                    travel=length(vec2f(thickness,distance(sample_point,p)));
                    p=sample_point;
                    if random()<.5{outward=-outward;}
                }
            }
            let tint=layer.under*absorption(coefficient,travel);
            if ballistic{
                weight*=tint*coat_filter(path,abs(dot(outward,ray)));
                origin=p+.0005*outward;
                previous_pdf=0.;
                lamp_path_pdf=0.;
                sky_path_pdf=0.;
                continue;
            }
            h.surface=vec4f(tint,0.);
            h.kind=0u;
            ray=-outward;
        }
        var b=Boundary(media.current.w/max(1.,h.ior),AIR,0u);
        if h.kind==2u{b=boundary(&media,h,id,entering);}
        weight*=compensation(h,max(0.,dot(outward,-ray)),b.eta,strength);
        origin=p+.0005*select(geometric,outward,scatter);
        // Direct sampling of specular caustics after a diffuse bounce
        // creates rare, extremely bright samples at preview budgets.
        let direct=h.kind==0u || (diffuse==0. && (entering || h.kind!=2u));
        previous_pdf=0.;
        lamp_path_pdf=0.;
        // Once a glossy floor ray reaches a solid dielectric, the photon
        // gather owns its analytic light paths. Sky and mesh emission stay live.
        is_floor_path=is_floor_path && h.kind>=2u;
        is_photon_path=is_floor_path && (is_photon_path || h.kind==2u);
        receiver=false;
        let connect_transmission=!is_photon_path && h.kind==2u && h.surface.w>0. && diffuse==0. && b.eta!=1.;
        if connect_transmission{
            light+=weight*transmitted_lighting(path,p-.0005*geometric,outward,geometric,-ray,h,b.eta,strength,b.next.rgb);
        }
        if direct{
            if !is_photon_path {
                is_projected=BIDIRECTIONAL && cfg.sensor.x>0. && i==0u && h.kind==0u && layer.translucency==0. && layer.depth==0. && (!is_floor_top(id,h) || cfg.grid_width<=2.);
                light+=weight*lighting(path,origin,outward,-ray,h,b.eta,select(strength,0.,scatter));
                is_floor_path=is_floor_path || (receiver && h.kind==1u);
            }
            if !DIRECT_STUDIO{light+=weight*direct_emission(path,origin,outward,-ray,h,b.eta,strength,h.kind!=0u || diffuse<bounce_limit);}
        }
        light+=weight*direct_sky(path,p,select(geometric,outward,scatter),outward,-ray,h,b.eta,strength,h.kind==0u && diffuse>=bounce_limit);
        if h.kind>0u{
            let event=sample_surface(h,ray,outward,geometric,b.eta,strength,true);
            if event.weight==0.{break;}
            if event.crosses{
                sky_path_pdf=transmission_pdf(h,outward,-ray,event.direction,b.eta,strength);
                if connect_transmission{lamp_path_pdf=sky_path_pdf;}
            }else{
                sky_path_pdf=reflection_pdf(h,outward,-ray,event.direction,b.eta,strength);
                if direct{previous_pdf=sky_path_pdf;lamp_path_pdf=sky_path_pdf;}
            }
            weight*=event.weight*coat_filter(path,dot(outward,event.direction));
            if h.kind==1u {weight*=reflectance(h.surface.rgb,event.cosine);}
            if event.crosses {
                if h.kind==3u {weight*=sheet_filter(h,layer,event.cosine,b.eta);}
                else {cross_surface(&media,b,id,entering);}
                origin=p-.0005*geometric;
                // A normal offset shifts narrow reflected highlights after refraction.
                // Keep normal clearance at grazing angles to avoid self-intersection.
                if REPLAY && BIDIRECTIONAL && h.kind==2u && h.surface.w==0. && abs(dot(event.direction,geometric))>.1 {
                    origin=p+.0005*event.direction;
                }
            }
            ray=event.direction;
            continue;
        }
        // Preserve the first HDR texture under sky fill. Repeated bounces
        // between bright planes must not compound values above one.
        let colour=select(min(h.surface.rgb,vec3f(1.)),h.surface.rgb,diffuse==0.);
        let view=-ray;
        if !DIRECT_STUDIO && cfg.ao>0. && diffuse==0.{weight*=ambient_shading(origin,outward);}
        if cfg.fast_refinement>0. && diffuse>=bounce_limit && all(cfg.sky==vec3f(0.)){break;}
        let lobe=diffuse_lobe(outward,view,h.surface.w);
        ray=diffuse_direction(lobe,vec2f(random(),random()));
        if PER_PIXEL && i==0u && reuse_depth>0. && (u32(cfg.sample_id)&1u)==0u {
            direct_light=light;
            current_receiver=Receiver(origin,outward,view,h.surface.w);
        }
        if (RECONNECT || (PER_PIXEL && strategy==INDIRECT)) && cfg.reconnect>0. && i==0u && !scatter {
            selected_path=resample_diffuse(origin,outward,view,h.surface.w,ray,seed);
            ray=selected_path.direction;
            seed=selected_path.key;
            weight*=selected_path.weight;
        }
        previous_pdf=diffuse_pdf(lobe,ray);
        if previous_pdf<=0.{break;}
        weight*=coat_filter(path,dot(outward,ray))*diffuse_response(vec4f(colour,h.surface.w),outward,view,ray)*(dot(outward,ray)*INV_PI/previous_pdf);
        sky_path_pdf=previous_pdf;
        if diffuse>=bounce_limit{
            light+=weight*mis(previous_pdf,sky_pdf(ray))*environment(ray)*visibility(origin,ray,1000.,false);
            break;
        }
        if cfg.fast_refinement>0. && cfg.sample_id>=4.{
            let sample_id=u32(cfg.sample_id);
            if diffuse==0.{
                // Use a separate draw so roulette leaves the path's random sequence intact.
                let survival=clamp(max(weight.x,max(weight.y,weight.z))*1.5,.25,1.);
                let key=path_hash(sky_pixel^path_hash(sample_id+92821u));
                if f32(key>>8u)/16777216.>=survival{break;}
                weight/=survival;
            }else if diffuse==1.{
                // Share one continuation per four passes to keep GPU lanes together.
                if sample_id%4u!=path_hash(sample_id/4u)%4u{break;}
                weight*=4.;
            }
        }
        diffuse+=1.;
    }
    return light;
}
@group(0) @binding(16) var pixel_order:texture_2d<u32>;
@group(0) @binding(17) var order_out:texture_storage_2d<r32uint,write>;
var<workgroup> bins:array<atomic<u32>,64>;

// Nearby pixels with similar first random values tend to take the same material
// branches. Later samples XOR the same bits into every pixel's digital shift.
@compute @workgroup_size(ORDER_TILE,ORDER_TILE)
fn order_pixels(@builtin(global_invocation_id) pos:vec3u,@builtin(workgroup_id) group:vec3u){
    let size=textureDimensions(order_out);
    let index=pos.y*size.x+pos.x;
    place_pixel(pos.xy,group.xy,size,u32(primary_sample(index,0u).z*64.));
}
fn place_pixel(pos:vec2u,group:vec2u,size:vec2u,bucket:u32){
    let base=group*ORDER_TILE;
    let index=pos.y*size.x+pos.x;
    var rank=atomicAdd(&bins[bucket],1u);
    workgroupBarrier();
    for(var i=0u;i<bucket;i++){rank+=atomicLoad(&bins[i]);}

    let tile=rank/GROUP_SIZE;
    let columns=ORDER_TILE/TILE_WIDTH;
    let offset=vec2u(tile%columns,tile/columns)*vec2u(TILE_WIDTH,TILE_HEIGHT);
    let slot=vec2u(rank%TILE_WIDTH,(rank%GROUP_SIZE)/TILE_WIDTH);
    // Partial tiles keep their original order so no valid pixel maps outside the image.
    let dest=select(pos.xy,base+offset+slot,all(base+ORDER_TILE<=size));
    if all(pos.xy<size){textureStore(order_out,dest,vec4u(index));}
}
fn local_estimate(pixel:vec2u)->vec4f{
    let geometry=textureLoad(old_paths,pixel,CACHE_LAYER,0);
    if bitcast<f32>(geometry.x)<=0.{return vec4f(0.);}
    let rgb=textureLoad(old_paths,pixel,CACHE_LAYER+1,0);
    return nearby_light(pixel,bitcast<f32>(geometry.x),unpack_unit(geometry.y),rgb.y>>16u);
}

var<private> decision:u32;
fn route(index:u32,pixel:vec2u,pass_id:u32,running:f32)->vec3f{
    var c=vec3f(0.);
    if PER_PIXEL && cfg.sensor.x>0.{
        let width=u32(cfg.grid_width);
        if atomicLoad(&flux[width*width+index])!=0u{strategy=CAUSTIC;}
    }
    if SELECTIVE && cfg.reconnect>0. && (pass_id&1u)==1u && pass_id<8u && strategy!=CAUSTIC{
        if PER_PIXEL && pass_id>=3u && textureLoad(old_paths,pixel,6,0).x==bitcast<u32>(-1.) && running<1e-10{
            strategy=STABLE;
            return history[index].rgb;
        }
        let neighbours=local_estimate(pixel);
        if neighbours.w>=3.{
            strategy=NEARBY;
            if PER_PIXEL{
                let prev=history[index];
                let mean=length(prev.rgb);
                let guide=textureLoad(old_paths,pixel,8,0);
                let fraction=bitcast<f32>(guide.y);
                let packed=textureLoad(old_paths,pixel,7,0);
                let last=vec3f(unpack2x16float(packed.x),unpack2x16float(packed.y).x);
                let variation=length(last-neighbours.rgb/neighbours.w);
                if prev.w>=3. && running<.0025*max(.0001,mean*mean)*prev.w*(prev.w-1.) && variation<.08*max(.01,mean){
                    strategy=STABLE;
                    return prev.rgb;
                }
                if fraction>.55 && mean>.03 && variation<mean && textureLoad(old_paths,pixel,0,0).y!=0u{strategy=INDIRECT;}
                else if mean>.35 && variation<.15*mean{strategy=FRESH;}
            }
            c=neighbours.rgb/neighbours.w;
        }
    }
    return c;
}

@group(0) @binding(21) var<storage,read_write> counters:array<atomic<u32>,2>;
@compute @workgroup_size(ORDER_TILE,ORDER_TILE)
fn classify(@builtin(global_invocation_id) pos:vec3u,@builtin(local_invocation_index) lane:u32){
    let size=textureDimensions(order_out);
    var item=0xffffffffu;
    var side=1u;
    if all(pos.xy<size){
        let index=pos.y*size.x+pos.x;
        var running=0.;
        if PER_PIXEL{running=bitcast<f32>(textureLoad(old_paths,pos.xy,8,0).x);}
        let colour=route(index,pos.xy,u32(cfg.sample_id),running);
        let width=u32(cfg.grid_width);
        let is_projected=cfg.sensor.x>0. && atomicLoad(&flux[width*width+index])!=0u;
        let is_finished=strategy==STABLE || (strategy==NEARBY && !is_projected);

        if is_finished {
            if strategy==NEARBY {
                let prev=history[index];
                let count=prev.w+1.;
                let value=mix(prev.rgb,colour,1./count);
                history[index]=vec4f(value,count);
                running+=max(0.,dot(colour-prev.rgb,colour-value));
            }
            if PER_PIXEL {textureStore(new_paths,pos.xy,0,vec4u(bitcast<u32>(running),strategy,0u,0u));}
        }else{
            item=index|(strategy<<28u);
            side=0u;
        }
    }
    var rank=0u;
    if all(pos.xy<size){rank=atomicAdd(&bins[side],1u);}
    workgroupBarrier();
    if lane<2u{
        let start=atomicAdd(&counters[lane],atomicLoad(&bins[lane]));
        atomicStore(&bins[2u+lane],start);
    }
    workgroupBarrier();
    if any(pos.xy>=size){return;}
    let at=atomicLoad(&bins[2u+side])+rank;
    let slot=select(at,size.x*size.y-1u-at,side==1u);
    textureStore(order_out,vec2u(slot%size.x,slot/size.x),vec4u(item));
}

const PRIORITY=GUIDE+select(0,3,GUIDED);

// A loop over these three layers slows even non-guided ray queries on RADV.
fn carry_guides(pixel:vec2u){
    if GUIDED {
        textureStore(new_paths,pixel,GUIDE,textureLoad(old_paths,pixel,GUIDE,0));
        textureStore(new_paths,pixel,GUIDE+1,textureLoad(old_paths,pixel,GUIDE+1,0));
        textureStore(new_paths,pixel,GUIDE+2,textureLoad(old_paths,pixel,GUIDE+2,0));
    }
}

// Ping-pong state must also advance for the untraced half of each pair.
fn skip_sparse(pixel:vec2u,pass_id:u32){
    carry_guides(pixel);
    textureStore(new_paths,pixel,PRIORITY,textureLoad(old_paths,pixel,PRIORITY,0));
    let odd=(pass_id&1u)==1u;
    if SELECTIVE && !PER_PIXEL && odd {textureStore(new_paths,pixel,0,vec4u(0u));}
    if SELECTIVE && !odd {
        textureStore(new_paths,pixel,CACHE_LAYER,vec4u(0u));
        if PER_PIXEL {textureStore(new_paths,pixel,0,vec4u(0u));}
    }
    if PER_PIXEL {
        let running=textureLoad(old_paths,pixel,select(0,8,odd),0).x;
        textureStore(new_paths,pixel,select(8,0,odd),vec4u(running,0u,0u,0u));
    }
}

@compute @workgroup_size(TILE_WIDTH,CAMERA_HEIGHT)
fn main(@builtin(global_invocation_id) pos:vec3u,@builtin(local_invocation_index) idx:u32){
    media_lane=idx;
    let size=textureDimensions(output);
    let pixel=pos.xy+vec2u(0u,cfg.camera_row);
    if any(pixel>=size){return;}
    // Spatial order keeps neighbouring cache misses in the same workgroup.
    let is_spatial=cfg.fast_refinement>0. || (SELECTIVE && !GROUPED && cfg.sample_id<8. && (u32(cfg.sample_id)&1u)==1u);
    var index=select(textureLoad(pixel_order,pixel,0).x,pixel.x+pixel.y*size.x,is_spatial);
    if BUDGET && cfg.sample_id>=2.{
        // Each row pairs its two halves by a cyclic shift. No two lanes can update the same pixel.
        let half_width=size.x/2u;
        if pixel.x>=half_width{
            if pixel.x>half_width || size.x%2u==0u{return;}
            index=(pixel.y+1u)*size.x-1u;
        }else{
            let pass_id=u32(cfg.sample_id);
            let shift=path_hash(pass_id*7919u+pixel.y)%half_width;
            let other=vec2u(half_width+(pixel.x+shift)%half_width,pixel.y);
            let a=bitcast<f32>(textureLoad(old_paths,pixel,PRIORITY,0).x);
            let b=bitcast<f32>(textureLoad(old_paths,other,PRIORITY,0).x);
            let u=f32(path_hash(pixel.y*size.x+pixel.x+pass_id*104729u)>>8u)/16777216.;
            let n=history[pixel.y*size.x+pixel.x].w;
            let m=history[other.y*size.x+other.x].w;
            let is_first=u<a*m*m/(a*m*m+b*n*n);
            let chosen=select(other,pixel,is_first);
            skip_sparse(select(pixel,other,is_first),pass_id);
            index=chosen.y*size.x+chosen.x;
        }
    }
    if GROUPED && (u32(cfg.sample_id)&1u)==1u{
        if index==0xffffffffu{return;}
        decision=index>>28u;
        index&=0x0fffffffu;
    }
    if cfg.adaptive>0. && cfg.sample_id>=32.{
        let last=history[index];
        let n=adaptive_count(last.w);
        let tolerance=.02*max(.01,length(last.rgb));
        // Revisit each stable pixel once per eight passes with a changing sample phase.
        let tile=pixel.x/TILE_WIDTH+(pixel.y/CAMERA_HEIGHT)*size.x;
        let phase=path_hash(tile^(u32(cfg.sample_id)/8u));
        if n>=32. && adaptive_m2(last.w)<tolerance*tolerance*n*(n-1.) && (u32(cfg.sample_id)+phase)%8u!=0u{return;}
    }
    camera_pixel(index,size);
}
fn adaptive_count(packed:f32)->f32{
    return f32((bitcast<u32>(packed)>>16u)-256u);
}
fn adaptive_m2(packed:f32)->f32{
    let deviation=unpack2x16float(bitcast<u32>(packed)).x;
    return deviation*deviation;
}
fn camera_pixel(index:u32,size:vec2u){
    let id=vec3u(index%size.x,index/size.x,0u);
    // Sparse passes must advance each pixel through consecutive low-discrepancy samples.
    var sample_id=u32(cfg.sample_id);
    if BUDGET {
        if sample_id>=2u{sample_id=u32(history[index].w);}
        budget_sample=sample_id;
    }
    seed=index+sample_id*79219u;
    let primary=primary_sample(index,sample_id);
    first_dimension=primary.z;
    sky_pixel=index;
    let uv=(vec2f(id.xy)+primary.xy-.5*vec2f(size))/f32(size.y);
    let shift=uv.x*cfg.right.xyz-uv.y*cfg.up.xyz;
    var ray=normalize(cfg.forward.xyz+(1.-cfg.camera.w)*shift);
    var backdrop=normalize(cfg.forward.xyz+shift/cfg.backdrop_scale);
    var origin=cfg.camera.xyz+cfg.camera.w*shift;
    if cfg.pupil_radius>0. {
        // Replay the same pupil sample when a queued path resumes.
        let key=path_hash(index^path_hash(sample_id+0x85ebca6bu));
        let u=vec2f(vec2u(key,path_hash(key^0xc2b2ae35u))>>vec2u(8))/16777216.;
        let angle=6.283185307*u.y;
        let offset=cfg.pupil_radius*sqrt(u.x)*(cos(angle)*normalize(cfg.right)+sin(angle)*normalize(cfg.up));
        origin+=offset;
        let slope=shift-offset/cfg.focus_distance;
        ray=normalize(cfg.forward.xyz+slope);
        backdrop=normalize(cfg.forward.xyz+slope/cfg.backdrop_scale);
    }
    var c=vec3f(0.);
    let pass_id=u32(cfg.sample_id);
    var running=0.;
    let is_odd=(pass_id&1u)==1u;
    if BUDGET && pass_id>=2u{
        textureStore(new_paths,id.xy,PRIORITY,textureLoad(old_paths,id.xy,PRIORITY,0));
    }
    if PER_PIXEL && pass_id>0u{
        running=bitcast<f32>(textureLoad(old_paths,id.xy,select(0,8,is_odd),0).x);
    }
    if PER_PIXEL || SELECTIVE {
        if GROUPED && is_odd {
            strategy=decision;
            if strategy==NEARBY{
                let estimate=local_estimate(id.xy);
                c=estimate.rgb/estimate.w;
            }
        }else{
            c=route(index,id.xy,pass_id,running);
            if strategy==STABLE{
                carry_guides(id.xy);
                textureStore(new_paths,id.xy,0,vec4u(bitcast<u32>(running),strategy,0u,0u));
                return;
            }
        }
    }
    if SELECTIVE && !PER_PIXEL && !GROUPED && is_odd {
        textureStore(new_paths,id.xy,0,vec4u(0u,strategy,0u,0u));
    }
    let is_reused=strategy==NEARBY;
    let candidates=select(1u,3u,REPLAY && pass_id%8u!=0u);
    var reservoir=PathReservoir(0u,0.,0.);
    var choice=path_hash(index^path_hash(pass_id+8427u));
    for(var k=0u;k<candidates && !is_reused;k++){
        var key=path_hash(index+pass_id*size.x*size.y);
        var correction=1.;
        if k>0u{
            // Sample both neighbours from the completed pass. Replaying the
            // same pixel every pass correlates successive history estimates.
            let offset=1u+(path_hash(index^pass_id)%3u);
            let axis=select(vec2u(offset,0),vec2u(0,offset),k==2u);
            let source=select(id.xy,id.xy^axis,(id.xy^axis)<size);
            let old=textureLoad(old_paths,source,0,0);
            key=old.x;
            correction=bitcast<f32>(old.y);
        }
        if REPLAY || RECONNECT{
            seed=key;
            first_dimension=primary.z;
            is_sky_sampled=false;
            receiver=false;
        }
        let contribution=radiance(origin,ray,backdrop);
        if QUEUED && is_pending{return;}
        if !REPLAY{c=contribution;break;}
        let share=1./f32(candidates);
        c+=contribution*(correction*share);
        choice=path_hash(choice+1u);
        update_path(&reservoir,key,contribution,correction*share,f32(choice>>8u)/16777216.);
    }
    if RECONNECT || (PER_PIXEL && !is_odd){
        store_diffuse(id.xy,c);
    }else if REPLAY{
        textureStore(new_paths,id.xy,0,vec4u(reservoir.key,bitcast<u32>(reservoir.total/reservoir.score),0u,0u));
    }
    // Keep sensor photons out of the cache. Each pass projects its own glass lighting.
    if SELECTIVE && pass_id<8u && (pass_id&1u)==0u{
        // Strong highlights otherwise spread into crosses. Zero depth invalidates this entry.
        let depth=select(0.,reuse_depth,all(abs(c)<vec3f(4.)));
        textureStore(new_paths,id.xy,CACHE_LAYER,vec4u(bitcast<u32>(depth),reuse_normal,0u,0u));
        textureStore(new_paths,id.xy,CACHE_LAYER+1,vec4u(pack2x16float(c.xy),pack2x16float(vec2f(c.z,0.))|(reuse_id<<16u),0u,0u));
    }
    let indirect_share=length(c-direct_light)/max(.00001,length(c));
    if BIDIRECTIONAL && cfg.sensor.x>0. && (!PER_PIXEL || strategy==CAUSTIC){c+=sensor_light(index);}
    // A single non-finite path must never contaminate later samples.
    var previous=vec4f(0.);
    if cfg.sample_id>0.{previous=history[index];}
    var count=previous.w;
    var m2=0.;
    if cfg.adaptive>0. && cfg.sample_id>0.{
        count=adaptive_count(previous.w);
        m2=adaptive_m2(previous.w);
    }
    if all((bitcast<vec3u>(c)&vec3u(0x7f800000u))!=vec3u(0x7f800000u)){
        count+=1.;
        let sample=max(c,vec3f(0.));
        c=mix(previous.rgb,sample,1./count);
        if PER_PIXEL{running+=max(0.,dot(sample-previous.rgb,sample-c));}
        if cfg.adaptive>0.{m2+=max(0.,dot(sample-previous.rgb,sample-c));}
    }else{c=previous.rgb;}
    if cfg.adaptive>0.{
        // The upper half stores the sample count (up to 4096) biased into
        // normal f32 values. The lower half stores sqrt(Welford M2) as f16.
        let deviation=pack2x16float(vec2f(min(65504.,sqrt(m2)),0.));
        count=bitcast<f32>(((u32(count)+256u)<<16u)|deviation);
    }
    if PER_PIXEL{
        textureStore(new_paths,id.xy,select(8,0,is_odd),vec4u(bitcast<u32>(running),select(bitcast<u32>(indirect_share),strategy,is_odd),0u,0u));
    }
    if BUDGET && pass_id==1u{
        let delta=length(c-previous.rgb);
        let priority=.1+min(1.,delta/(.1+length(c)));
        textureStore(new_paths,id.xy,PRIORITY,vec4u(bitcast<u32>(priority),0u,0u,0u));
    }
    if GUIDED {
        var variance=0.;
        if pass_id>0u {
            let old=bitcast<f32>(textureLoad(old_paths,id.xy,GUIDE+2,0).x);
            variance=old+dot(c-previous.rgb,c-previous.rgb)*count*(count-1.);
        }
        if is_reused {
            textureStore(new_paths,id.xy,GUIDE,textureLoad(old_paths,id.xy,GUIDE,0));
            textureStore(new_paths,id.xy,GUIDE+1,textureLoad(old_paths,id.xy,GUIDE+1,0));
        }else{
            textureStore(new_paths,id.xy,GUIDE,vec4u(guide_normal,bitcast<u32>(guide_depth),0u,0u));
            textureStore(new_paths,id.xy,GUIDE+1,vec4u(guide_id,pack2x16float(vec2f(guide_roughness,min(guide_distance,1000.))),0u,0u));
        }
        textureStore(new_paths,id.xy,GUIDE+2,vec4u(bitcast<u32>(variance),0u,0u,0u));
    }
    history[index]=vec4f(c,count);
    if QUEUED && cfg.sample_id==0. {
        // Only the next dispatch order depends on this estimate.
        let key=select((primary_id%8u)*4u+min(3u,path_step),32u+min(scatter_steps,31u),scatter_steps>0u);
        textureStore(output,id.xy,vec4f(f32(key)/255.));
    }
}
