// A 12 x 12 stage sampled at 64 cells per unit. Each frame adds an
// independent estimate to the same progressive average as the camera rays.
@group(0) @binding(8) var<storage,read_write> flux:array<atomic<u32>>;
fn cell(p:vec2u)->vec3f{
    let i=3u*(p.y*768u+p.x);
    return vec3f(f32(atomicLoad(&flux[i])),f32(atomicLoad(&flux[i+1u])),f32(atomicLoad(&flux[i+2u])))/65536.;
}
fn floor_flux(p:vec2f)->vec3f{
    let xy=p*64.+383.5;
    let a=vec2u(xy);
    let t=fract(xy);
    return mix(mix(cell(a),cell(a+vec2u(1,0)),t.x),
               mix(cell(a+vec2u(0,1)),cell(a+vec2u(1)),t.x),t.y);
}

@compute @workgroup_size(64)
fn photons(@builtin(global_invocation_id) id:vec3u){
    seed=id.x+7919u+u32(cfg.sample_id)*1000003u;
    var slot=id.x%u32(cfg.finishes.w);
    var index=u32(cfg.count);
    var center=vec3f(.85,.365,.51);
    var radius=.365;
    for(var i=0u;i<u32(cfg.count);i++){
        let shape=shapes[i];
        if shape.finish!=2. || shape.kind==3.{continue;}
        if slot==0u{
            center=shape.center;
            radius=select(length(shape.half_size),shape.half_size.x,shape.kind==1.);
            index=i;
            break;
        }
        slot--;
    }

    // Sample a disk for sunlight or the solid angle of the bounding
    // sphere for a local source. Reject rays intercepted by another solid.
    let lights=u32(cfg.lamp_count)+1u;
    let choice=min(u32(random()*f32(lights)),lights-1u);
    var power=vec3f(0.);
    var origin=vec3f(0.);
    var ray=vec3f(0.);
    let phi=6.283185*random();
    if choice==0u{
        ray=-sunlight();
        let u=normalize(cross(ray,select(vec3f(0,0,1),vec3f(1,0,0),abs(ray.z)>.99)));
        origin=center-20.*ray+radius*sqrt(random())*(u*cos(phi)+cross(ray,u)*sin(phi));
        power=cfg.sun.rgb*(3.141593*radius*radius);
    }else{
        let lamp=cfg.lamps[choice-1u];
        origin=sample_lamp(lamp);
        let delta=center-origin;
        let dist=max(length(delta),.0001);
        let axis=select(delta/dist,vec3f(0,1,0),dist<=.0001);
        let u=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
        let spread=select(1.-sqrt(max(0.,1.-radius*radius/(dist*dist))),2.,dist<=radius);
        let c=1.-spread*random();
        ray=normalize(axis*c+sqrt(max(0.,1.-c*c))*(cos(phi)*u+sin(phi)*cross(axis,u)));
        let forward=dot(ray,lamp.axis.xyz);
        if forward<=0.{return;}
        var factor=forward;
        if lamp.position.w>0.{factor=spot_factor(lamp,choice-1u,ray,forward);}
        power=lamp.power.rgb*(factor*6.283185*spread);
    }
    if all(power==vec3f(0.)){return;}
    power*=f32(lights)*cfg.finishes.w*4096./cfg.finishes.z;
    var medium=vec3f(1.);
    var first=true;
    for(var depth=0;depth<10;depth++){
        let h=trace(origin,ray);
        if h.t>=1000.{return;}
        let p=origin+h.t*ray;
        power*=absorption(medium,h.t);
        if h.kind==3u{
            let f=fresnel(abs(dot(h.n,ray)),1./h.ior);
            power*=h.surface.rgb*(1.-f)/(1.+f);
            origin=p+ray*.0005;
            continue;
        }
        if first && object_id!=index+2u{return;}
        first=false;
        if object_id==1u{
            if any(abs(p.xz)>=vec2f(6.)){return;}
            let xy=vec2u(p.xz*64.+384.);
            let j=3u*(xy.y*768u+xy.x);
            let value=vec3u(min(power*65536.,vec3f(16777216.)));
            atomicAdd(&flux[j],value.r);
            atomicAdd(&flux[j+1u],value.g);
            atomicAdd(&flux[j+2u],value.b);
            return;
        }
        if h.kind!=2u || object_id<2u{return;}
        let entering=dot(h.n,ray)<0.;
        let outward=select(-h.n,h.n,entering);
        let n=optical_normal(outward,ray,h.surface.w);
        let eta=select(h.ior,1./h.ior,entering);
        let transmitted=refract(ray,n,eta);
        if dot(transmitted,outward)>=0.{
            ray=reflect(ray,n);
            origin=p+.0005*outward;
        }else{
            power*=1.-fresnel(dot(-ray,n),eta);
            medium=select(vec3f(1.),h.surface.rgb,entering);
            ray=normalize(transmitted);
            origin=p-.0005*outward;
        }
    }
}
