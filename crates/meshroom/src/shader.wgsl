struct View {
    view_proj: mat4x4<f32>,
    // Half the size of a point, in clip units per w.
    point: vec2<f32>,
    _pad: vec2<f32>,
    // Where the camera is, which also lights the meshes.
    eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Where in its point's quad, -1 to 1; 0 for lines.
    @location(1) corner: vec2<f32>,
}

// One quad for each point, a disc as upstream's `pointSprite`, as large on
// screen however far it is.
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
    return Out(clip, color, corners[index]);
}

@vertex
fn line_vs(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> Out {
    return Out(view.view_proj * vec4(position, 1.0), color, vec2(0.0));
}

@fragment
fn fs(input: Out) -> @location(0) vec4<f32> {
    if dot(input.corner, input.corner) > 1.0 {
        discard;
    }
    return input.color;
}

// How a mesh is drawn.
struct Mesh {
    // Its colour, and its opacity in `a`.
    color: vec4<f32>,
    // The colour of its edges.
    edge: vec4<f32>,
    // 0 shaded, 1 its normals as colours.
    mode: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(1) @binding(0) var<uniform> mesh: Mesh;

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

@vertex
fn mesh_vs(@location(0) position: vec3<f32>, @location(1) normal: vec4<f32>) -> MeshOut {
    return MeshOut(view.view_proj * vec4(position, 1.0), position, normal.xyz);
}

@fragment
fn mesh_fs(input: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let normal = normalize(input.normal);
    if mesh.mode == 1u {
        return vec4(normal * 0.5 + 0.5, mesh.color.a);
    }
    // Lit from the camera, on both sides: a reconstruction's triangles do not all face out.
    var facing = normal;
    if !front {
        facing = -normal;
    }
    let light = normalize(view.eye.xyz - input.world);
    let diffuse = max(dot(facing, light), 0.0);
    return vec4(mesh.color.rgb * (0.25 + 0.75 * diffuse), mesh.color.a);
}

// A mesh's own colours: those of its texture, times those of its points.
@group(2) @binding(0) var photo: texture_2d<f32>;
@group(2) @binding(1) var photo_sampler: sampler;

struct LookOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Lit where `a` is 1.
    @location(3) color: vec4<f32>,
}

@vertex
fn look_vs(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
) -> LookOut {
    return LookOut(view.view_proj * vec4(position, 1.0), position, normal.xyz, uv, color);
}

@fragment
fn look_fs(input: LookOut) -> @location(0) vec4<f32> {
    let light = normalize(view.eye.xyz - input.world);
    // From either side.
    let diffuse = abs(dot(normalize(input.normal), light));
    let lit = mix(1.0, 0.25 + 0.75 * diffuse, input.color.a);
    let color = textureSample(photo, photo_sampler, input.uv).rgb * input.color.rgb;
    return vec4(color * lit, mesh.color.a);
}

@fragment
fn wire_fs(input: MeshOut) -> @location(0) vec4<f32> {
    return mesh.edge;
}
