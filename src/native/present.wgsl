struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn vertex(@builtin(vertex_index) i:u32)->Vertex {
    let uv=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Vertex(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
@group(0) @binding(0) var source:texture_2d<f32>;
@fragment fn fragment(input:Vertex)->@location(0) vec4f {
    let size=textureDimensions(source);
    return textureLoad(source,min(vec2u(input.uv*vec2f(size)),size-1u),0);
}
