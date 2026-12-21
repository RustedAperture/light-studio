fn triangle(i:u32,figure:Figure){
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
    shade_triangle(i,figure,t,u,w);
}
fn base_mesh(figure:Figure){
    var node=figure_root(figure);
    // Each posed copy keeps the source mesh's escape indices.
    let offset=u32(figure.offset);
    let end=u32(mannequin[node].w)+offset;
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
            for(var j=0u;j<u32(hi.w);j++){triangle(node+2+6*j,figure);}
        }
        node=u32(lo.w)+offset;
    }
}
fn figures(origin:vec3f,dir:vec3f){
    for(var i=0u;i<u32(cfg.figure_count);i++){
        let figure=cfg.figures[i];
        let scale=figure.placement.w;
        o=(origin-figure.placement.xyz)/scale;
        d=dir/scale;
        let previous=hit.t;
        base_mesh(figure);
        if hit.t<previous{object_id=figure_id(i);}
    }
}
