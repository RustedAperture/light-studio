fn emitter_cosine(lamp:Lamp,ray:vec3f)->f32{
    let c=dot(ray,lamp.axis.xyz);
    return select(c,abs(c),lamp.axis.w>0.);
}

fn sunlight()->vec3f{
    let axis=cfg.sun_direction.xyz;
    if cfg.sun.w==0.{return axis;}
    let u=normalize(cross(axis,select(vec3f(0,0,1),vec3f(1,0,0),abs(axis.z)>.99)));
    let v=cross(axis,u);
    let r=sqrt(random())*cfg.sun.w;
    let angle=6.283185*random();
    return sqrt(1.-r*r)*axis+r*(cos(angle)*u+sin(angle)*v);
}
fn spot_factor(lamp:Lamp,i:u32,ray:vec3f,forward:f32)->f32{
    return spot_profile(lamp,i,ray/(forward*lamp.position.w));
}

fn spot_profile(lamp:Lamp,i:u32,offset:vec3f)->f32{
    let p=vec2f(dot(offset,lamp.horizontal.xyz),dot(offset,lamp.vertical.xyz));
    let edge=mix(.78,1.,lamp.sharpness);
    var cone=select(0.,1.,length(p)<1.);
    if edge<1.{cone=1.-smoothstep(edge,1.,length(p));}
    let m=lamp.stencil;
    if cone<=0. || all(m.zw==vec2f(0.)){return cone;}
    let delta=p*.5-m.xy;
    let uv=vec2f(dot(delta,m.zw),dot(delta,vec2f(m.w,-m.z)))+.5;
    if any(uv<vec2f(0.)) || any(uv>=vec2f(1.)){return 0.;}
    let ij=vec2u(uv*256.);
    return cone*mask[i*65536u+ij.y*256u+ij.x];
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

// Source visibility only affects the primary ray.
fn source_hit(origin:vec3f,ray:vec3f,limit:f32,is_primary:bool,bsdf_pdf:f32)->vec4f{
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
            if t>.0001 && t<nearest.w{
                let emission=INV_PI*lamp.power.rgb*point_profile(lamp,chord/r)/(r*r);
                nearest=vec4f(emission*mis(bsdf_pdf,select(0.,lamp_pdf(lamp,origin,t,1.),bsdf_pdf>0.)),t);
            }
            continue;
        }
        let signed_cos=dot(-ray,lamp.axis.xyz);
        let forward=select(signed_cos,abs(signed_cos),lamp.axis.w>0.);
        if forward<=1e-5{continue;}
        let t=dot(origin-lamp.position.xyz,lamp.axis.xyz)/signed_cos;
        if t<=.0001 || t>=nearest.w{continue;}
        let p=origin+t*ray;
        var area=panel_area(lamp);
        let spot=lamp.position.w>0.;
        if spot {
            let r=lamp.power.w;
            if r<=0. || distance(p,lamp.position.xyz)>r{continue;}
            area=3.141593*r*r;
        }
        let factor=lamp_factor(lamp,i,p,ray,forward);
        if factor>0.{
            nearest=vec4f(lamp.power.rgb*(factor/(area*forward))*mis(bsdf_pdf,select(0.,lamp_pdf(lamp,origin,t,forward),bsdf_pdf>0.)),t);
        }
    }
    return nearest;
}


// Each coarse entry stores a cumulative probability and the optional
// address of a finer distribution over a bright tile.
fn sky_mass(base:u32,stride:u32,i:u32)->f32{
    let top=bitcast<f32>(pictures[base+i*stride]);
    if i==0u{return top;}
    return top-bitcast<f32>(pictures[base+(i-1u)*stride]);
}
fn sky_pick(base:u32,stride:u32,count:u32,u:f32)->u32{
    var lo=0u;
    var hi=count-1u;
    // Only the coarse distribution has a table of search bounds.
    if stride==2u{
        let bin=min(u32(u*f32(SKY_BINS)),SKY_BINS-1u);
        let bounds=base+2u*count+bin;
        lo=pictures[bounds];
        hi=pictures[bounds+1u];
    }
    while lo<hi{
        let mid=(lo+hi)/2u;
        if bitcast<f32>(pictures[base+stride*mid])<=u{lo=mid+1u;}else{hi=mid;}
    }
    return lo;
}
struct SkyPatch{pos:vec2u,span:vec2u,pdf:f32}
fn sky_patch(subpixel:vec2u,u:f32)->SkyPatch{
    let size=vec2u(pictures[0],pictures[1]);
    let tiles=(size+7u)/8u;
    let base=2u+size.x*size.y;
    let pixel=subpixel/4u;
    var tile=(pixel.y/8u)*tiles.x+pixel.x/8u;
    let is_sampling=u>=0.;
    if is_sampling{tile=sky_pick(base,2u,tiles.x*tiles.y,u);}
    var pos=8u*vec2u(tile%tiles.x,tile/tiles.x);
    var span=min(size-pos,vec2u(8));
    var mass=sky_mass(base,2u,tile);
    let address=pictures[base+tile*2u+1u];
    let detail=address&0x7fffffffu;
    let scale=select(1u,4u,address>>31u!=0u);
    pos*=scale;
    span*=scale;
    if detail!=0u{
        var i=0u;
        if is_sampling{
            // Reuse the position within this tile's CDF interval to select
            // a texel, so the entire distribution uses one stratified axis.
            let upper=bitcast<f32>(pictures[base+tile*2u]);
            let local=clamp(1.-(upper-u)/mass,0.,0.99999994);
            i=sky_pick(detail,1u,span.x*span.y,local);
        }
        else{let offset=subpixel/(4u/scale)-pos;i=offset.y*span.x+offset.x;}
        mass*=sky_mass(detail,1u,i);
        pos+=vec2u(i%span.x,i/span.x);
        span=vec2u(1);
    }
    pos*=4u/scale;
    span*=4u/scale;
    let pitch=3.141592654/f32(4u*size.y);
    let area=6.283185307*f32(span.x)/f32(4u*size.x)*2.*sin(pitch*(f32(pos.y)+0.5*f32(span.y)))*sin(0.5*pitch*f32(span.y));
    return SkyPatch(pos,span,mass/area);
}
fn sky_pdf(ray:vec3f)->f32{
    if pictures[0]==0u{return 0.;}
    let size=4u*vec2u(pictures[0],pictures[1]);
    return sky_patch(min(vec2u(sky_uv(ray)*vec2f(size)),size-1u),-1.).pdf;
}
struct SkySample{direction:vec3f,pdf:f32,uv:vec2f}
fn sample_sky()->SkySample{
    let q=sky_dimensions();
    let region=sky_patch(vec2u(0),q.z);
    let u=(f32(region.pos.x)+q.x*f32(region.span.x))/f32(4u*pictures[0]);
    let phi=(u-.5-cfg.sky_turn)*6.283185307;
    // Sample 1-cos(theta) from the nearer pole to avoid cancellation.
    let height=4u*pictures[1];
    let south=region.pos.y>=height/2u;
    let row=select(region.pos.y,height-region.pos.y-region.span.y,south);
    let ends=sin(vec2f(f32(row),f32(row+region.span.y))*(1.570796327/f32(height)));
    let d=2.*mix(ends.x*ends.x,ends.y*ends.y,q.y);
    let y=select(1.-d,d-1.,south);
    let r=sqrt(max(0.,d*(2.-d)));
    // Carry the chosen density to avoid reclassifying samples near texel boundaries.
    return SkySample(vec3f(sin(phi)*r,y,-cos(phi)*r),region.pdf,vec2f(u,atan2(r,y)*INV_PI));
}
fn lamp_pdf(lamp:Lamp,p:vec3f,dist:f32,forward:f32)->f32{
    let r=lamp.power.w;
    if lamp.position.w<0.{
        let ratio=r/distance(p,lamp.position.xyz);
        if r==0. || ratio>=1.{return 0.;}
        return (1.+sqrt(1.-ratio*ratio))/(6.283185307*ratio*ratio);
    }
    var area=3.14159265*r*r;
    if lamp.position.w==0.{
        area=panel_area(lamp);
        if lamp.sharpness>0.{
            let height=dot(p-lamp.position.xyz,lamp.axis.xyz);
            let cutoff=max(beam_edge(lamp).x,1e-9);
            area=min(area,3.14159265*height*height*(1.-cutoff)/cutoff);
        }
    }
    if area==0. || forward<=0.{return 0.;}
    return dist*dist/(area*forward);
}

@group(0) @binding(10) var<storage,read> emitters:array<vec4f>;

fn sample_area(row:vec4f)->vec3f{
    let id=u32(row.y);
    let uv=2.*vec2f(random(),random())-1.;
    if id==1u && cfg.corners>0.{
        let offset=1u+u32(emitters[0].y)+u32(row.z);
        let ab=emitters[offset];
        let c=emitters[offset+1u].xy;
        let q=mix(ab.xy,mix(ab.zw,c,random()),sqrt(random()));
        return vec3f(q.x,0.,q.y);
    }
    if id==1u{return vec3f(uv.x*cfg.floor_half.x,0.,uv.y*cfg.floor_half.y);}
    if id>=figure_id(0u){
        let figure=cfg.figures[id-figure_id(0u)];
        let i=u32(figure.root)+u32(row.z);
        let u=sqrt(random());
        let v=random();
        let point=(1.-u)*mannequin[i].xyz+u*mix(mannequin[i+2u].xyz,mannequin[i+4u].xyz,v);
        return figure.placement.xyz+point*figure.placement.w;
    }
    let shape=shapes[id-2u];
    let r=shape.half_size;
    if shape.kind==3.{return shape.center+uv.x*r.x*shape.u.xyz+uv.y*r.y*shape.v.xyz;}
    if shape.kind==1.{return shape.center+r.x*sphere_direction();}
    let basis=mat3x3f(shape.u.xyz,shape.v.xyz,cross(shape.u.xyz,shape.v.xyz));
    let side=select(-1.,1.,random()<.5);
    if shape.kind==2.{
        let angle=6.283185307*random();
        var radius=r.x;
        var y=uv.y*r.y;
        if random()*(2.*r.y+r.x)<r.x{
            radius*=sqrt(random());
            y=side*r.y;
        }
        return shape.center+basis*vec3f(radius*cos(angle),y,radius*sin(angle));
    }
    let areas=r.yzx*r.zxy;
    let pick=random()*(areas.x+areas.y+areas.z);
    var point=vec3f(uv,side);
    if pick<areas.x{point=point.zxy;}
    else if pick<areas.x+areas.y{point=point.yzx;}
    return shape.center+basis*(r*point);
}

fn surface_pdf(emission:vec4f,dist:f32,cosine:f32)->f32{
    if cosine<=0. || emitters[0].x<=0.{return 0.;}
    let power=dot(emission.rgb,vec3f(.2126,.7152,.0722))*(1.+emission.w);
    return power/emitters[0].x*dist*dist/cosine;
}
fn direct_emission(path:CoatPath,p:vec3f,n:vec3f,v:vec3f,h:Hit,eta:f32,strength:f32,continues:bool)->vec3f{
    var hi=u32(emitters[0].y);
    if hi==0u || (h.kind!=0u && h.surface.w==0.){return vec3f(0.);}
    var lo=1u;
    let u=random()*emitters[0].x;
    while lo<hi{
        let mid=(lo+hi)/2u;
        if emitters[mid].x<=u{lo=mid+1u;}else{hi=mid;}
    }
    let row=emitters[lo];
    let delta=sample_area(row)-p;
    let dist=length(delta);
    if dist<.0001{return vec3f(0.);}
    let wi=delta/dist;
    let cosine=dot(n,wi);
    if cosine<=0.{return vec3f(0.);}
    let source=trace(p,wi);
    if object_id!=u32(row.y) || abs(source.t-dist)>.0005{return vec3f(0.);}
    let emitter=layers(object_id,source);
    let e=emitter.emission;
    let c=dot(-wi,face);
    let pdf=surface_pdf(e,dist,select(c,abs(c),e.w>0.));
    if pdf<=0.{return vec3f(0.);}
    let balance=mis(pdf,select(0.,reflection_pdf(h,n,v,wi,eta,strength),continues));
    return emitter.finish_options.z*coat_filter(path,cosine)*coated_emission(emitter,c)*response(h.surface,n,v,wi,h.kind,eta,strength)*(balance*cosine/pdf);
}

fn transmitted_lighting(path:CoatPath,p:vec3f,n:vec3f,g:vec3f,v:vec3f,h:Hit,eta:f32,strength:f32,medium:vec3f)->vec3f{
    var result=vec3f(0.);
    for(var i=0u;i<u32(cfg.lamp_count);i++){
        let lamp=cfg.lamps[i];
        if all(lamp.power.rgb==vec3f(0.)){continue;}
        let sample=direct_sample(lamp,p);
        let delta=sample.xyz-p;
        let dist=length(delta);
        if dist<=.0001 || dot(delta,g)>=0.{continue;}
        let wi=delta/dist;
        let forward=emitter_cosine(lamp,-wi);
        if lamp.position.w>=0. && forward<=0.{continue;}
        let bsdf=transmission_pdf(h,n,v,wi,eta,strength);
        if bsdf<=0.{continue;}
        let emission=sample.w*lamp_factor(lamp,i,sample.xyz,-wi,forward);
        if emission<=0. || is_blocked(p,wi,dist){continue;}
        let pdf=lamp_pdf(lamp,p,dist,forward);
        let balance=select(1.,mis(pdf,bsdf),pdf>0.);
        let throughput=eta*eta*smith(-dot(n,wi),h.surface.w*h.surface.w);
        result+=coat_filter(path,dot(n,wi))*lamp.power.rgb*absorption(medium,dist)*emission*throughput*bsdf*balance/(dist*dist);
    }
    return result;
}
