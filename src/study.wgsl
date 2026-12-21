struct Settings {
    light: vec2f, sun: f32, sky: f32,
    spot: f32, depth: f32, sample_id: f32, pose: f32,
    optics: f32,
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
const clay=vec3f(.76,.72,.66);
const joint=vec3f(.34,.30,.26);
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
fn limb(a:vec3f,b:vec3f,r:f32,col:vec3f){
    let axis=normalize(b-a);
    let v=o-a;
    let q=v-axis*dot(axis,v);
    let w=d-axis*dot(axis,d);
    let h=dot(q,w)*dot(q,w)-dot(w,w)*(dot(q,q)-r*r);
    if h>=0. && dot(w,w)>.000001{
        let t=(-dot(q,w)-sqrt(h))/dot(w,w);
        let y=dot(v+t*d,axis);
        if t>.0001 && t<hit.t && y>=0. && y<=distance(a,b){
            hit=Hit(t,normalize(q+t*w),col,0u);
        }
    }
    ball(a,r,col,0u);ball(b,r,col,0u);
}
fn figure(){
    limb(vec3f(0,1.83,0),vec3f(0,1.96,0),.154,clay);
    limb(vec3f(0,1.57,0),vec3f(0,1.74,0),.082,joint);
    limb(vec3f(-.087,1.48,0),vec3f(.087,1.48,0),.177,clay);
    limb(vec3f(0,1.18,0),vec3f(0,1.4,0),.16,clay);
    limb(vec3f(-.068,1.035,0),vec3f(.068,1.035,0),.145,clay);
    for(var i=0;i<2;i++){
        let s=f32(i)*2.-1.;
        let shoulder=vec3f(.274*s,1.52,0);
        let elbow=mix(vec3f(.63*s,1.52,0),vec3f(.51*s,1.33+.11*s,.13),cfg.pose);
        let hand=mix(vec3f(1.03*s,1.52,0),vec3f(.65*s,1.36+.47*s,.23),cfg.pose);
        ball(shoulder,.1,joint,0u);
        limb(mix(shoulder,elbow,.25),mix(shoulder,elbow,.8),.078,clay);
        ball(elbow,.071,joint,0u);
        limb(mix(elbow,hand,.15),mix(elbow,hand,.72),.065,clay);
        limb(mix(elbow,hand,.87),hand,.061,clay);
        let knee=vec3f(.16*s,.55,cfg.pose*(.07-.12*s));
        let foot=vec3f(s*(.19+.14*cfg.pose),.085,cfg.pose*(-.16*s));
        limb(vec3f(.121*s,.913,0),mix(knee,vec3f(.12*s,.95,0),.24),.103,clay);
        ball(knee,.088,joint,0u);
        limb(mix(knee,foot,.21),mix(knee,foot,.89),.081,clay);
        limb(foot,foot+vec3f(0,0,.156),.085,clay);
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
    if cfg.pose>0.{
        let p=o-vec3f(-1.24,.43,.41);
        let a=(-vec3f(.35,.43,.37)-p)/d;
        let b=(vec3f(.35,.43,.37)-p)/d;
        let lo=min(a,b);let hi=max(a,b);
        let t=max(lo.x,max(lo.y,lo.z));
        if t>.0001 && t<hit.t && t<min(hi.x,min(hi.y,hi.z)){
            hit=Hit(t,-sign(d)*step(vec3f(t),lo),vec3f(.86,.055,.023),0u);
        }
        ball(vec3f(-.63,.246,.61),.246,vec3f(.9),0u);
    }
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
    let delta=vec3f(0,1,0)-o;
    if length(cross(delta,d))<1.37{figure();}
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
    let ray=normalize(vec3f(uv*vec2f(3.25,-3.25),-5));
    var c=radiance(vec3f(0,1.14,5),ray);
    if cfg.sample_id>0.{c=mix(history[index].rgb,c,1./(cfg.sample_id+1.));}
    history[index]=vec4f(c,1);
    let mapped=pow(c/(c+.54),vec3f(1./2.2));
    textureStore(output,id.xy,vec4f(mapped,1));
}
