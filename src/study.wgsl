struct Lamp {
    position:vec4f, power:vec4f, axis:vec4f,
    horizontal:vec4f, vertical:vec4f, stencil:vec4f,
    sharpness:f32, falloff:f32, inner_radius:f32, show_source:f32,
}
struct Figure { placement:vec4f, surface:vec4f, finish:f32, ior:f32, root:f32, offset:f32 }
struct Layers {
    under:vec3f, absorption:f32,
    reflectivity:f32, translucency:f32, specular:f32, scattering:f32,
    depth:f32, coat:f32, coat_roughness:f32, tint_strength:f32,
}
struct Settings {
    lamp_count:f32, depth: f32, sample_id: f32, pose: f32,
    optics: f32, demo_ior: f32, count:f32, figure_count:f32,
    camera:vec4f, forward:vec4f, right:vec3f, ao:f32, up:vec3f, backdrop_scale:f32,
    sun:vec4f, sun_direction:vec3f, sky_turn:f32, sky:vec3f, grid_width:f32,
    floor_surface:vec4f, finishes:vec4f,
    lamps:array<Lamp,8>, figures:array<Figure,8>,
    figure_layers:array<Layers,8>, floor_layer:Layers, floor_half:vec2f,
}
@group(0) @binding(0) var<uniform> cfg: Settings;
@group(0) @binding(1) var output: texture_storage_2d<rgba8unorm,write>;
@group(0) @binding(2) var<storage,read_write> history: array<vec4f>;
@group(0) @binding(3) var<storage,read> mask: array<f32>;
var<private> seed: u32;
fn random()->f32{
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
fn environment(ray:vec3f)->vec3f{
    if pictures[0]==0u{return cfg.sky;}
    let uv=vec2f(fract(.5+cfg.sky_turn+atan2(ray.x,-ray.z)/6.283185),acos(clamp(ray.y,-1.,1.))/3.141593);
    return cfg.sky*picture(0u,uv).rgb;
}

struct Hit { t:f32, n:vec3f, surface:vec4f, kind:u32, ior:f32, radius:f32 }
var<private> hit:Hit;
// Reserve 0 for the backdrop and mirror, 1 for the floor, then primitives,
// the demo sphere and a distinct ID per visible figure on both backends.
fn figure_id(i:u32)->u32{return 3u+u32(cfg.count)+i;}
fn figure_root(figure:Figure)->u32{
    if figure.root==0. && cfg.pose>0.{return u32(mannequin[0].w);}
    return u32(figure.root);
}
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
    // Refraction needs the outward normal to distinguish entry from exit.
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
        let q=p+t*d;
        if t>.0001 && t<hit.t && abs(dot(q,shape.u.xyz))<=r.x && abs(dot(q,shape.v.xyz))<=r.y{
            var color=shape.color;
            if shape.v.w>0.{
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
    let inv=1./select(d,vec3f(1e-12),abs(d)<vec3f(1e-12));
    let a=(-r-p)*inv;
    let b=( r-p)*inv;
    let lo=min(a,b);
    let hi=max(a,b);
    let near=max(lo.x,max(lo.y,lo.z));
    let far=min(hi.x,min(hi.y,hi.z));
    if near>far || near>=hit.t || far<.0001{return;}
    if shape.kind==0.{
        let entering=near>.0001;
        let t=select(far,near,entering);
        if t<hit.t {
            let n=select(sign(d)*step(hi,vec3f(t)),-sign(d)*step(vec3f(t),lo),entering);
            hit=Hit(t,normalize(n),shape.color,u32(shape.finish),shape.u.w,0.);
        }
        return;
    }
    // Intersect the infinite cylinder's interval with the two cap planes.
    let v=dot(d.xz,d.xz);
    let q=dot(p.xz,d.xz);
    let c=dot(p.xz,p.xz)-r.x*r.x;
    let det=q*q-v*c;
    if det<0. || (v==0. && c>0.){return;}
    let side0=select(-1e12,(-q-sqrt(det))/v,v>0.);
    let side1=select(1e12,(-q+sqrt(det))/v,v>0.);
    let start=max(side0,lo.y);
    let end=min(side1,hi.y);
    let t=select(end,start,start>.0001);
    if start<=end && t>.0001 && t<hit.t{
        let pt=p+t*d;
        var n=vec3f(0,sign(pt.y),0);
        if t!=lo.y && t!=hi.y{n=normalize(vec3f(pt.x,0,pt.z));}
        hit=Hit(t,n,shape.color,u32(shape.finish),shape.u.w,0.);
    }
}
fn trace(origin:vec3f,dir:vec3f)->Hit{
    o=origin;d=dir;object_id=0u;
    hit=Hit(1000.,vec3f(0),vec4f(0),0u,1.,0.);
    if d.y<0. && o.y>0.{
        let t=-o.y/d.y;
        if cfg.floor_half.x==0. || all(abs(o.xz+t*d.xz)<=cfg.floor_half){
            object_id=1u;
            hit=Hit(t,vec3f(0,1,0),cfg.floor_surface,select(u32(cfg.finishes.x),3u,cfg.finishes.x==2.),cfg.finishes.y,0.);
        }
    }
    if pictures[0]==0u && d.z<0. && o.z> -1.7{
        let t=(-1.7-o.z)/d.z;
        if t<hit.t{object_id=0u;hit=Hit(t,vec3f(0,0,1),vec4f(.32,.36,.42,1),0u,1.,0.);}
    }
    for(var i=0u;i<u32(cfg.count);i++){
        let old=hit.t;
        primitive(shapes[i]);
        if hit.t<old{object_id=2u+i;}
    }
    if cfg.optics>0.{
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
    figures(origin,dir);
    return hit;
}
fn sunlight()->vec3f{
    let axis=cfg.sun_direction.xyz;
    if cfg.sun.w==0.{return axis;}
    let u=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
    let v=cross(axis,u);
    let r=sqrt(random())*cfg.sun.w;
    let angle=6.283185*random();
    return normalize(axis+r*(cos(angle)*u+sin(angle)*v));
}
fn spot_factor(lamp:Lamp,i:u32,ray:vec3f,forward:f32)->f32{
    return spot_profile(lamp,i,ray/(forward*lamp.position.w));
}

fn spot_profile(lamp:Lamp,i:u32,offset:vec3f)->f32{
    let p=vec2f(dot(offset,lamp.horizontal.xyz),dot(offset,lamp.vertical.xyz));
    let cone=1.-smoothstep(mix(.78,.9999,lamp.sharpness),1.,length(p));
    let m=lamp.stencil;
    if cone<=0. || all(m.zw==vec2f(0.)){return cone;}
    let delta=p*.5-m.xy;
    let uv=vec2f(dot(delta,m.zw),dot(delta,vec2f(m.w,-m.z)))+.5;
    if any(uv<vec2f(0.)) || any(uv>=vec2f(1.)){return 0.;}
    let ij=vec2u(uv*256.);
    return cone*mask[i*65536u+ij.y*256u+ij.x];
}
fn fresnel(cosine:f32,eta:f32)->f32{
    if eta==1.{return 0.;}
    let c=clamp(cosine,0.,1.);
    let sin2=eta*eta*(1.-c*c);
    if sin2>=1.{return 1.;}
    let ct=sqrt(1.-sin2);
    let rs=(eta*c-ct)/(eta*c+ct);
    let rp=(c-eta*ct)/(c+eta*ct);
    return .5*(rs*rs+rp*rp);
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
    return absorption(log_filter(h.surface.rgb,m.tint_strength,m.absorption),.1/inside_cos);
}

const MAX_STEPS=18u;
const AIR=vec4f(0.,0.,0.,1.);
struct Media {
    ids:array<u32,MAX_STEPS>,
    count:u32,
    current:vec4f,
}
struct Boundary { eta:f32, next:vec4f, slot:u32 }
fn glass(id:u32)->vec4f{
    if id>=figure_id(0u){
        let figure=cfg.figures[id-figure_id(0u)];
        let m=cfg.figure_layers[id-figure_id(0u)];
        return vec4f(log_filter(figure.surface.rgb,m.tint_strength,m.absorption),figure.ior);
    }
    if id==2u+u32(cfg.count){return vec4f(log_tint(vec3f(.98,1,1)),cfg.demo_ior);}
    let shape=shapes[id-2u];
    return vec4f(log_filter(shape.color.rgb,shape.layer.tint_strength,shape.layer.absorption),shape.u.w);
}

// The most recently entered solid takes precedence in an overlap.
// Compute the transition before lighting() traces its own shadow rays,
// but only commit it if the ray actually crosses the surface.
fn boundary(media:ptr<function,Media>,h:Hit,id:u32,entering:bool)->Boundary{
    let count=(*media).count;
    let current=(*media).current;
    if entering{
        return Boundary(current.w/h.ior,glass(id),count);
    }
    var slot=count;
    while slot>0u{
        slot--;
        if (*media).ids[slot]!=id{continue;}
        if slot+1u<count{return Boundary(1.,current,slot);}
        var next=AIR;
        if slot>0u{next=glass((*media).ids[slot-1u]);}
        return Boundary(current.w/next.w,next,slot);
    }
    // The ray may have started inside this object.
    return Boundary(h.ior/current.w,current,count);
}
fn cross_surface(media:ptr<function,Media>,b:Boundary,id:u32,entering:bool){
    if entering{
        (*media).ids[b.slot]=id;
        (*media).count++;
    }else if b.slot<(*media).count{
        (*media).count--;
        for(var i=b.slot;i<(*media).count;i++){
            (*media).ids[i]=(*media).ids[i+1u];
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
    for(var i=0;i<12;i++){
        var h=trace(p+travelled*dir,dir);
        if any(media.current.rgb!=vec3f(0.)){
            transmission*=absorption(media.current.rgb,min(h.t,distance-travelled));
        }
        travelled+=h.t;
        if travelled>=distance{return transmission;}
        if h.kind<2u{return vec3f(0);}
        // The forward pass already transported this solid's light to the floor.
        if focus && receiver && h.kind==2u{return vec3f(0);}
        let cosine=dot(h.n,dir);
        let layer=layers(object_id,h);
        h.surface.w=coated_roughness(layer,h.surface.w);
        transmission*=transmission_fraction(layer,h,cosine);
        let strength=gloss(layer,h.surface.w);
        if focus && h.radius>0. && cosine<0.{
            transmission*=sphere_gain(h,dir,distance-travelled+h.t);
        }
        if h.kind==3u{
            let eta=media.current.w/h.ior;
            let f=fresnel(abs(cosine),eta);
            transmission*=sheet_filter(h,layer,cosine,eta)*(1.-strength*2.*f/(1.+f));
        }else{
            let b=boundary(&media,h,object_id,cosine<0.);
            // Straight shadow rays approximate the angle on the low-index side.
            transmission*=1.-strength*fresnel(abs(cosine),min(b.eta,1./b.eta));
            cross_surface(&media,b,object_id,cosine<0.);
        }
        travelled+=.0005;
    }
    return vec3f(0);
}

fn reflectance(tint:vec3f,cosine:f32)->vec3f{
    let base=mix(vec3f(.12),vec3f(1.),min(tint,vec3f(1.)));
    return mix(base,vec3f(1.),pow(1.-clamp(cosine,0.,1.),5.));
}

// GGX with the diffuse 1/pi factor already absorbed in the light powers.
fn response(surface:vec4f,n:vec3f,v:vec3f,l:vec3f,kind:u32,eta:f32,strength:f32)->vec3f{
    let rough=surface.w;
    if kind==0u{return surface.rgb;}
    let alpha=max(.001,rough*rough);
    let nh=clamp(dot(n,normalize(v+l)),0.,1.);
    let den=(1.-nh*nh)+nh*nh*alpha*alpha;
    let k=(rough+1.)*(rough+1.)*.125;
    let g=.25/(mix(max(dot(n,v),0.),1.,k)*mix(dot(n,l),1.,k));
    let spec=alpha*alpha*g/(den*den);
    if kind==1u{return reflectance(surface.rgb,dot(normalize(v+l),v))*spec;}
    let f=fresnel(dot(normalize(v+l),v),eta);
    return vec3f(select(f,2.*f/(1.+f),kind==3u)*spec*strength);
}

// A spherical emitter is brightest along its surface normal. The
// normalisation keeps its integrated power fixed as sharpness changes.
fn point_profile(lamp:Lamp,cosine:f32)->f32{
    if lamp.sharpness==0.{return 1.;}
    let k=16.*lamp.sharpness*lamp.sharpness;
    return (1.+.5*k)*pow(clamp(cosine,0.,1.),k);
}

fn sample_lamp(lamp:Lamp)->vec3f{
        var source=lamp.position.xyz;
        if lamp.position.w<0.{return source+lamp.power.w*sphere_direction();}
        let area=lamp.position.w==0.;
        if area {
            // Uniform emitter samples keep total power fixed as the panel changes size.
            var uv=vec2f(random(),random());
            if lamp.inner_radius>0. {
                let radius=sqrt(mix(lamp.inner_radius*lamp.inner_radius,1.,uv.x));
                let phi=6.283185*uv.y;
                uv=.5*radius*vec2f(cos(phi),sin(phi));
            }else{uv-=.5;}
            source+=uv.x*lamp.horizontal.xyz+uv.y*lamp.vertical.xyz;
        }
        if !area && lamp.power.w>0.{
            let radius=lamp.power.w*sqrt(random());
            let phi=6.283185*random();
            source+=radius*(cos(phi)*lamp.horizontal.xyz+sin(phi)*lamp.vertical.xyz);
        }
        return source;
}
fn panel_profile(lamp:Lamp,source:vec3f)->f32{
    let q=2.*(source-lamp.position.xyz);
    let u=lamp.horizontal.xyz;
    let v=lamp.vertical.xyz;
    let uv=vec2f(dot(q,u)/dot(u,u),dot(q,v)/dot(v,v));
    if any(abs(uv)>vec2f(1.)){return 0.;}
    let edge=1.-uv*uv;
    var profile=edge.x*edge.y;
    if lamp.inner_radius>0.{
        let r=length(uv);
        if r<lamp.inner_radius || r>1.{return 0.;}
        let offset=2.*(r-lamp.inner_radius)/(1.-lamp.inner_radius)-1.;
        profile=max(0.,1.-offset*offset);
    }
    // The high end narrows the bright core even after tone mapping.
    let focus=lamp.falloff*lamp.falloff;
    return mix(1.,profile,lamp.falloff)*exp(-9.*focus*focus*(1.-profile));
}

fn panel_area(lamp:Lamp)->f32{
    let area=length(lamp.horizontal.xyz)*length(lamp.vertical.xyz);
    if lamp.inner_radius==0.{return area;}
    return area*.785398*(1.-lamp.inner_radius*lamp.inner_radius);
}

fn beam_edge(lamp:Lamp)->vec2f{
    let width=1.-.98*lamp.sharpness;
    let inner=1.-width*width;
    return vec2f(inner-.5*inner*width*width,inner);
}

// For narrow beams the cone footprint can be much smaller than the
// panel. Sample the smaller domain and correct for its relative area.
fn direct_sample(lamp:Lamp,p:vec3f)->vec4f{
    if lamp.position.w<0.{
        let r=lamp.power.w;
        let delta=lamp.position.xyz-p;
        let dist=length(delta);
        if r==0.{return vec4f(lamp.position.xyz,1.);}
        if dist<=r{return vec4f(lamp.position.xyz,dist*dist/(r*r));}
        // Sample only the sphere's visible solid angle. Cancel the distance
        // term used by the common direct-light estimator at the sampled hit.
        let axis=delta/dist;
        let tangent=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
        let phi=random()*6.283185;
        let radial=tangent*cos(phi)+cross(axis,tangent)*sin(phi);
        let ratio=r/dist;
        let edge=sqrt(max(0.,1.-ratio*ratio));
        let u=random()/(1.+edge);
        let c=1.-u*ratio*ratio;
        let b=sqrt(u*(1.+c));
        let mu=sqrt(max(0.,1.-b*b));
        let t=dist*c-r*mu;
        let dir=axis*c+radial*(ratio*b);
        return vec4f(p+t*dir,point_profile(lamp,mu)*2.*t*t/((1.+edge)*dist*dist));
    }
    if lamp.position.w==0. && lamp.sharpness>0.{
        let height=dot(p-lamp.position.xyz,lamp.axis.xyz);
        let cutoff=max(beam_edge(lamp).x,1e-9);
        let r2=height*height*(1.-cutoff)/cutoff;
        let ratio=3.141593*r2/panel_area(lamp);
        if ratio<1.{
            let angle=6.283185*random();
            let offset=normalize(lamp.horizontal.xyz)*cos(angle)+normalize(lamp.vertical.xyz)*sin(angle);
            return vec4f(p-height*lamp.axis.xyz+sqrt(r2*random())*offset,ratio);
        }
    }
    return vec4f(sample_lamp(lamp),1.);
}

// Cosine-weighted power is uniform in cos²(theta). Normalise the
// narrowed cone so sharper beams redistribute the same panel power.
fn lamp_factor(lamp:Lamp,i:u32,source:vec3f,ray:vec3f,forward:f32)->f32{
    if lamp.position.w<0.{return 1.;}
    if lamp.position.w>0.{return spot_factor(lamp,i,ray,forward);}
    let edge=beam_edge(lamp);
    var beam=forward;
    if edge.y>0.{
        beam*=smoothstep(edge.x,edge.y,forward*forward)/(1.-.5*(edge.x+edge.y));
    }
    return beam*panel_profile(lamp,source);
}

// Panels and spots emit on the front only. Sources never obstruct shadow rays.
fn source_hit(origin:vec3f,ray:vec3f,limit:f32,is_primary:bool)->vec4f{
    var nearest=vec4f(0.,0.,0.,limit);
    for(var i=0u;i<u32(cfg.lamp_count);i++){
        let lamp=cfg.lamps[i];
        if (is_primary && lamp.show_source==0.) || all(lamp.power.rgb==vec3f(0.)){continue;}
        if lamp.position.w<0.{
            let r=lamp.power.w;
            if r<=0.{continue;}
            let delta=lamp.position.xyz-origin;
            let perpendicular=cross(delta,ray);
            let chord2=r*r-dot(perpendicular,perpendicular);
            if chord2<=0.{continue;}
            let chord=sqrt(chord2);
            let t=dot(delta,ray)-chord;
            if t>.0001 && t<select(nearest.w,limit,is_primary){
                let emission=lamp.power.rgb*point_profile(lamp,chord/r)/(r*r);
                nearest=vec4f(select(emission,nearest.rgb+emission,is_primary),min(nearest.w,t));
            }
            continue;
        }
        let forward=dot(-ray,lamp.axis.xyz);
        if forward<=1e-5{continue;}
        let t=dot(origin-lamp.position.xyz,lamp.axis.xyz)/forward;
        if t<=.0001 || t>=select(nearest.w,limit,is_primary){continue;}
        let p=origin+t*ray;
        var area=panel_area(lamp);
        let spot=lamp.position.w>0.;
        if spot {
            let r=lamp.power.w;
            if r<=0. || distance(p,lamp.position.xyz)>r{continue;}
            area=3.141593*r*r;
        }
        if is_primary {
            var profile=1.;
            if spot {
                profile=spot_profile(lamp,i,(p-lamp.position.xyz)/lamp.power.w);
            }else{
                profile=panel_profile(lamp,p);
            }
            if profile>0.{nearest=vec4f(nearest.rgb+lamp.power.rgb*(3.141593*profile/area),min(t,nearest.w));}
            continue;
        }
        let factor=lamp_factor(lamp,i,p,ray,forward);
        if factor>0.{
            // Direct lighting folds Lambert's 1/pi into power. Undo it for radiance.
            nearest=vec4f(lamp.power.rgb*(3.141593*factor/(area*forward)),t);
        }
    }
    return nearest;
}

var<private> receiver:bool;
fn lighting(p:vec3f,n:vec3f,view:vec3f,h:Hit,eta:f32,strength:f32)->vec3f{
    var l=vec3f(0.);
    receiver=object_id==1u && cfg.finishes.z>0. && all(abs(p.xz)*CELLS_PER_UNIT<vec2f(cfg.grid_width*.5-1.));
    if receiver {l+=floor_flux(p.xz)*h.surface.rgb;}
    if any(cfg.sun.rgb>vec3f(0.)){
        if h.kind!=0u && h.surface.w==0.{
            // A perfectly smooth surface sees the solar disc directly.
            let reflected=reflect(-view,n);
            let radius=max(.0025,cfg.sun.w);
            if dot(reflected,cfg.sun_direction)>inverseSqrt(1.+radius*radius){
                let f=fresnel(dot(view,n),eta);
                let spec=select(vec3f(strength*select(f,2.*f/(1.+f),h.kind==3u)),reflectance(h.surface.rgb,dot(view,n)),h.kind==1u);
                l+=spec*cfg.sun.rgb*visibility(p,reflected,1000.,true)/(radius*radius);
            }
        }else{
            let sun=sunlight();
            if dot(n,sun)>0.{
                l+=cfg.sun.rgb*dot(n,sun)*visibility(p,sun,1000.,true)*response(h.surface,n,view,sun,h.kind,eta,strength);
            }
        }
    }
    // Optical rays already intersect emitters along their sampled path.
    if h.kind!=0u{return l;}
    for(var i=0u;i<u32(cfg.lamp_count);i++){
        let lamp=cfg.lamps[i];
        if all(lamp.power.rgb==vec3f(0.)){continue;}
        let source=direct_sample(lamp,p);
        let d=source.xyz-p;
        let r2=dot(d,d);
        if r2<1e-8{continue;}
        let dir=d*inverseSqrt(r2);
        let cosine=dot(n,dir);
        let forward=dot(-dir,lamp.axis.xyz);
        if cosine<=0. || (lamp.position.w>=0. && forward<=0.){continue;}
        let factor=source.w*lamp_factor(lamp,i,source.xyz,-dir,forward);
        if factor>0.{
            l+=lamp.power.rgb*factor*cosine/r2*visibility(p,dir,sqrt(r2),true)*h.surface.rgb;
        }
    }
    return l;
}
fn optical_normal(n:vec3f,ray:vec3f,rough:f32)->vec3f{
    if rough==0.{return n;}
    let alpha=rough*rough;
    let u=min(random(),.999999);
    // Sample GGX slopes directly. Near zero roughness the rounded cosine
    // can exceed one and make sqrt(1 - cosine²) poison the pixel history.
    let slope=alpha*sqrt(u/(1.-u));
    let phi=6.283185*random();
    let tangent=normalize(cross(n,select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>.99)));
    let m=normalize(n+slope*(cos(phi)*tangent+sin(phi)*cross(n,tangent)));
    if dot(reflect(ray,m),n)>0.{return m;}
    // Falling back to the geometric normal produces a sharp mirror image
    // on rough surfaces. Fold invalid reflections into the outer hemisphere.
    let reflected=reflect(reflect(ray,m),n);
    return normalize(reflected-ray+1e-6*n);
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
    return Layers(h.surface.rgb,0.,select(0.,1.,h.kind==1u),select(0.,1.,h.kind==2u),1.,0.,0.,0.,0.,1.);
}

// The coat also scatters light returning from the base. Combine the
// two GGX slope widths without sharpening a rough substrate.
fn coated_roughness(m:Layers,rough:f32)->f32{
    if m.coat==0. || m.coat_roughness==0.{return rough;}
    let width=m.coat*m.coat_roughness*m.coat_roughness;
    return sqrt(mix(rough*rough,1.,width));
}

fn gloss(m:Layers,rough:f32)->f32{return m.specular*(1.-rough*rough);}
fn coat_fraction(m:Layers,cosine:f32,ior:f32)->f32{
    if m.coat==0.{return 0.;}
    return m.coat*gloss(m,m.coat_roughness)*fresnel(cosine,1./ior);
}

// The same mixture probabilities attenuate direct shadows and focused photons.
// Count the base once per solid, with Fresnel losses at both boundaries.
fn transmission_fraction(m:Layers,h:Hit,cosine:f32)->f32{
    if cosine>=0. && h.kind==2u{return 1.;}
    let coat=coat_fraction(m,abs(cosine),h.ior);
    return (1.-coat)*(1.-m.reflectivity*gloss(m,h.surface.w))*m.translucency;
}

// Blur irradiance in the tangent plane of a virtual sheet. Truncate the
// sample at the rim so it cannot pick up light from outside the sheet.
fn sheet_point(id:u32,p:vec3f,depth:f32)->vec3f{
    let radius=depth*sqrt(-2.*log(max(1.-random(),1e-6)));
    let phi=6.283185*random();
    let offset=radius*vec2f(cos(phi),sin(phi));
    if id==1u{
        var q=p.xz+offset;
        if cfg.floor_half.x>0.{q=clamp(q,-cfg.floor_half,cfg.floor_half);}
        return vec3f(q.x,0.,q.y);
    }
    let sheet=shapes[id-2u];
    let u=sheet.u.xyz;
    let v=sheet.v.xyz;
    let q=p-sheet.center;
    let local=vec2f(dot(q,u),dot(q,v));
    let coord=clamp(local+offset,-sheet.half_size.xy,sheet.half_size.xy);
    return sheet.center+coord.x*u+coord.y*v;
}

// Approximate the forward component missed by diffuse exit sampling.
// Trace from inside the surface to measure thickness, then check blockers
// between the exit and the actual emitter. Sheets use a virtual thickness.
fn backlight(p:vec3f,ray:vec3f,id:u32,sheet:bool,depth:f32,coefficient:vec3f)->vec3f{
    let forward=normalize(ray+.025*sphere_direction());
    let lamp=source_hit(p,forward,1000.,false);
    if lamp.w>=1000.{return vec3f(0.);}
    var thickness=.01;
    var start=.0005;
    if !sheet{
        let exit_hit=trace(p+start*forward,forward);
        if object_id!=id || exit_hit.t>=lamp.w{return vec3f(0.);}
        thickness=start+exit_hit.t;
        start=thickness+.0005;
    }
    let transmission=exp(-thickness/depth);
    if transmission<.00001{return vec3f(0.);}
    let visible=visibility(p+start*forward,forward,lamp.w-start,false);
    let tint=absorption(coefficient,thickness);
    return lamp.rgb*visible*tint*transmission;
}

fn ambient_shading(p:vec3f,n:vec3f)->f32{
    let blocker=trace(p,normalize(n+sphere_direction()));
    if blocker.t>=.4{return 1.;}
    let opacity=1.-layers(object_id,blocker).translucency;
    return exp(-cfg.ao*opacity*(1.-smoothstep(0.,.4,blocker.t)));
}

fn radiance(start:vec3f,dir:vec3f,backdrop:vec3f)->vec3f{
    var origin=start;var ray=dir;
    var light=vec3f(0);var weight=vec3f(1);
    var diffuse=0.;
    var media:Media;
    media.current=AIR;
    for(var i=0u;i<MAX_STEPS;i++){
        var h=trace(origin,ray);
        if diffuse==0. {
            let emitter=source_hit(origin,ray,h.t,i==0u);
            if emitter.w<h.t{
                light+=weight*absorption(media.current.rgb,emitter.w)*emitter.rgb;
                // The camera overlay must not occlude the scene behind the light.
                if i!=0u{break;}
            }
        }
        if h.t>=1000.{light+=weight*environment(select(ray,backdrop,i==0u));break;}
        if any(media.current.rgb!=vec3f(0.)){weight*=absorption(media.current.rgb,h.t);}
        var p=origin+h.t*ray;
        let entering=dot(h.n,ray)<0.;
        var outward=select(-h.n,h.n,entering);
        let id=object_id;
        if id==1u && i==0u && pictures[0]!=0u && cfg.floor_half.x==0. {
            // Blend the distant floor into the panorama beyond all caustic grids.
            let horizon=smoothstep(18.,60.,length(p.xz));
            if horizon>0.{
                light+=weight*horizon*environment(backdrop);
                weight*=1.-horizon;
            }
        }
        let layer=layers(id,h);
        h.surface.w=coated_roughness(layer,h.surface.w);
        let strength=gloss(layer,h.surface.w);
        let is_exit=h.kind==2u && !entering;
        var scatter=false;
        if !is_exit {
            // Select a single lobe per sample. The clear coat reflects the
            // incident colour independently of the pigmented surface below.
            let coat=coat_fraction(layer,dot(outward,-ray),h.ior);
            // Oversample faint coat reflections to reduce grain at low sample counts.
            let probability=sqrt(coat);
            if probability>0. && random()<probability {
                weight*=probability;
                h.kind=1u;
                h.surface=vec4f(vec3f(1.),layer.coat_roughness);
            }else{
                weight*=1.+probability;
                if layer.reflectivity>0. && random()<layer.reflectivity*strength {
                    h.kind=1u;
                }else if h.kind<2u || random()>=layer.translucency {
                    // Only diffuse energy enters the scattering layer. Sample
                    // surface highlights along the actual microfacet reflection.
                    let shine=sqrt(strength*fresnel(dot(outward,-ray),1./max(h.ior,1.)));
                    if shine>0. && random()<shine {
                        weight*=shine;
                        h.kind=1u;
                        h.surface=vec4f(vec3f(1.),h.surface.w);
                    }else{
                        weight*=1.+shine;
                        h.kind=0u;
                        scatter=layer.depth>0. && random()<layer.scattering;
                        if !scatter {weight*=1.-layer.absorption;}
                    }
                }
            }
        }
        if scatter {
            let depth=layer.depth;
            let coefficient=log_filter(h.surface.rgb,3.,layer.absorption);
            var travel=0.;
            let sheet=id==1u || (id>=2u && id<2u+u32(cfg.count) && shapes[id-2u].kind==3.);
            if diffuse==0. && cfg.lamp_count>0. {
                let glow=backlight(p,ray,id,sheet,depth,coefficient);
                light+=weight*layer.under*glow;
                object_id=id;
            }
            if !sheet {
                var q=p-.0005*outward;
                var inside=refract(ray,outward,1./h.ior);
                var escaped=false;
                for(var j=0;j<8;j++){
                    let distance=-log(max(1.-random(),1e-6))*depth;
                    let exit_hit=trace(q,inside);
                    if exit_hit.t<=distance {
                        if object_id!=id {break;}
                        travel+=exit_hit.t;
                        p=q+inside*exit_hit.t;
                        outward=select(-exit_hit.n,exit_hit.n,dot(exit_hit.n,inside)>0.);
                        escaped=true;
                        break;
                    }
                    q+=inside*distance;
                    travel+=distance;
                    inside=sphere_direction();
                }
                // Unresolved walks and open seams use local diffuse lighting
                // instead of losing the sample to a black termination.
                if !escaped {travel=max(travel,depth); object_id=id;}
            }else{
                let sample_point=sheet_point(id,p,depth);
                travel=length(vec2f(depth,distance(sample_point,p)));
                p=sample_point;
                if id!=1u && random()<.5 {outward=-outward;}
            }
            h.surface=vec4f(layer.under*absorption(coefficient,travel),1.);
            h.kind=0u;
            ray=-outward;
        }
        var b=Boundary(media.current.w/max(1.,h.ior),AIR,0u);
        if h.kind==2u{b=boundary(&media,h,id,entering);}
        origin=p+.0005*outward;
        // Direct sampling of specular caustics after a diffuse bounce
        // creates rare, extremely bright samples at preview budgets.
        if h.kind==0u || (diffuse==0. && (entering || h.kind!=2u)){
            light+=weight*lighting(origin,outward,-ray,h,b.eta,select(strength,0.,scatter));
        }
        if h.kind>0u{
            let n=optical_normal(outward,ray,h.surface.w);
            if h.kind==1u{
                weight*=reflectance(h.surface.rgb,dot(-ray,n));
                ray=reflect(ray,n);
                continue;
            }
            let sheet=h.kind==3u;
            let eta=b.eta;
            let f=fresnel(dot(-ray,n),eta);
            let transmitted=select(refract(ray,n,eta),ray,sheet);
            if dot(transmitted,outward)>=0. || random()<strength*select(f,2.*f/(1.+f),sheet){
                ray=reflect(ray,n);
            }else{
                ray=transmitted;
                if sheet {weight*=sheet_filter(h,layer,dot(-ray,n),eta);}
                else {cross_surface(&media,b,id,entering);}
                origin=p-.0005*outward;
            }
            continue;
        }
        // Preserve the first HDR texture under sky fill. Repeated bounces
        // between bright planes must not compound values above one.
        weight*=select(min(h.surface.rgb,vec3f(1.)),h.surface.rgb,diffuse==0.);
        if cfg.ao>0. && diffuse==0.{weight*=ambient_shading(origin,outward);}
        ray=normalize(outward+sphere_direction());
        if diffuse>=cfg.depth{
            light+=weight*environment(ray)*visibility(origin,ray,1000.,false);
            break;
        }
        diffuse+=1.;
    }
    return light;
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id:vec3u){
    let size=textureDimensions(output);
    if any(id.xy>=size){return;}
    let index=id.y*size.x+id.x;
    seed=index+u32(cfg.sample_id)*79219u;
    let uv=(vec2f(id.xy)+vec2f(random(),random())-.5*vec2f(size))/f32(size.y);
    let shift=uv.x*cfg.right.xyz-uv.y*cfg.up.xyz;
    let ray=normalize(cfg.forward.xyz+(1.-cfg.camera.w)*shift);
    let backdrop=normalize(cfg.forward.xyz+shift/cfg.backdrop_scale);
    var c=radiance(cfg.camera.xyz+cfg.camera.w*shift,ray,backdrop);
    // A single non-finite path must never contaminate later samples.
    var previous=vec4f(0.);
    if cfg.sample_id>0.{previous=history[index];}
    var count=previous.w;
    if all((bitcast<vec3u>(c)&vec3u(0x7f800000u))!=vec3u(0x7f800000u)){
        count+=1.;
        c=mix(previous.rgb,max(c,vec3f(0.)),1./count);
    }else{c=previous.rgb;}
    history[index]=vec4f(c,count);
    let mapped=pow(c/(c+.54),vec3f(1./2.2));
    let value=dot(mapped,vec3f(.2126,.7152,.0722));
    textureStore(output,id.xy,vec4f(select(mapped,vec3f(value),cfg.forward.w>0.),1));
}
