struct View {
    view_proj: mat4x4<f32>,
    // Half the size of a point, in clip units per w.
    point: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

// One quad for each point.
@vertex
fn point_vs(
    @builtin(vertex_index) index: u32,
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
) -> Out {
    var corners = array<vec2<f32>, 4>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0));
    var clip = view.view_proj * vec4(position, 1.0);
    clip = vec4(clip.xy + corners[index] * view.point * clip.w, clip.zw);
    return Out(clip, color);
}

@vertex
fn line_vs(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> Out {
    return Out(view.view_proj * vec4(position, 1.0), color);
}

@fragment
fn fs(input: Out) -> @location(0) vec4<f32> {
    return input.color;
}
