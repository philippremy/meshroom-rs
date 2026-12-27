// The 2D viewer's overlays: triangles in screen points, coloured, drawn into
// a transparent texture.

struct View {
    // Two over the size of the texture, in points.
    scale: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>) -> Out {
    let clip = vec2(position.x * view.scale.x - 1.0, 1.0 - position.y * view.scale.y);
    return Out(vec4(clip, 0.0, 1.0), color);
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return in.color;
}
