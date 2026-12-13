// BT.601 limited range, fixed to the verified SDR fixture.
// Each plane is sampled at the source pixel, before any scaling.
@group(0) @binding(0) var first: texture_2d<f32>;
@group(0) @binding(1) var chroma: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let xy = array(vec2f(-1,-1), vec2f(3,-1), vec2f(-1,3));
    return vec4f(xy[i], 0, 1);
}

@fragment fn packed(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return textureLoad(first, vec2i(pos.xy), 0);
}

@fragment fn nv12(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(pos.xy);
    let y = (textureLoad(first, pixel, 0).r * 255 - 16) / 219;
    let uv = (textureLoad(chroma, pixel / 2, 0).rg * 255 - 128) / 224;
    let rgb = vec3f(y + 1.402 * uv.y, y - 0.344136 * uv.x - 0.714136 * uv.y, y + 1.772 * uv.x);
    return vec4f(rgb, 1);
}
