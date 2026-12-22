@group(0) @binding(14) var old_paths:texture_2d_array<u32>;
@group(0) @binding(15) var new_paths:texture_storage_2d_array<rg32uint,write>;
struct PathReservoir {key:u32,score:f32,total:f32}
fn path_hash(value:u32)->u32{
    var x=(value^(value>>16u))*0x7feb352du;
    x=(x^(x>>15u))*0x846ca68bu;
    return x^(x>>16u);
}

// GRIS random replay shifts the seed, with unit Jacobian. A dark path
// needs positive support because its neighbour may see a light instead.
fn update_path(r:ptr<function,PathReservoir>,key:u32,value:vec3f,weight:f32,u:f32){
    let luminance=max(0.,dot(value,vec3f(.2126,.7152,.0722)));
    let score=1.+0.5*(luminance/(1.+luminance));
    let mass=score*weight;
    (*r).total+=mass;
    if u*(*r).total<mass{
        (*r).key=key;
        (*r).score=score;
    }
}

// Join an emitter subpath to the diffuse camera vertex at every possible
// exterior reflection or exit. Delta transmission has no finite connection PDF.
fn connect_light(path:CoatPath,p:vec3f,n:vec3f,view:vec3f,surface:Hit)->vec3f{
    let id=u32(cfg.connection_id);
    let shape=shapes[id-2u];
    let radius=select(length(shape.half_size),shape.half_size.x,shape.kind==1.);
    let source=launch_light(shape.center,radius);
    var power=source.power;
    if all(power==vec3f(0.)){return vec3f(0.);}
    var origin=source.origin;
    var ray=source.direction;
    var result=vec3f(0.);
    let m=shape.layer;
    let medium=glass(id);
    for(var i=0u;i<MAX_STEPS;i++){
        var h=trace(origin,ray);
        if object_id!=id{break;}
        let entering=dot(face,ray)<0.;
        if entering!=(i==0u){break;}
        let g=select(-face,face,entering);
        let x=origin+h.t*ray;
        let eta=select(medium.w,1./medium.w,entering);
        h.surface.w=coated_roughness(m,h.surface.w,m.coat_optics.w);
        let coat=coat_path(m,-dot(ray,g),!entering,false);
        power*=compensation(h,-dot(g,ray),eta,m.specular);
        if entering{power*=transmission_fraction(m,h,dot(face,ray));}
        else{power*=absorption(medium.rgb,h.t);}
        let delta=p-x;
        let d2=dot(delta,delta);
        if d2<1e-8{break;}
        let w=delta*inverseSqrt(d2);
        let cosine=dot(n,-w);
        let mu=dot(g,w);
        if cosine>0. && select(-mu,mu,entering)>0.{
            // In light transport mode f*cos is the VNDF density times G1.
            // The receiver cosine and inverse square convert to area measure.
            var density=0.;
            if entering{density=reflection_pdf(h,g,-ray,w,eta,m.specular);}
            else{density=transmission_pdf(h,g,-ray,w,eta,m.specular);}
            let factor=density*smith(abs(mu),h.surface.w*h.surface.w)*cosine/d2;
            if factor>0.{
                let visible=visibility(p,-w,sqrt(d2)-.0005,false);
                result+=power*coat_filter(coat,mu)*visible*coat_filter(path,cosine)
                    *response(surface.surface,n,view,-w,0u,1.,1.)*factor;
            }
        }
        let event=sample_surface(h,ray,g,g,eta,m.specular,false);
        if event.weight==0. || event.crosses!=entering{break;}
        power*=event.weight*coat_filter(coat,dot(g,event.direction));
        origin=x+select(.0005,-.0005,entering)*g;
        ray=event.direction;
    }
    return result;
}

fn projected_diffuse(surface:vec4f,geometric:vec3f,n:vec3f,view:vec3f,wi:vec3f)->vec3f{
    // Photon density includes the geometric incidence cosine. Camera
    // transport uses the shading cosine instead (Veach, section 5.3).
    let incident=dot(geometric,wi);
    let shading=dot(n,wi);
    if incident<=0. || shading<=0.{return vec3f(0.);}
    return diffuse_response(surface,n,view,wi)*(INV_PI*shading/incident);
}

// A specular interface cannot be connected to an arbitrary eye vertex.
// Continue to a diffuse hit and project that vertex onto the sensor instead.
fn project_light(slot:u32,h:Hit,m:Layers,p:vec3f,wi:vec3f,power:vec3f){
    let delta=p-cfg.camera.xyz;
    let z=dot(delta,cfg.forward.xyz);
    if z<=.0001{return;}
    let ortho=cfg.camera.w>0.;
    let span2=dot(cfg.right,cfg.right);
    let screen=dot(delta,cfg.right)*vec2f(1,0)-dot(delta,cfg.up)*vec2f(0,1);
    let pixel=cfg.sensor*.5+screen*cfg.sensor.y/(span2*select(z,1.,ortho));
    if any(pixel<vec2f(0.)) || any(pixel>=cfg.sensor){return;}
    let view=select(-normalize(delta),-cfg.forward.xyz,ortho);
    let geometric=select(-face,face,dot(face,view)>0.);
    let n=shading_normal(h.n,geometric,-view);
    let cv=dot(n,view);
    let path=coat_path(m,cv,false,false);
    let base=(1.-coat_fraction(m,cv,m.coat_optics.w))*(1.-m.reflectivity*m.specular)
            *(1.-m.specular*fresnel(cv,1./max(h.ior,1.)))*(1.-m.absorption);
    let diffuse=projected_diffuse(vec4f(h.surface.rgb,m.diffuse_roughness),geometric,n,view,wi);
    // Convert footprint on the film to area at the hit via dω=cos³θ dA.
    let area=span2/(cfg.sensor.y*cfg.sensor.y)*select(z*z*z/length(delta),1.,ortho);
    let radiance=power*base*diffuse*coat_filter(path,dot(n,wi))*abs(dot(face,view))/area;
    if !any(radiance>vec3f(0.)){return;}
    let cell=u32(cfg.grid_width)*u32(cfg.grid_width)+u32(pixel.y)*u32(cfg.sensor.x)+u32(pixel.x);
    let offset=photon_record(slot);
    let prev=atomicExchange(&flux[cell],slot+1u);
    atomicStore(&flux[offset],prev);
    for(var k=0u;k<3u;k++){
        atomicStore(&flux[offset+1u+k],bitcast<u32>(p[k]));
        atomicStore(&flux[offset+4u+k],bitcast<u32>(radiance[k]));
    }
}

fn sensor_light(index:u32)->vec3f{
    let width=u32(cfg.grid_width);
    var link=atomicLoad(&flux[width*width+index]);
    var total=0.;
    var chosen=0u;
    var value=vec3f(0.);
    seed=path_hash(index+u32(cfg.sample_id)*0x9e3779b9u);
    var earliest=3.402823e38;
    first_dimension=-1.;
    // Select among all light paths landing in this pixel before spending
    // one camera visibility ray. The estimator is a sum, not an average.
    while link!=0u{
        let base=photon_record(link-1u);
        link=atomicLoad(&flux[base]);
        let rgb=vec3f(photon_word(base+4u),photon_word(base+5u),photon_word(base+6u));
        let mass=max(rgb.r,max(rgb.g,rgb.b));
        total+=mass;
        // An exponential race makes selection independent of atomic insertion order.
        let u=(f32(path_hash(base^seed)>>9u)+.5)/8388608.;
        let arrival=-log(u)/mass;
        if arrival<earliest{
            earliest=arrival;
            chosen=base;
            value=rgb/mass;
        }
    }
    if total==0.{return vec3f(0.);}
    let p=vec3f(photon_word(chosen+1u),photon_word(chosen+2u),photon_word(chosen+3u));
    let delta=p-cfg.camera.xyz;
    let direction=select(normalize(delta),cfg.forward.xyz,cfg.camera.w>0.);
    let dist=dot(direction,delta);
    let eye=p-direction*dist;
    if is_blocked(eye,direction,dist-.0005) || source_hit(eye,direction,dist,true,0.).w<dist{return vec3f(0.);}
    return value*total;
}
