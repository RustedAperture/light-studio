fn fresnel(cosine:f32,eta:f32)->f32{
    if eta==1.{return 0.;}
    let c=clamp(cosine,0.,1.);
    let sin2=eta*eta*(1.-c*c);
    if sin2>=1.{return 1.;}
    let ct=sqrt(1.-sin2);
    let rs=(eta*c-ct)/(eta*c+ct);
    let rp=(c-eta*ct)/(c+eta*ct);
    return .5*(rs*rs+rp*rp);
}

fn reflection_probability(f:f32,strength:f32,sheet:bool)->f32{
    // At total internal reflection there is no transmission branch.
    if f>=1.{return 1.;}
    return strength*select(f,2.*f/(1.+f),sheet);
}

fn reflectance(tint:vec3f,cosine:f32)->vec3f{
    let base=mix(vec3f(.12),vec3f(1.),min(tint,vec3f(1.)));
    return mix(base,vec3f(1.),pow(1.-clamp(cosine,0.,1.),5.));
}

const INV_PI=0.31830988618;
// EON (2025), section 3. Rationalizing (1 - sin^3)/cos keeps grazing views finite.
fn fon_integral(c:f32)->f32{
    let s=sqrt(max(0.,1.-c*c));
    return INV_PI*s*(acos(c)-s*c+(2./3.)*(c*(1.+s+s*s)/(1.+s)-1.));
}

// BRDF scaled by pi.
fn diffuse_response(surface:vec4f,n:vec3f,v:vec3f,l:vec3f)->vec3f{
    let rho=surface.rgb;
    let r=surface.w;
    // HDR picture planes carry radiance values outside the albedo domain.
    if r==0. || any(rho>vec3f(1.)){return rho;}
    let cv=clamp(dot(n,v),0.,1.);
    let cl=clamp(dot(n,l),0.,1.);
    let tangent=dot(v,l)-cv*cl;
    let angular=select(tangent,tangent/max(1e-7,max(cv,cl)),tangent>0.);
    let k=.5-2.*INV_PI/3.;
    let b=2./3.-28.*INV_PI/15.;
    let a=1./(1.+k*r);
    let average=a*(1.+b*r);
    let multiple=rho*rho*average/(1.-rho*(1.-average));
    let loss=(k-fon_integral(cv))*(k-fon_integral(cl))/(k-b);
    return a*(rho*(1.+r*angular)+multiple*r*loss);
}

// Reciprocal stretch preserves the GGX slope area. Sampling and both densities
// must use the same tangent frame and the same projected masking width.
var<private> stretch:vec2f=vec2f(1.);
var<private> grain_angle:f32;
fn aspect(amount:f32)->vec2f{
    let ratio=sqrt(1.-.9*amount);
    return vec2f(1./ratio,ratio);
}
fn grain_frame(n:vec3f)->mat3x3f{
    let t=normalize(cross(n,select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>.99)));
    let u=cos(grain_angle)*t+sin(grain_angle)*cross(n,t);
    return mat3x3f(u,cross(n,u),n);
}
fn width_for(n:vec3f,v:vec3f,a:f32)->f32{
    if stretch.x==1.{return a;}
    let xy=(v*grain_frame(n)).xy;
    return a*length(xy*stretch)/max(1e-7,length(xy));
}
fn slope_squared(n:vec3f,m:vec3f)->f32{
    if stretch.x==1.{let s=cross(n,m);return dot(s,s);}
    let xy=(m*grain_frame(n)).xy/stretch;
    return dot(xy,xy);
}
fn response(surface:vec4f,n:vec3f,v:vec3f,l:vec3f,kind:u32,eta:f32,strength:f32)->vec3f{
    let rough=surface.w;
    if kind==0u{return diffuse_response(surface,n,v,l)*INV_PI;}
    let alpha=rough*rough;
    let nh=clamp(dot(n,normalize(v+l)),0.,1.);
    let den=slope_squared(n,normalize(v+l))+nh*nh*alpha*alpha;
    let nv=max(0.,dot(n,v));
    let nl=max(0.,dot(n,l));
    if nv<=0. || nl<=0. || alpha==0.{return vec3f(0);}
    let g=smith(nv,width_for(n,v,alpha))*smith(nl,width_for(n,l,alpha))/(4.*nv*nl);
    let spec=INV_PI*alpha*alpha*g/(den*den);
    if kind==1u{return reflectance(surface.rgb,dot(normalize(v+l),v))*spec;}
    let f=fresnel(dot(normalize(v+l),v),eta);
    return vec3f(reflection_probability(f,strength,kind==3u)*spec);
}

fn shading_normal(n:vec3f,g:vec3f,ray:vec3f)->vec3f{
    let oriented=select(n,-n,dot(g,n)<0.);
    return select(oriented,g,dot(oriented,ray)>=0.);
}

fn smith(c:f32,a:f32)->f32{
    return 2.*c/(c+sqrt(a*a+(1.-a*a)*c*c));
}

// Dupuy & Benyoub (2023), spherical cap in stretched tangent space.
fn cap_normal(n:vec3f,v:vec3f,a:f32,u:vec2f)->vec3f{
    if a==0.{return n;}
    let basis=grain_frame(n);
    let scale=vec3f(a*stretch,1.);
    let view=normalize(scale*(v*basis));
    let z=1.-u.x*(1.+view.z);
    let phi=6.283185307*u.y;
    let cap=vec3f(sqrt(max(0.,1.-z*z))*vec2f(cos(phi),sin(phi)),z);
    return basis*normalize(scale*(cap+view));
}

// Tokuyoshi & Eto (2024), eq. 6. The retained cap area rescales
// both the inverse density in throughput and the forward MIS density.
fn cap_fraction(c:f32,a:f32)->f32{
    let sin2=max(0.,1.-c*c);
    let span=1.+sqrt(sin2);
    let k=(1.-a*a)*span*span/(span*span+a*a*c*c);
    let length_v=sqrt(c*c+a*a*sin2);
    return (length_v+k*c)/(length_v+c);
}

struct SurfaceEvent {direction:vec3f, weight:f32, cosine:f32, crosses:bool}

fn sample_surface(h:Hit,ray:vec3f,n:vec3f,g:vec3f,eta:f32,strength:f32,is_camera:bool)->SurfaceEvent{
    let sheet=h.kind==3u;
    if h.kind>=2u && eta==1.{return SurfaceEvent(ray,1.,-dot(ray,n),true);}
    let a=h.surface.w*h.surface.w;
    var m=n;
    var fraction=1.;
    if a>0.{
        if h.kind==1u && stretch.x==1.{fraction=cap_fraction(max(0.,dot(n,-ray)),a);}
        m=cap_normal(n,-ray,a,vec2f(fraction*random(),random()));
    }
    let c=clamp(-dot(ray,m),0.,1.);
    var wi=reflect(ray,m);
    var crosses=false;
    if h.kind>=2u{
        let f=fresnel(c,eta);
        let probability=reflection_probability(f,strength,sheet);
        if probability<1. && random()>=probability{
            wi=select(refract(ray,m,eta),ray,sheet);
            crosses=true;
        }
    }
    let side=select(1.,-1.,crosses);
    let cosine=side*dot(wi,n);
    if cosine<=0. || side*dot(wi,g)<=0.{return SurfaceEvent(wi,0.,c,crosses);}
    // With visible normals and Fresnel branching, D, G1(view), branch
    // probability and the direction Jacobian cancel in f |cos| / pdf.
    var weight=fraction*select(smith(cosine,width_for(n,wi,a)),1.,sheet && crosses);
    if crosses && !sheet && is_camera {weight*=eta*eta;}
    return SurfaceEvent(normalize(wi),weight,c,crosses);
}

// EON section 4, listings 2–4. A uniform component covers directions
// outside the fitted clipped linearly transformed cosine (CLTC) lobe.
struct DiffuseLobe {
    frame:mat3x3f,
    transform:mat3x3f,
    uniform_weight:f32,
    area:f32,
}
fn diffuse_lobe(n:vec3f,v:vec3f,r:f32)->DiffuseLobe{
    let mu=clamp(dot(n,v),0.,1.);
    let a=1.+r*(.303392+mu*(.111709*mu-.518982)+r*(.335918*mu-.276266));
    let b=r*(1.15859*mu-1.16407+r*(.150815-.150105*mu))/(mu*mu*mu-1.43545);
    let c=1.+r*(.20013+mu*(.261777*mu-.506373));
    let d=r*(.540852+mu*(.475392*mu-1.01625))/(mu*(.0725628+mu)-1.0743);
    let matrix=mat3x3f(vec3f(a,0,d),vec3f(0,c,0),vec3f(b,0,1));
    var y=cross(n,v);
    if dot(y,y)<1e-10{y=cross(n,select(vec3f(0,0,1),vec3f(1,0,0),abs(n.z)>.99));}
    y=normalize(y);
    let frame=mat3x3f(cross(y,n),y,n);
    let mixture=pow(r,.1)*(.162925+mu*(-.372058+mu*(.538233-.290822*mu)));
    return DiffuseLobe(frame,matrix,mixture,.5*(1.+inverseSqrt(1.+d*d)));
}

fn diffuse_direction(lobe:DiffuseLobe,u:vec2f)->vec3f{
    let phi=6.283185307*u.y;
    let azimuth=vec2f(cos(phi),sin(phi));
    let p=lobe.uniform_weight;
    if u.x<p{
        let z=1.-u.x/p;
        return lobe.frame*vec3f(sqrt(max(0.,1.-z*z))*azimuth,z);
    }
    var disk=sqrt((u.x-p)/(1.-p))*azimuth;
    // The fitted shear changes sign very close to normal incidence.
    let edge=sqrt(max(0.,1.-disk.y*disk.y));
    disk.x=mix(select(-edge,edge,lobe.transform[0].z>0.),disk.x,lobe.area);
    let wh=vec3f(disk,sqrt(max(0.,1.-dot(disk,disk))));
    return normalize(lobe.frame*(lobe.transform*wh));
}

fn diffuse_pdf(lobe:DiffuseLobe,wi:vec3f)->f32{
    let m=lobe.transform;
    let local=wi*lobe.frame;
    if local.z<=0.{return 0.;}
    let adj=mat3x3f(cross(m[1],m[2]),cross(m[2],m[0]),cross(m[0],m[1]));
    let wh=local*adj;
    let jacobian=determinant(m)/dot(wh,wh);
    let density=max(0.,wh.z)*jacobian*jacobian/lobe.area;
    return INV_PI*mix(density,.5,lobe.uniform_weight);
}

// Density in solid angle, conditional on the selected material lobe.
fn reflection_pdf(h:Hit,n:vec3f,v:vec3f,l:vec3f,eta:f32,strength:f32)->f32{
    let nl=dot(n,l);
    let nv=dot(n,v);
    if nl<=0. || nv<=0.{return 0.;}
    if h.kind==0u{return diffuse_pdf(diffuse_lobe(n,v,h.surface.w),l);}
    let a=h.surface.w*h.surface.w;
    if a==0.{return 0.;}
    let m=normalize(v+l);
    let den=slope_squared(n,m)+pow(a*dot(n,m),2.);
    let f=fresnel(dot(m,v),eta);
    var branch=1.;
    if h.kind==1u{if stretch.x==1.{branch=1./cap_fraction(nv,a);}}
    else{branch=reflection_probability(f,strength,h.kind==3u);}
    return branch*smith(nv,width_for(n,v,a))*INV_PI*a*a/(4.*nv*den*den);
}

fn mis(pdf:f32,other:f32)->f32{
    if other<=0.{return 1.;}
    let ratio=other/max(pdf,1e-20);
    return 1./(1.+ratio*ratio);
}

@group(0) @binding(11) var albedo:texture_3d<f32>;
@group(0) @binding(12) var linear_sampler:sampler;

// Turquin (2019) sections 3.1–3.2. Transmission and reflection share
// one escape fraction. Thin sheets still use the virtual slab model.
fn compensation(h:Hit,cosine:f32,eta:f32,strength:f32)->vec3f{
    if h.kind==0u || h.kind==3u || h.surface.w==0. || (h.kind==2u && eta==1.){return vec3f(1.);}
    var z=0.;
    if h.kind==2u{
        let ior=max(eta,1./eta);
        z=31.+sign(eta-1.)*sqrt(288.*(ior-1.));
    }
    let uvw=(vec3f(64.*cosine,32.*h.surface.w,z)+.5)/vec3f(65,33,62);
    let e=textureSampleLevel(albedo,linear_sampler,uvw,0.).xy;
    let escape=clamp(mix(e.y,e.x,strength),.001,1.);
    var colour=vec3f(1.);
    if h.kind==1u{colour=reflectance(h.surface.rgb,1.);}
    return 1.+colour*(1./escape-1.);
}

// Walter et al. (2007), equations 16 and 17. The refraction half vector
// uses both indices. The direction Jacobian is |l.m| / (eta v.m + l.m)^2.
fn transmission_pdf(h:Hit,n:vec3f,v:vec3f,l:vec3f,eta:f32,strength:f32)->f32{
    let nv=dot(n,v);
    if h.kind!=2u || h.surface.w==0. || eta==1. || nv<=0. || dot(n,l)>=0.{return 0.;}
    let sum=eta*v+l;
    let length2=dot(sum,sum);
    if length2<=1e-16{return 0.;}
    let m=select(sum,-sum,dot(sum,n)<0.)*inverseSqrt(length2);
    let vm=dot(v,m);
    let lm=dot(l,m);
    if vm<=0. || lm>=0.{return 0.;}
    let f=fresnel(vm,eta);
    if f>=1.{return 0.;}
    let a=h.surface.w*h.surface.w;
    let den=slope_squared(n,m)+pow(a*dot(n,m),2.);
    let visible=smith(nv,a)*vm/nv*INV_PI*a*a/(den*den);
    return (1.-reflection_probability(f,strength,false))*visible*(-lm)/length2;
}
