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
fn trace_mesh(figure:Figure,is_any_hit:bool){
    let old=hit.t;
    var node=u32(figure.root);
    // Each posed copy keeps the source mesh's escape indices.
    let offset=u32(figure.offset);
    let end=u32(mannequin[node].w)+offset;
    let inv=1./select(d,vec3f(1e-12),abs(d)<vec3f(1e-12));
    while node<end{
        // Let rays reach their next leaf before the workgroup runs the triangle tests.
        var lo:vec4f;
        var hi:vec4f;
        loop{
            lo=mannequin[node];
            hi=mannequin[node+1];
            let a=(lo.xyz-o)*inv;
            let b=(hi.xyz-o)*inv;
            let near=min(a,b);
            let far=max(a,b);
            if max(max(near.x,near.y),max(near.z,.0001))<=min(min(far.x,far.y),min(far.z,hit.t)){
                if hi.w!=0.{break;}
                node+=2u;
            }else{node=u32(lo.w)+offset;}
            if node>=end{return;}
        }
        // BVH leaves hold at most four triangles. Keep their original tie order.
        triangle(node+2,figure);
        if hi.w>=2.{triangle(node+8,figure);}
        if hi.w>=3.{triangle(node+14,figure);}
        if hi.w>=4.{triangle(node+20,figure);}
        if is_any_hit && hit.t<old{return;}
        node=u32(lo.w)+offset;
    }
}
