struct Settings {
    light: vec2f, sun: f32, sky: f32,
    spot: f32, depth: f32, sample_id: f32, pose: f32,
    optics: f32, procedural: f32, mesh_root: f32,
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
fn oval(center:vec3f, radii:vec3f){
    let v=(o-center)/radii;
    let w=d/radii;
    let a=dot(w,w);
    let b=dot(v,w);
    let h=b*b-a*(dot(v,v)-1.);
    if h<0.{return;}
    let t=(-b-sqrt(h))/a;
    if t>.0001 && t<hit.t{
        hit=Hit(t,normalize((v+t*w)/radii),clay,0u);
    }
}

// The side is tangent to both end spheres. Its contact rings are offset from the joints.
fn taper(a:vec3f,b:vec3f,ra:f32,rb:f32){
    let len=distance(a,b);
    let axis=(b-a)/len;
    let slope=(rb-ra)/len;
    let scale=1.-slope*slope;
    let v=o-a;
    let y=dot(axis,v);
    let dy=dot(axis,d);
    let q=v-y*axis;
    let w=d-dy*axis;
    let radius=ra+y*slope;
    let dr=dy*slope;
    let A=scale*dot(w,w)-dr*dr;
    let B=scale*dot(q,w)-radius*dr;
    let C=scale*dot(q,q)-radius*radius;
    let h=B*B-A*C;
    if h>=0. && abs(A)>.000001{
        let t=(-B-sqrt(h))/A;
        let along=y+t*dy;
        if t>.0001 && t<hit.t && along>=-ra*slope && along<=len-rb*slope{
            let n=scale*(q+t*w)-axis*slope*(radius+t*dr);
            hit=Hit(t,normalize(n),clay,0u);
        }
    }
    ball(a,ra,clay,0u);
    ball(b,rb,clay,0u);
}

const height=2.12;
const hip_y=height*.60;
fn figure(){
    let crown=height;
    oval(vec3f(0,crown-.119,0),vec3f(.095,.119,.112));
    oval(vec3f(0,crown-.175,.038),vec3f(.078,.093,.085));
    taper(vec3f(0,crown-.137,.116),vec3f(0,crown-.179,.137),.012,.017);
    taper(vec3f(0,1.76,-.016),vec3f(0,1.90,.005),.071,.056);

    oval(vec3f(0,1.628,-.007),vec3f(.209,.18,.124));
    oval(vec3f(0,1.49,0),vec3f(.153,.243,.107));
    oval(vec3f(0,hip_y+.013,-.01),vec3f(.183,.147,.125));
    for(var i=0;i<2;i++){
        let s=f32(i)*2.-1.;
        oval(vec3f(.091*s,crown-.156,.001),vec3f(.016,.036,.021));
        let shoulder=vec3f(.226*s,1.711,0);
        taper(vec3f(.031*s,1.754,-.019),shoulder,.067,.072);
        ball(shoulder,.087,clay,0u);

        let upper=normalize(mix(vec3f(s,0,0),vec3f(.229*s,-.201+.081*s,.131),cfg.pose));
        let elbow=shoulder+.358*upper;
        let arm=normalize(mix(vec3f(s,0,0),vec3f(.115*s,.03+.264*s,.109),cfg.pose));
        let wrist=elbow+.31*arm;
        taper(mix(shoulder,elbow,.21),mix(shoulder,elbow,.88),.064,.047);
        ball(elbow,.048,joint,0u);
        taper(elbow+.049*arm,elbow+.106*arm,.046,.052);
        taper(elbow+.106*arm,wrist-.025*arm,.052,.034);
        ball(wrist,.034,joint,0u);
        taper(wrist+.034*arm,wrist+.138*arm,.044,.032);
        taper(wrist+.04*arm+vec3f(0,0,.027),wrist+.089*arm+vec3f(0,0,.063),.021,.015);

        let hip=vec3f(.105*s,hip_y,0);
        let knee=vec3f((.107+.068*cfg.pose)*s,.659,.026+cfg.pose*(.073-.117*s));
        let ankle=vec3f(s*(.117+.17*cfg.pose),.116,cfg.pose*(-.14*s));
        let shin=normalize(ankle-knee);
        taper(hip,mix(hip,knee,.29),.092,.101);
        taper(mix(hip,knee,.29),mix(hip,knee,.923),.101,.065);
        ball(knee,.064,joint,0u);
        let calf=mix(knee,ankle,.325)-vec3f(0,0,.026);
        taper(knee+.054*shin,calf,.056,.071);
        taper(calf,ankle-.019*shin,.071,.043);
        ball(ankle,.047,joint,0u);
        let base=vec3f(ankle.x,0,ankle.z);
        oval(base+vec3f(0,.065,.005),vec3f(.055,.065,.082));
        oval(base+vec3f(.012*s,.049,.102),vec3f(.065,.049,.143));
    }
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
    if cfg.procedural>0.{
        if length(cross(delta,d))<1.37{figure();}
    }else{base_mesh();}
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
