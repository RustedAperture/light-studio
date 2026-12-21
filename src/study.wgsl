struct Settings {
    light: vec2f, sun: f32, sky: f32,
    spot: f32, depth: f32, sample_id: f32, pose: f32,
    optics: f32, mesh_root: f32, count:f32, show_figure:f32,
    camera:vec4f, forward:vec4f, right:vec4f, up:vec4f,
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
struct Hit { t:f32, n:vec3f, color:vec3f, kind:u32 }
var<private> hit:Hit;
var<private> o:vec3f;
var<private> d:vec3f;
fn ball(c:vec3f,r:f32,col:vec3f,k:u32){
    let v=o-c;
    let b=dot(v,d);
    let h=b*b-dot(v,v)+r*r;
    if h<0.{return;}
    var t=-b-sqrt(h);
    if t<.0001{t=-b+sqrt(h);}
    if t>.0001 && t<hit.t{hit=Hit(t,(v+t*d)/r,col,k);}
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
    hit=Hit(t,select(n,-n,dot(n,d)>0.),vec3f(.39,.58,.74),0u);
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
struct Primitive {center:vec3f,kind:f32,half_size:vec3f,padding:f32,color:vec4f}
@group(0) @binding(5) var<storage,read> shapes:array<Primitive>;
fn primitive(shape:Primitive){
    let r=shape.half_size;
    let p=o-shape.center;
    if shape.kind==1.{ball(shape.center,r.x,shape.color.xyz,0u);return;}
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
            hit=Hit(t,normalize(n),shape.color.xyz,0u);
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
        hit=Hit(t,n,shape.color.xyz,0u);
    }
}
fn trace(origin:vec3f,dir:vec3f)->Hit{
    o=origin;d=dir;
    hit=Hit(1000.,vec3f(0),vec3f(0),0u);
    if d.y<0. && o.y>0.{hit=Hit(-o.y/d.y,vec3f(0,1,0),vec3f(.46,.48,.52),0u);}
    if d.z<0. && o.z> -1.7{
        let t=(-1.7-o.z)/d.z;
        if t<hit.t{hit=Hit(t,vec3f(0,0,1),vec3f(.32,.36,.42),0u);}
    }
    for(var i=0u;i<u32(cfg.count);i++){primitive(shapes[i]);}
    if cfg.optics>0.{
        let n=normalize(vec3f(-.59,0,.81));
        let v=vec3f(1.27,1.13,-.59)-o;
        let t=dot(v,n)/dot(d,n);
        let q=t*d-v;
        if t>.0001 && t<hit.t && abs(q.y)<1.13 && abs(dot(q,vec3f(n.z,0,-n.x)))<.65{
            hit=Hit(t,n,vec3f(.93),1u);
        }
        ball(vec3f(.85,.365,.51),.365,vec3f(.98,1,1),2u);
    }
    if cfg.show_figure>0.{base_mesh();}
    return hit;
}
fn lighting(p:vec3f,n:vec3f)->vec3f{
    var l=vec3f(0.);
    let sun=normalize(vec3f(-.84,1,.48));
    if cfg.sun>0. && dot(n,sun)>0. && trace(p,sun).t>=1000.{
        l+=cfg.sun*dot(n,sun)*vec3f(1,.94,.85);
    }
    let lamp=vec3f(cfg.light.x*2.275,1.14+(.5-cfg.light.y)*2.275,1.5);
    let ray=normalize(p-lamp);
    let axis=normalize(vec3f(0,1,0)-lamp);
    let right=normalize(cross(axis,vec3f(0,1,0)));
    let uv=vec2f(dot(ray,right),-dot(ray,cross(right,axis)))/(1.5*dot(ray,axis))+.5;
    let cone=1.-smoothstep(.39,.5,length(uv-.5));
    if cfg.spot>0. && cone>0. && dot(ray,axis)>0. && dot(n,-ray)>0. && trace(p,-ray).t>=distance(lamp,p){
        let ij=vec2u(uv*256.);
        l+=vec3f(1,.72,.46)*cfg.spot*6.*mask[ij.y*256u+ij.x]*cone*dot(n,-ray)/dot(p-lamp,p-lamp);
    }
    return l;
}
fn radiance(start:vec3f,dir:vec3f)->vec3f{
    var origin=start;var ray=dir;
    var light=vec3f(0);var weight=vec3f(1);
    var diffuse=0.;
    for(var i=0;i<18;i++){
        let h=trace(origin,ray);
        if h.t>=1000.{light+=weight*cfg.sky*vec3f(.68,.82,1.);break;}
        let p=origin+h.t*ray;
        weight*=h.color;
        if h.kind>0u{
            let entering=dot(h.n,ray)<0.;
            let n=select(-h.n,h.n,entering);
            let transmitted=refract(ray,n,select(1.5,1./1.5,entering));
            let fresnel=.04+.96*pow(1.-clamp(dot(-ray,n),0.,1.),5.);
            if h.kind==1u || length(transmitted)<.1 || random()<fresnel{
                ray=reflect(ray,n);
            }else{ray=transmitted;}
            origin=p+.001*ray;
            continue;
        }
        origin=p+h.n*.0005;
        light+=weight*lighting(origin,h.n);
        let z=2.*random()-1.;
        let phi=6.283185*random();
        let r=sqrt(1.-z*z);
        ray=normalize(h.n+vec3f(r*cos(phi),r*sin(phi),z));
        if diffuse>=cfg.depth{
            if trace(origin,ray).t>=1000.{light+=weight*cfg.sky*vec3f(.68,.82,1.);}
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
