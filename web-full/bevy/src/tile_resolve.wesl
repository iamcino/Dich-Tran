import bevy_pbr::render::forward_io::VertexOutput;
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var shaded: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var shaded_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var coverage: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var coverage_sampler: sampler;
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(coverage));
    let p = clamp(vec2<i32>(in.uv * vec2<f32>(size)), vec2<i32>(0), size - vec2<i32>(1));
    let alpha = textureLoad(coverage, p, 0).r;
    if alpha <= 0.0 { discard; }
    let hi = p * 2;
    let sum = textureLoad(shaded, hi, 0) + textureLoad(shaded, hi + vec2<i32>(1,0), 0)
        + textureLoad(shaded, hi + vec2<i32>(0,1), 0) + textureLoad(shaded, hi + vec2<i32>(1,1), 0);
    if sum.a <= 0.00001 { discard; }
    // LDR sRGB atlas samples decode to linear premultiplied color. The
    // source material was already tone-mapped; do not tone-map again.
    return vec4<f32>(clamp(sum.rgb / sum.a, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}
