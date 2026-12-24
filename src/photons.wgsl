// Cell heads and path records share one binding. Zero terminates a list.
// The camera pass reads records only after all photon invocations finish.
@group(0) @binding(8) var<storage,read_write> flux:array<atomic<u32>>;
fn floor_grid(p:vec2f)->vec2f{
    return p*CELLS_PER_UNIT+cfg.grid_width*.5;
}
fn photon_record(path:u32)->u32{
    let width=u32(cfg.grid_width);
    return width*width+u32(cfg.sensor.x)*u32(cfg.sensor.y)+PHOTON_WORDS*path;
}
fn deposit(path:u32,p:vec2f,wi:vec3f,power:vec3f){
    let grid=floor_grid(p);
    if any(grid<vec2f(0.)) || any(grid>=vec2f(cfg.grid_width)){return;}
    let cell=vec2u(grid);
    let base=photon_record(path);
    let prev=atomicExchange(&flux[cell.y*u32(cfg.grid_width)+cell.x],path+1u);
    atomicStore(&flux[base],prev);
    atomicStore(&flux[base+1u],bitcast<u32>(p.x));
    atomicStore(&flux[base+2u],bitcast<u32>(p.y));
    atomicStore(&flux[base+3u],bitcast<u32>(wi.x));
    atomicStore(&flux[base+4u],bitcast<u32>(wi.z));
    atomicStore(&flux[base+5u],bitcast<u32>(power.x));
    atomicStore(&flux[base+6u],bitcast<u32>(power.y));
    atomicStore(&flux[base+7u],bitcast<u32>(power.z));
}
fn photon_word(i:u32)->f32{return bitcast<f32>(atomicLoad(&flux[i]));}

fn floor_radiance(path:CoatPath,p:vec2f,n:vec3f,view:vec3f,h:Hit)->vec3f{
    // The disk kernel 2(1-r²/R²)/(pi R²) integrates to one.
    let radius=cfg.photon_radius;
    let inv_area=CELLS_PER_UNIT*CELLS_PER_UNIT/(radius*radius);
    let width=u32(cfg.grid_width);
    let grid=floor_grid(p);
    let lo=vec2u(max(grid-radius,vec2f(0.)));
    let hi=min(vec2u(grid+radius),vec2u(width-1u));
    var result=vec3f(0.);
    for(var y=lo.y;y<=hi.y;y++){
        for(var x=lo.x;x<=hi.x;x++){
            var link=atomicLoad(&flux[y*width+x]);
            while link!=0u{
                let base=photon_record(link-1u);
                link=atomicLoad(&flux[base]);
                let delta=vec2f(photon_word(base+1u),photon_word(base+2u))-p;
                let kernel=1.-dot(delta,delta)*inv_area;
                if kernel<=0.{continue;}
                let t=vec2f(photon_word(base+3u),photon_word(base+4u));
                let wi=vec3f(t.x,sqrt(max(0.,1.-dot(t,t))),t.y);
                let power=vec3f(photon_word(base+5u),photon_word(base+6u),photon_word(base+7u));
                result+=coat_filter(path,dot(n,wi))*kernel*power*response(h.surface,n,view,wi,h.kind,1.,1.);
            }
        }
    }
    return result*(2.*INV_PI*inv_area);
}

@compute @workgroup_size(GROUP_SIZE)
fn photons(@builtin(global_invocation_id) id:vec3u,@builtin(local_invocation_index) idx:u32){
    media_lane=idx;
    seed=id.x+7919u+u32(cfg.sample_id)*1000003u;
    let targets=u32(cfg.finishes.w);
    // Cycle bands within each target, including when the target count is a multiple of three.
    sky_pixel=id.x/targets;
    var slot=id.x%targets;
    var target_id=2u+u32(cfg.count);
    var center=vec3f(.85,.365,.51);
    var radius=.365;
    if slot<u32(cfg.solid_count){
        let i=u32(shapes[slot].layer.solid_index);
        let shape=shapes[i];
        center=shape.center;
        radius=select(length(shape.half_size),shape.half_size.x,shape.kind==1.);
        target_id=2u+i;
    }else{slot-=u32(cfg.solid_count);}
    if target_id==2u+u32(cfg.count){
        for(var i=0u;i<u32(cfg.figure_count);i++){
            let figure=cfg.figures[i];
            if figure.finish!=2.{continue;}
            if slot==0u{
                // The refitted root bounds include the current pose.
                let root=u32(figure.root);
                let lo=mannequin[root].xyz;
                let hi=mannequin[root+1u].xyz;
                center=figure.placement.xyz+.5*(lo+hi)*figure.placement.w;
                radius=.5*length(hi-lo)*figure.placement.w;
                target_id=figure_id(i);
                break;
            }
            slot--;
        }
    }

    let source=launch_light(center,radius);
    var power=source.power;
    if all(power==vec3f(0.)){return;}
    var origin=source.origin;
    var ray=source.direction;
    // Round-robin targets can receive different path counts.
    let paths=(u32(cfg.finishes.z)+targets-1u-id.x%targets)/targets;
    power/=f32(paths);
    var media:Media;
    initialize_media(&media,origin,ray);
    var is_banded=false;
    var first=true;
    for(var depth=0u;depth<MAX_STEPS;depth++){
        var h=primary_trace(origin,ray);
        if media.count>0u{
            let volume=medium(medium_ids[media.count-1u][media_lane]).volume;
            if volume.z>0. && !is_banded{power*=band_weight();is_banded=true;}
            if volume.x>0.{
                let travel=scatter_distance(volume.x);
                if travel<h.t{
                    power*=absorption(media.current.rgb,travel);
                    origin+=ray*travel;
                    ray=phase_direction(ray,volume.y);
                    continue;
                }
            }
        }
        if h.t>=1000.{return;}
        let p=origin+h.t*ray;
        power*=absorption(media.current.rgb,h.t);
        let layer=layers(object_id,h);
        if layer.finish_options.z<1. && random()>=layer.finish_options.z{origin=p+.0005*ray;continue;}
        h.surface.w=coated_roughness(layer,h.surface.w,layer.coat_optics.w);
        let strength=layer.specular;
        if h.kind>=2u{power*=transmission_fraction(layer,h,dot(face,ray));}
        if h.kind!=3u{
            if first && object_id!=target_id{return;}
            first=false;
        }
        if is_floor_top(object_id,h) && h.kind!=3u && cfg.grid_width>2.{
            deposit(id.x,p.xz,-ray,power);
            return;
        }
        if h.kind<2u{
            if BIDIRECTIONAL && cfg.sensor.x>0. && h.kind==0u && layer.depth==0.{
                project_light(id.x,h,layer,p,-ray,power);
            }
            return;
        }
        let entering=dot(face,ray)<0.;
        let geometric=select(-face,face,entering);
        let outward=shading_normal(h.n,geometric,ray);
        var b=Boundary(media.current.w/h.ior,AIR,0u);
        if h.kind==2u{
            if layer.volume.z>0. && entering && !is_banded{
                power*=band_weight();is_banded=true;
            }
            b=boundary(&media,h,object_id,entering);
        }
        let event=sample_surface(h,ray,outward,geometric,b.eta,strength,false);
        if event.weight==0.{return;}
        let path=coat_path(layer,dot(outward,-ray),!entering && h.kind==2u,h.kind==3u);
        power*=coat_filter(path,dot(outward,event.direction))*event.weight*compensation(h,max(0.,dot(outward,-ray)),b.eta,strength);
        if event.crosses{
            if h.kind==3u {power*=sheet_filter(h,layer,event.cosine,b.eta);}
            else {cross_surface(&media,b,object_id,entering);}
        }
        ray=event.direction;
        origin=p+select(.0005,-.0005,event.crosses)*geometric;
    }
}


struct LightRay{origin:vec3f,direction:vec3f,power:vec3f}
fn launch_light(center:vec3f,radius:f32)->LightRay{
    // Sample a disk for sunlight or the solid angle of the bounding
    // sphere for a local source. Reject rays intercepted by another solid.
    let first_light=select(0u,1u,all(cfg.sun.rgb==vec3f(0.)));
    let lights=u32(cfg.lamp_count)+1u-first_light;
    if lights==0u{return LightRay();}
    let choice=first_light+min(u32(random()*f32(lights)),lights-1u);
    var power=vec3f(0.);
    var origin=vec3f(0.);
    var ray=vec3f(0.);
    let phi=6.283185*random();
    if choice==0u{
        ray=-sunlight();
        let u=normalize(cross(ray,select(vec3f(0,0,1),vec3f(1,0,0),abs(ray.z)>.99)));
        origin=center-20.*ray+radius*sqrt(random())*(u*cos(phi)+cross(ray,u)*sin(phi));
        power=cfg.sun.rgb*(3.141593*radius*radius)/dot(-ray,cfg.sun_direction);
    }else{
        let lamp=cfg.lamps[choice-1u];
        origin=sample_lamp(lamp);
        let delta=center-origin;
        let dist=max(length(delta),.0001);
        var axis=select(delta/dist,vec3f(0,1,0),dist<=.0001);
        var spread=select(1.-sqrt(max(0.,1.-radius*radius/(dist*dist))),2.,dist<=radius);
        // All contributing rays lie in both cones. Sample the smaller one.
        let beam=1.-select(sqrt(beam_edge(lamp).x),inverseSqrt(1.+lamp.position.w*lamp.position.w),lamp.position.w>0.);
        if lamp.axis.w==0. && lamp.position.w>=0. && beam<spread{
            axis=lamp.axis.xyz;
            spread=beam;
        }
        let u=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
        let c=1.-spread*random();
        ray=normalize(axis*c+sqrt(max(0.,1.-c*c))*(cos(phi)*u+sin(phi)*cross(axis,u)));
        let forward=emitter_cosine(lamp,ray);
        if lamp.position.w>=0. && forward<=0.{return LightRay();}
        var factor=lamp_factor(lamp,choice-1u,origin,ray,forward);
        if lamp.position.w<0. && lamp.power.w>0.{
            // Uniform surface sampling covers four projected disc areas.
            let mu=dot((origin-lamp.position.xyz)/lamp.power.w,ray);
            if mu<=0.{return LightRay();}
            factor=4.*mu*point_profile(lamp,mu);
        }
        power=lamp.power.rgb*(factor*6.283185*spread);
    }
    if all(power==vec3f(0.)){return LightRay();}
    return LightRay(origin,ray,power*f32(lights));
}
