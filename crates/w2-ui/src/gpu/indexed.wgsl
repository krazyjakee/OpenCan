@group(0) @binding(0) var<storage, read> indices: array<u32>;
@group(0) @binding(1) var<storage, read> palette: array<u32>;
@group(0) @binding(2) var output: texture_storage_2d<rgba8unorm, write>;
struct Parameters { width: u32, height: u32, bits: u32, padding: u32 };
@group(0) @binding(3) var<uniform> parameters: Parameters;
@compute @workgroup_size(8,8)
fn expand(@builtin(global_invocation_id) position: vec3<u32>) {
    if position.x >= parameters.width || position.y >= parameters.height { return; }
    let pixel = position.y * parameters.width + position.x;
    let per_word = 32u / parameters.bits;
    let index = (indices[pixel / per_word] >> ((pixel % per_word) * parameters.bits)) & ((1u << parameters.bits)-1u);
    let rgba = palette[index];
    let channels = vec4<u32>(rgba & 255u, (rgba >> 8u) & 255u, (rgba >> 16u) & 255u, rgba >> 24u);
    textureStore(output, vec2<i32>(position.xy), vec4<f32>(channels) / 255.0);
}
