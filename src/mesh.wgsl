fn figures(origin:vec3f,dir:vec3f){
    for(var i=0u;i<u32(cfg.figure_count);i++){
        let figure=cfg.figures[i];
        let scale=figure.placement.w;
        o=(origin-figure.placement.xyz)/scale;
        d=dir/scale;
        let previous=hit.t;
        trace_mesh(figure);
        if hit.t<previous{object_id=figure_id(i);}
    }
}
