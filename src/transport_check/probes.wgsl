
@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id:vec3u,@builtin(num_workgroups) groups:vec3u){
    let params=history[id.y];
    let index=groups.y+id.y*groups.x*64u+id.x;
    if params.w == -6.{
        let g=vec3f(0,0,1);
        let n=vec3f(.6,0,.8);
        let wi=vec3f(params.x,0,params.y);
        let flux=max(0.,dot(g,wi));
        let diffuse=projected_diffuse(vec4f(1.,1.,1.,0.),g,n,g,wi);
        history[index]=vec4f(diffuse*flux/INV_PI,0.);
        return;
    }
    if params.w == -5.{
        let u=vec2f((f32(id.x)+.5)/4096.,f32(reverseBits(id.x))*2.3283064365386963e-10);
        let sample=dipole_sample(.1,params.y*vec3f(0,1,4),params.x,u);
        history[index]=vec4f(sample.weight,sample.radius);
        return;
    }
    if params.w == -4.{
        var layer:Layers;
        layer.coat=params.x;
        layer.coat_roughness=.7;
        history[index]=vec4f(coated_roughness(layer,.3,params.y));
        return;
    }
    if params.w == -3.{
        let primary=primary_sample(id.y,id.x);
        first_dimension=primary.z;
        history[index]=vec4f(primary.xy,random(),0.);
        return;
    }
    if params.w == -2.{
        let n=vec3f(0,0,1);
        let c=params.y;
        let v=vec3f(sqrt(1.-c*c),0,c);
        let h=Hit(0.,n,vec4f(1.),1u,1.,0.);
        seed=index*747796405u+2891336453u;
        let event=sample_surface(h,-n,n,n,1.,1.,true);
        let pdf=reflection_pdf(h,n,n,n,1.,1.);
        let surface=vec4f(.5,1.,1.,params.x);
        let lanes=groups.x*64u;
        let u=vec2f((f32(id.x)+.5)/f32(lanes),f32(reverseBits(id.x))*2.3283064365386963e-10);
        let mu=sqrt(u.x);
        let phi=6.283185307*u.y;
        let l=vec3f(sqrt(1.-mu*mu)*vec2f(cos(phi),sin(phi)),mu);
        let diffuse=response(surface,n,v,l,0u,1.,0.);
        history[index]=vec4f(diffuse.xy/INV_PI,select(0.,1.,event.weight>0.),pdf);
        let matte=Hit(0.,n,surface,0u,1.,0.);
        let sampled=diffuse_direction(diffuse_lobe(n,v,params.x),u);
        let density=reflection_pdf(matte,n,v,sampled,1.,0.);
        let throughput=response(surface,n,v,sampled,0u,1.,0.).y*sampled.z/density;
        let uniform=vec3f(sqrt(1.-u.x*u.x)*vec2f(cos(phi),sin(phi)),u.x);
        let mass=reflection_pdf(matte,n,v,uniform,1.,0.)*6.283185307;
        history[index+groups.y*lanes]=vec4f(throughput,mass,sampled.z,density);
        return;
    }
    if params.w<0.{
        let n=vec3f(0,0,1);
        let v=vec3f(sin(params.y),0.,cos(params.y));
        let l=reflect(-v,n);
        var h=Hit(0.,n,vec4f(1.,1.,1.,.5),2u,1.5,0.);
        let pdf=reflection_pdf(h,n,v,l,1.5,params.x);
        let value=response(h.surface,n,v,l,2u,1.5,params.x).x;
        h.surface.w=0.;
        seed=id.x;
        let event=sample_surface(h,-v,n,n,1.5,params.x,false);
        history[index]=vec4f(pdf,value,select(0.,1.,event.crosses),event.weight);
        return;
    }
    if params.w==0.{
        let normal=vec3f(0.,0.,1.);
        let diffuse=response(vec4f(.25,.5,.75,0.),normal,normal,normal,0u,1.,0.);
        let tir=fresnel(sqrt(.5),1.5);
        let f=fresnel(1.,2./3.);
        let sheet=2.*f/(1.+f);
        let reflected=response(vec4f(1.),normal,normal,normal,1u,1.,1.);
        history[index]=select(vec4f(diffuse,tir),vec4f(f,1.-sheet,reflected.x,absorption(vec3f(-.5),2.).x),id.x%2u==1u);
        return;
    }
    let eta=params.z;
    let n=vec3f(0,0,1);
    let ray=vec3f(sin(params.y),0.,-cos(params.y));
    let h=Hit(0.,n,vec4f(1.,1.,1.,params.x),select(1u,2u,eta>0.),1.5,0.);
    seed=index*747796405u+2891336453u;
    var sum=vec4f(0.);
    var grazing=vec2f(0.);
    for(var j=0u;j<u32(params.w);j++){
        let saved=seed;
        let photon=sample_surface(h,ray,n,n,eta,1.,false);
        seed=saved;
        let camera=sample_surface(h,ray,n,n,eta,1.,true);
        let scale=select(1.,eta*eta,photon.crosses);
        let error=abs(camera.weight-photon.weight*scale);
        let valid=error<=1e-5 && camera.crosses==photon.crosses && abs(length(photon.direction)-1.)<1e-5;
        let flux=select(vec2f(photon.weight,0.),vec2f(0.,photon.weight),photon.crosses);
        if abs(photon.direction.z)<.5{grazing+=flux;}
        sum+=vec4f(flux,select(1.,0.,valid),photon.weight);
    }
    history[index]=vec4f(sum.xy,grazing)/params.w;
    history[index+groups.y*groups.x*64u]=vec4f(sum.z,compensation(h,-ray.z,eta,1.).x,0.,0.);
}
