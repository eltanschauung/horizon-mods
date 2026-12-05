fn pipeline_fragment(input: PipelineInput) -> vec4<f32> {
    let uv = clamp(input.uv, vec2<f32>(0.0), vec2<f32>(0.999999));
    let color = pipeline_texture(uv) * input.color;
    // Same hurt texel and blend as vanilla OverlayTexture; keep the sprite alpha.
    return vec4<f32>(mix(vec3<f32>(1.0, 0.0, 0.0), color.rgb, 178.0 / 255.0), color.a);
}
