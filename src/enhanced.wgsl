// The reservoir is conditional on the first diffuse vertex. Only the selected
// continuation runs through the remaining bounces, including the receiver's BSDF.
struct DiffusePath {
    surface:Hit, normal:vec3f, id:u32, direction:vec3f, key:u32, weight:f32,
}
struct Receiver {
    p:vec3f, n:vec3f, view:vec3f, roughness:f32,
}
var<private> selected_path:DiffusePath;
var<private> current_receiver:Receiver;

fn pack_unit(v:vec3f)->u32{
    let p=v.xy/(abs(v.x)+abs(v.y)+abs(v.z));
    return pack2x16snorm(select(p,(1.-abs(p.yx))*select(vec2f(-1.),vec2f(1.),p>=vec2f(0.)),v.z<0.));
}
fn unpack_unit(bits:u32)->vec3f{
    let p=unpack2x16snorm(bits);
    let z=1.-abs(p.x)-abs(p.y);
    return normalize(vec3f(p+select(vec2f(1.),vec2f(-1.),p>=vec2f(0.))*max(-z,0.),z));
}

fn store_diffuse(pixel:vec2u,colour:vec3f){
    let s=selected_path;
    if s.weight<=0. || !(s.weight<1e8) || !all(abs(colour)<vec3f(1e30)){
        textureStore(new_paths,pixel,0,vec4u(0u));return;
    }
    let a=current_receiver;
    let point=select(a.p+s.direction*s.surface.t,s.direction,s.surface.t>=1000.);
    let score=dot(max(colour,vec3f(0.)),vec3f(.2126,.7152,.0722));
    textureStore(new_paths,pixel,0,vec4u(s.key,bitcast<u32>(s.weight),0u,0u));
    textureStore(new_paths,pixel,1,vec4u(bitcast<vec2u>(a.p.xy),0u,0u));
    textureStore(new_paths,pixel,2,vec4u(bitcast<u32>(a.p.z),pack_unit(a.n),0u,0u));
    textureStore(new_paths,pixel,3,vec4u(pack_unit(a.view),pack2x16float(vec2f(a.roughness,score/(1.+score))),0u,0u));
    textureStore(new_paths,pixel,4,vec4u(bitcast<vec2u>(point.xy),0u,0u));
    textureStore(new_paths,pixel,5,vec4u(bitcast<u32>(point.z),u32(s.surface.t>=1000.),0u,0u));
}

// Reflection about a shared random tile centre is its own inverse. At image
// edges both out-of-bounds partners and temporal passes reuse the same pixel.
fn paired_pixel(pixel:vec2u,pass_id:u32)->vec2u{
    if pass_id%3u==0u{return pixel;}
    let hash=path_hash(pass_id);
    let offset=vec2u(hash,hash>>8u)&vec2u(7u);
    let partner=((pixel+offset)^vec2u(7u))-offset;
    return select(pixel,partner,all(partner<textureDimensions(old_paths)));
}

fn confidence(source:vec2u,key:u32)->f32{
    var duplicates=0.;
    var total=0.;
    for(var y=-2;y<=2;y++){
        for(var x=-2;x<=2;x++){
            let p=vec2i(source)+vec2i(x,y);
            if (x==0 && y==0) || any(vec2u(p)>=textureDimensions(old_paths)){continue;}
            let other=textureLoad(old_paths,p,0,0);
            duplicates+=f32(other.x==key && other.y!=0u);
            total+=1.;
        }
    }
    return mix(1.,.05,pow(duplicates/max(total,1.),.1));
}

fn candidate(p:vec3f,dir:vec3f,key:u32)->DiffusePath{
    let h=trace(p,dir);
    return DiffusePath(h,face,object_id,dir,key,1.);
}

// Convert each proposal to area measure on the same secondary surface.
// A cosine lobe bounds the reverse footprint for diffuse reconnections.
fn density(a:Receiver,dir:vec3f,t:f32,normal:vec3f)->f32{
    let pdf=diffuse_pdf(diffuse_lobe(a.n,a.view,a.roughness),dir);
    if t>=1000.{return pdf;}
    // Perspective pixels expand with axial depth and foreshorten off axis.
    // Orthographic pixels span a fixed world area at every depth.
    let depth=dot(a.p-cfg.camera.xyz,cfg.forward.xyz);
    let projected=select(depth*depth*max(0.,dot(-a.view,cfg.forward.xyz)),1.,cfg.camera.w>0.);
    let pitch=length(cfg.up)/f32(textureDimensions(old_paths).y);
    let primary=pitch*pitch*projected/max(.001,dot(a.n,a.view));
    let area=pdf*abs(dot(normal,dir))/(t*t);
    let reverse=INV_PI*max(0.,dot(a.n,dir))/(t*t);
    return select(area,0.,max(area,reverse)*primary>1.);
}

// Both proposals must see this vertex. Without the reverse visibility test
// a blocked neighbour would steal part of the fresh sample's MIS weight.
fn densities(a:Receiver,b:Receiver,s:DiffusePath,is_source_visible:bool)->vec2f{
    let t=s.surface.t;
    let pa=density(a,s.direction,t,s.normal);
    if pa<=0.{return vec2f(0.);}
    var dir=s.direction;
    var distance=1000.;
    if t<1000.{
        if s.surface.kind!=0u{return vec2f(0.);}
        let delta=a.p+t*dir-b.p;
        distance=length(delta);
        if distance<=.001{return vec2f(0.);}
        dir=delta/distance;
        if dot(dir,s.normal)*dot(s.direction,s.normal)<=0.{return vec2f(0.);}
    }
    let pb=density(b,dir,distance,s.normal);
    if pb<=0. || (!is_source_visible && is_blocked(b.p,dir,distance-.0002)){return vec2f(0.);}
    return vec2f(pa,pb)/(pa+pb);
}

fn resample_diffuse(p:vec3f,n:vec3f,v:vec3f,roughness:f32,dir:vec3f,key:u32)->DiffusePath{
    let a=Receiver(p,n,v,roughness);
    current_receiver=a;
    var fresh=candidate(p,dir,key);
    let pass_id=u32(cfg.sample_id);
    if pass_id%8u==0u{return fresh;}
    let size=textureDimensions(old_paths);
    let pixel=vec2u(sky_pixel%size.x,sky_pixel/size.x);
    let source=paired_pixel(pixel,pass_id);
    let path=textureLoad(old_paths,source,0,0);
    if path.y==0u{return fresh;}
    let packed=textureLoad(old_paths,source,2,0);
    let material=textureLoad(old_paths,source,3,0);
    let props=unpack2x16float(material.y);
    let b=Receiver(bitcast<vec3f>(vec3u(textureLoad(old_paths,source,1,0).xy,packed.x)),
                   unpack_unit(packed.y),unpack_unit(material.x),props.x);
    if dot(a.n,b.n)<.85 || distance(p,b.p)>.15{return fresh;}
    let cap=.6*confidence(source,path.x);
    let balance=densities(a,b,fresh,false);
    let fresh_mass=1.-cap*balance.y;
    fresh.weight=fresh_mass;
    let end=textureLoad(old_paths,source,5,0);
    let point=bitcast<vec3f>(vec3u(textureLoad(old_paths,source,4,0).xy,end.x));
    let delta=select(point-p,point,end.y!=0u);
    if dot(delta,n)<=0. || dot(delta,delta)<1e-6{return fresh;}
    var other=candidate(p,normalize(delta),path.x);
    if end.y!=0u{
        if other.surface.t<1000.{return fresh;}
    }else if abs(other.surface.t-length(delta))>.0002{return fresh;}
    let mass=cap*densities(a,b,other,true).x*bitcast<f32>(path.y);
    if mass<=0.{return fresh;}
    // A bounded brightness proxy changes the selection probability only.
    let score=1.+.5*props.y;
    let total=fresh_mass+score*mass;
    let u=f32(path_hash(sky_pixel^path_hash(pass_id+8427u))>>8u)/16777216.;
    if u*total<fresh_mass{fresh.weight=total;return fresh;}
    other.weight=total/score;
    return other;
}
