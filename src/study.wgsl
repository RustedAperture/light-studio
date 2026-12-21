struct Lamp {
    position:vec4f, power:vec4f, axis:vec4f,
    horizontal:vec4f, vertical:vec4f, stencil:vec4f,
}
struct Settings {
    lamp_count:f32, depth: f32, sample_id: f32, pose: f32,
    optics: f32, mesh_root: f32, count:f32, show_figure:f32,
    camera:vec4f, forward:vec4f, right:vec4f, up:vec4f,
    sun:vec4f, sun_direction:vec4f, sky:vec4f,
    floor_surface:vec4f, figure_surface:vec4f, finishes:vec4f, figure_position:vec3f, demo_ior:f32,
    lamps:array<Lamp,8>,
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
    return f32(x^(x>>13u))/4294967296.;
}
struct Hit { t:f32, n:vec3f, surface:vec4f, kind:u32, ior:f32, radius:f32 }
var<private> hit:Hit;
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

fn triangle(i:u32){
    let a=mannequin[i].xyz;
    let ab=mannequin[i+2].xyz-a;
    let ac=mannequin[i+4].xyz-a;
    let p=cross(d,ac);
    let det=dot(ab,p);
    if abs(det)<1e-10{return;}
    let v=o-a;
    let u=dot(v,p)/det;
    if u<0. || u>1.{return;}
    let q=cross(v,ab);
    let w=dot(d,q)/det;
    if w<0. || u+w>1.{return;}
    let t=dot(ac,q)/det;
    if t<=.0001 || t>=hit.t{return;}
    let n=normalize((1.-u-w)*mannequin[i+1].xyz+u*mannequin[i+3].xyz+w*mannequin[i+5].xyz);
    let finish=u32(cfg.finishes.y);
    // Refraction needs the outward normal to distinguish entry from exit.
    hit=Hit(t,select(n,-n,finish!=2u && dot(n,d)>0.),cfg.figure_surface,finish,cfg.finishes.w,0.);
}

fn base_mesh(){
    // The first root's escape index points at the second pose.
    var node=select(0u,u32(mannequin[0].w),cfg.pose>0.);
    if cfg.mesh_root>0.{node=u32(cfg.mesh_root);}
    let end=u32(mannequin[node].w);
    let inv=1./select(d,vec3f(1e-12),abs(d)<vec3f(1e-12));
    while node<end{
        let lo=mannequin[node];
        let hi=mannequin[node+1];
        let a=(lo.xyz-o)*inv;
        let b=(hi.xyz-o)*inv;
        let near=min(a,b);
        let far=max(a,b);
        if max(max(near.x,near.y),max(near.z,.0001))<=min(min(far.x,far.y),min(far.z,hit.t)){
            if hi.w==0.{node+=2;continue;}
            for(var j=0u;j<u32(hi.w);j++){triangle(node+2+6*j);}
        }
        node=u32(lo.w);
    }
}
struct Primitive {center:vec3f,kind:f32,half_size:vec3f,finish:f32,color:vec4f,u:vec4f,v:vec4f}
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
            hit=Hit(t,n,shape.color,select(u32(shape.finish),3u,shape.finish==2.),shape.u.w,0.);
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
    o=origin;d=dir;
    hit=Hit(1000.,vec3f(0),vec4f(0),0u,1.,0.);
    if d.y<0. && o.y>0.{hit=Hit(-o.y/d.y,vec3f(0,1,0),cfg.floor_surface,select(u32(cfg.finishes.x),3u,cfg.finishes.x==2.),cfg.finishes.z,0.);}
    if d.z<0. && o.z> -1.7{
        let t=(-1.7-o.z)/d.z;
        if t<hit.t{hit=Hit(t,vec3f(0,0,1),vec4f(.32,.36,.42,1),0u,1.,0.);}
    }
    for(var i=0u;i<u32(cfg.count);i++){primitive(shapes[i]);}
    if cfg.optics>0.{
        let n=normalize(vec3f(-.59,0,.81));
        let v=vec3f(1.27,1.13,-.59)-o;
        let t=dot(v,n)/dot(d,n);
        let q=t*d-v;
        if t>.0001 && t<hit.t && abs(q.y)<1.13 && abs(dot(q,vec3f(n.z,0,-n.x)))<.65{
            hit=Hit(t,n,vec4f(vec3f(.93),0),1u,1.,0.);
        }
        ball(vec3f(.85,.365,.51),.365,vec4f(.98,1,1,0),2u,cfg.demo_ior);
    }
    if cfg.show_figure>0.{o=origin-cfg.figure_position.xyz;base_mesh();}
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
    let p=vec2f(dot(ray,lamp.horizontal.xyz),dot(ray,lamp.vertical.xyz))/(forward*lamp.position.w);
    let cone=1.-smoothstep(.78,1.,length(p));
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

fn absorption(tint:vec3f,thickness:f32)->vec3f{
    return pow(tint,vec3f(max(thickness,.0001)));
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
    var medium=vec3f(1.);
    for(var i=0;i<12;i++){
        let h=trace(p+travelled*dir,dir);
        if any(medium!=vec3f(1.)){
            transmission*=absorption(medium,min(h.t,distance-travelled));
        }
        travelled+=h.t;
        if travelled>=distance{return transmission;}
        if h.kind<2u{return vec3f(0);}
        let cosine=dot(h.n,dir);
        if focus && h.radius>0. && cosine<0.{
            transmission*=sphere_gain(h,dir,distance-travelled+h.t);
        }
        let f=fresnel(abs(cosine),1./h.ior);
        if h.kind==3u{
            transmission*=h.surface.rgb*(1.-f)/(1.+f);
        }else{
            transmission*=1.-f;
            medium=select(vec3f(1.),h.surface.rgb,cosine<0.);
        }
        travelled+=.0005;
    }
    return vec3f(0);
}

// GGX with the diffuse 1/pi factor already absorbed in the light powers.
fn response(surface:vec4f,n:vec3f,v:vec3f,l:vec3f,kind:u32,ior:f32)->vec3f{
    let rough=surface.w;
    if rough>=1. && kind==0u{return surface.rgb;}
    let alpha=max(.025,rough*rough);
    let nh=clamp(dot(n,normalize(v+l)),0.,1.);
    let den=nh*nh*(alpha*alpha-1.)+1.;
    let k=(rough+1.)*(rough+1.)*.125;
    let g=.25/(mix(max(dot(n,v),0.),1.,k)*mix(dot(n,l),1.,k));
    let spec=alpha*alpha*g/(den*den);
    if kind==1u{return surface.rgb*spec;}
    if kind>=2u{
        let f=fresnel(dot(normalize(v+l),v),1./ior);
        return vec3f(select(f,2.*f/(1.+f),kind==3u)*spec);
    }
    let f=.04*(1.-rough*rough);
    return surface.rgb*(1.-f)+vec3f(f*spec);
}

fn lighting(p:vec3f,n:vec3f,view:vec3f,h:Hit)->vec3f{
    var l=vec3f(0.);
    if any(cfg.sun.rgb>vec3f(0.)){
        let sun=sunlight();
        if dot(n,sun)>0.{
            l+=cfg.sun.rgb*dot(n,sun)*visibility(p,sun,1000.,true)*response(h.surface,n,view,sun,h.kind,h.ior);
        }
    }
    for(var i=0u;i<u32(cfg.lamp_count);i++){
        let lamp=cfg.lamps[i];
        if all(lamp.power.rgb==vec3f(0.)){continue;}
        var source=lamp.position.xyz;
        let area=lamp.position.w==0.;
        if area {
            // Uniform emitter samples keep total power fixed as the panel changes size.
            source+=(random()-.5)*lamp.horizontal.xyz+(random()-.5)*lamp.vertical.xyz;
        }
        if !area && lamp.power.w>0.{
            let radius=lamp.power.w*sqrt(random());
            let phi=6.283185*random();
            source+=radius*(cos(phi)*lamp.horizontal.xyz+sin(phi)*lamp.vertical.xyz);
        }
        let d=source-p;
        let r2=dot(d,d);
        if r2<1e-8{continue;}
        let dir=d*inverseSqrt(r2);
        let cosine=dot(n,dir);
        let forward=dot(-dir,lamp.axis.xyz);
        if cosine<=0. || forward<=0.{continue;}
        var factor=forward;
        if !area {factor=spot_factor(lamp,i,-dir,forward);}
        if factor>0.{
            l+=lamp.power.rgb*factor*cosine/r2*visibility(p,dir,sqrt(r2),true)*response(h.surface,n,view,dir,h.kind,h.ior);
        }
    }
    return l;
}
fn optical_normal(n:vec3f,ray:vec3f,rough:f32)->vec3f{
    if rough==0.{return n;}
    let alpha=rough*rough;
    let u=min(random(),.999999);
    let cosine=sqrt((1.-u)/(1.-u+alpha*alpha*u));
    let phi=6.283185*random();
    let tangent=normalize(cross(n,select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>.99)));
    let m=n*cosine+sqrt(1.-cosine*cosine)*(cos(phi)*tangent+sin(phi)*cross(n,tangent));
    // Reject microfacets that would send a reflection inside the object.
    return select(n,m,dot(reflect(ray,m),n)>0.);
}

fn radiance(start:vec3f,dir:vec3f)->vec3f{
    var origin=start;var ray=dir;
    var light=vec3f(0);var weight=vec3f(1);
    var diffuse=0.;
    var medium=vec3f(1.);
    for(var i=0;i<18;i++){
        let h=trace(origin,ray);
        if h.t>=1000.{light+=weight*cfg.sky.rgb;break;}
        if any(medium!=vec3f(1.)){weight*=absorption(medium,h.t);}
        let p=origin+h.t*ray;
        let entering=dot(h.n,ray)<0.;
        let outward=select(-h.n,h.n,entering);
        origin=p+.0005*outward;
        // Direct sampling of specular caustics after a diffuse bounce
        // creates rare, extremely bright samples at preview budgets.
        if h.kind==0u || (diffuse==0. && (entering || h.kind!=2u)){
            light+=weight*lighting(origin,outward,-ray,h);
        }
        if h.kind>0u{
            let n=optical_normal(outward,ray,h.surface.w);
            if h.kind==1u{
                weight*=h.surface.rgb;
                ray=reflect(ray,n);
                continue;
            }
            let sheet=h.kind==3u;
            let eta=select(h.ior,1./h.ior,entering || sheet);
            let f=fresnel(dot(-ray,n),eta);
            let transmitted=select(refract(ray,n,eta),ray,sheet);
            if dot(transmitted,outward)>=0. || random()<select(f,2.*f/(1.+f),sheet){
                ray=reflect(ray,n);
            }else{
                ray=transmitted;
                if sheet {weight*=h.surface.rgb;}
                else {medium=select(vec3f(1.),h.surface.rgb,entering);}
                origin=p-.0005*outward;
            }
            continue;
        }
        weight*=h.surface.rgb;
        let z=2.*random()-1.;
        let phi=6.283185*random();
        let r=sqrt(1.-z*z);
        ray=normalize(outward+vec3f(r*cos(phi),r*sin(phi),z));
        if diffuse>=cfg.depth{
            light+=weight*cfg.sky.rgb*visibility(origin,ray,1000.,false);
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
    var c=radiance(cfg.camera.xyz+cfg.camera.w*shift,ray);
    if cfg.sample_id>0.{c=mix(history[index].rgb,c,1./(cfg.sample_id+1.));}
    history[index]=vec4f(c,1);
    let mapped=pow(c/(c+.54),vec3f(1./2.2));
    let value=dot(mapped,vec3f(.2126,.7152,.0722));
    textureStore(output,id.xy,vec4f(select(mapped,vec3f(value),cfg.forward.w>0.),1));
}
