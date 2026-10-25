struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    return output;
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    let low = rgb / 12.92;
    let high = pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, rgb <= vec3<f32>(0.04045));
}

fn to_target(color: vec4<f32>) -> vec4<f32> {
    if TARGET_SRGB {
        return vec4<f32>(srgb_to_linear(color.rgb), color.a);
    }
    return color;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return to_target(textureSample(image, image_sampler, input.uv) * input.color);
}

fn premultiplied_texel(position: vec2<i32>, last: vec2<i32>) -> vec4<f32> {
    let texel = textureLoad(image, clamp(position, vec2<i32>(0), last), 0);
    return vec4<f32>(texel.rgb * texel.a, texel.a);
}

// Sharp pixel-art sampling. Each output pixel samples its source texel centre
// unless it straddles a seam, where the blend spans exactly one output pixel.
// Blending is premultiplied so transparent (often black) texels add no fringe.
@fragment
fn fragment_sharp(input: VertexOutput) -> @location(0) vec4<f32> {
    let size = textureDimensions(image);
    let texel = input.uv * vec2<f32>(size);
    let footprint = max(fwidth(texel), vec2<f32>(1e-6));
    let seam = floor(texel + 0.5);
    let offset = clamp((texel - seam) / footprint, vec2<f32>(-0.5), vec2<f32>(0.5));
    let centre = seam + offset - 0.5;
    let base = floor(centre);
    let weight = centre - base;
    let origin = vec2<i32>(base);
    let last = vec2<i32>(size) - 1;
    let top = mix(
        premultiplied_texel(origin, last),
        premultiplied_texel(origin + vec2<i32>(1, 0), last),
        weight.x,
    );
    let bottom = mix(
        premultiplied_texel(origin + vec2<i32>(0, 1), last),
        premultiplied_texel(origin + vec2<i32>(1, 1), last),
        weight.x,
    );
    let blended = mix(top, bottom, weight.y);
    var straight = vec4<f32>(0.0);
    if blended.a > 0.0 {
        straight = vec4<f32>(blended.rgb / blended.a, blended.a);
    }
    return to_target(straight * input.color);
}
