//! Unwrapping a mesh by its shape alone, for `--unwrapMethod LSCM` and `ABF`: upstream hands
//! the mesh to Geogram, which cuts it into charts, flattens each and packs them into one
//! square. Here `uvunwrap` does the same, with a least-squares conformal flattening.

use nalgebra::Vector2;
use uvunwrap::{Density, MeshInput, Options};

use crate::TexturedMesh;

#[derive(Debug, thiserror::Error)]
pub enum UnwrapError {
    #[error("unwrapping failed: {0}")]
    Unwrap(#[from] uvunwrap::Error),
}

/// Gives the triangles texture coordinates from charts of their own, cut and flattened to
/// keep angles and areas, packed into pages of `side` texels with `gutter` texels between
/// charts. Each page is an atlas. Returns the number of charts.
///
/// The triangles keep their order and orientation; points get as many texture coordinates
/// as the charts they are in.
pub fn unwrap_charts(
    mesh: &mut TexturedMesh,
    side: u32,
    gutter: u32,
) -> Result<usize, UnwrapError> {
    let points: Vec<[f32; 3]> = mesh
        .mesh
        .points
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let indices: Vec<u32> = mesh.mesh.triangles.iter().flatten().copied().collect();
    let options = Options {
        padding: gutter.max(1),
        density: Density::Auto {
            page_size: side.max(2 * gutter + 1),
        },
        ..Options::default()
    };
    let atlas = uvunwrap::generate(&[MeshInput::new(&points, &indices)], &options)?;
    let output = &atlas.meshes[0];

    // A page is cropped to the rows it uses: the texture is square, so v is scaled to it.
    // Row 0 of the image is the top, and v of the OBJ file grows upwards.
    let height_share = f64::from(atlas.height) / f64::from(atlas.width);
    mesh.uvs = output
        .vertices
        .iter()
        .map(|v| Vector2::new(f64::from(v.uv[0]), 1.0 - f64::from(v.uv[1]) * height_share))
        .collect();
    let corners = output.indices.as_chunks::<3>().0;
    mesh.triangle_uvs = corners.to_vec();
    // A triangle is in the page of its first corner that has one; those with none (degenerate
    // ones) go in the first.
    mesh.triangle_atlas = corners
        .iter()
        .map(|c| {
            c.iter()
                .find_map(|&i| output.vertices[i as usize].page)
                .unwrap_or(0) as i32
        })
        .collect();
    mesh.atlas_count = atlas.page_count.max(1) as usize;
    Ok(atlas.chart_count as usize)
}

#[cfg(test)]
#[path = "../tests/unit/unwrap.rs"]
mod tests;
