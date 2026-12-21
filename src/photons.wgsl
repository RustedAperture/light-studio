// Offset both passes together to prevent a fixed grid in close-up views.
fn floor_grid(p:vec2f)->vec2f{
    let jitter=fract(cfg.sample_id*vec2f(.75487767,.56984029))-.5;
    return p*CELLS_PER_UNIT+cfg.grid_width*.5+jitter;
}
@group(0) @binding(8) var<storage,read_write> flux:array<atomic<u32>>;
fn cell(p:vec2u)->vec3f{
    let i=3u*(p.y*u32(cfg.grid_width)+p.x);
    return vec3f(f32(atomicLoad(&flux[i])),f32(atomicLoad(&flux[i+1u])),f32(atomicLoad(&flux[i+2u])))/65536.;
}
fn floor_flux(p:vec2f)->vec3f{
    let xy=floor_grid(p)-.5;
    let a=vec2u(xy);
    let t=fract(xy);
    return mix(mix(cell(a),cell(a+vec2u(1,0)),t.x),
               mix(cell(a+vec2u(0,1)),cell(a+vec2u(1)),t.x),t.y);
}

@compute @workgroup_size(64)
fn photons(@builtin(global_invocation_id) id:vec3u){
    seed=id.x+7919u+u32(cfg.sample_id)*1000003u;
    var slot=id.x%u32(cfg.finishes.w);
    var target_id=2u+u32(cfg.count);
    var center=vec3f(.85,.365,.51);
    var radius=.365;
    for(var i=0u;i<u32(cfg.count);i++){
        let shape=shapes[i];
        if shape.finish!=2. || shape.kind==3.{continue;}
        if slot==0u{
            center=shape.center;
            radius=select(length(shape.half_size),shape.half_size.x,shape.kind==1.);
            target_id=2u+i;
            break;
        }
        slot--;
    }

    if target_id==2u+u32(cfg.count){
        for(var i=0u;i<u32(cfg.figure_count);i++){
            let figure=cfg.figures[i];
            if figure.finish!=2.{continue;}
            if slot==0u{
                // The refitted root bounds include the current pose.
                let root=figure_root(figure);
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

    // Sample a disk for sunlight or the solid angle of the bounding
    // sphere for a local source. Reject rays intercepted by another solid.
    let first_light=select(0u,1u,all(cfg.sun.rgb==vec3f(0.)));
    let lights=u32(cfg.lamp_count)+1u-first_light;
    if lights==0u{return;}
    let choice=first_light+min(u32(random()*f32(lights)),lights-1u);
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
        var axis=select(delta/dist,vec3f(0,1,0),dist<=.0001);
        var spread=select(1.-sqrt(max(0.,1.-radius*radius/(dist*dist))),2.,dist<=radius);
        // All contributing rays lie in both cones. Sample the smaller one.
        let beam=1.-select(sqrt(beam_edge(lamp).x),inverseSqrt(1.+lamp.position.w*lamp.position.w),lamp.position.w>0.);
        if lamp.position.w>=0. && beam<spread{
            axis=lamp.axis.xyz;
            spread=beam;
        }
        let u=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
        let c=1.-spread*random();
        ray=normalize(axis*c+sqrt(max(0.,1.-c*c))*(cos(phi)*u+sin(phi)*cross(axis,u)));
        let forward=dot(ray,lamp.axis.xyz);
        if lamp.position.w>=0. && forward<=0.{return;}
        var factor=lamp_factor(lamp,choice-1u,origin,ray,forward);
        if lamp.position.w<0. && lamp.power.w>0.{
            // Uniform surface sampling covers four projected disc areas.
            let mu=dot((origin-lamp.position.xyz)/lamp.power.w,ray);
            if mu<=0.{return;}
            factor=4.*mu*point_profile(lamp,mu);
        }
        power=lamp.power.rgb*(factor*6.283185*spread);
    }
    if all(power==vec3f(0.)){return;}
    power*=f32(lights)*cfg.finishes.w*(CELLS_PER_UNIT*CELLS_PER_UNIT)/cfg.finishes.z;
    var media:Media;
    media.current=AIR;
    var first=true;
    for(var depth=0u;depth<MAX_STEPS;depth++){
        var h=trace(origin,ray);
        if h.t>=1000.{return;}
        let p=origin+h.t*ray;
        power*=absorption(media.current.rgb,h.t);
        let layer=layers(object_id,h);
        h.surface.w=coated_roughness(layer,h.surface.w);
        let strength=gloss(layer,h.surface.w);
        if h.kind>=2u{power*=transmission_fraction(layer,h,dot(h.n,ray));}
        if h.kind==3u{
            let cosine=abs(dot(h.n,ray));
            let eta=media.current.w/h.ior;
            let f=fresnel(cosine,eta);
            power*=sheet_filter(h,layer,cosine,eta)*(1.-strength*2.*f/(1.+f));
            origin=p+ray*.0005;
            continue;
        }
        if first && object_id!=target_id{return;}
        first=false;
        if object_id==1u{
            let grid=floor_grid(p.xz);
            if any(grid<vec2f(0.)) || any(grid>=vec2f(cfg.grid_width)){return;}
            let xy=vec2u(grid);
            let j=3u*(xy.y*u32(cfg.grid_width)+xy.x);
            let value=vec3u(min(power*65536.,vec3f(16777216.)));
            atomicAdd(&flux[j],value.r);
            atomicAdd(&flux[j+1u],value.g);
            atomicAdd(&flux[j+2u],value.b);
            return;
        }
        if h.kind!=2u{return;}
        let entering=dot(h.n,ray)<0.;
        let outward=select(-h.n,h.n,entering);
        let n=optical_normal(outward,ray,h.surface.w);
        let b=boundary(&media,h,object_id,entering);
        let eta=b.eta;
        let transmitted=refract(ray,n,eta);
        if dot(transmitted,outward)>=0.{
            ray=reflect(ray,n);
            origin=p+.0005*outward;
        }else{
            power*=1.-strength*fresnel(dot(-ray,n),eta);
            cross_surface(&media,b,object_id,entering);
            ray=normalize(transmitted);
            origin=p-.0005*outward;
        }
    }
}
