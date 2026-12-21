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
mod tests {
    use super::*;
    use crate::Mesh;
    use nalgebra::Vector3;

    /// A closed box of 12 triangles.
    fn cube() -> TexturedMesh {
        let points = (0..8)
            .map(|i| Vector3::new(f64::from(i & 1), f64::from((i >> 1) & 1), f64::from(i >> 2)))
            .collect();
        let triangles = vec![
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ];
        let count = 12;
        TexturedMesh {
            mesh: Mesh { points, triangles },
            uvs: Vec::new(),
            triangle_uvs: vec![[0; 3]; count],
            triangle_atlas: vec![0; count],
            atlas_count: 0,
        }
    }

    #[test]
    fn a_cube_is_cut_into_charts_inside_one_unit_square() {
        let mut mesh = cube();
        let charts = unwrap_charts(&mut mesh, 256, 2).expect("unwraps");
        assert!(charts >= 2);
        assert_eq!(mesh.atlas_count, 1);
        assert_eq!(mesh.triangle_uvs.len(), 12);
        assert!(
            mesh.uvs
                .iter()
                .all(|uv| (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y))
        );
        // No triangle is flat or turned over in the flattening: all have the same sign.
        let signs: Vec<f64> = mesh
            .triangle_uvs
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| mesh.uvs[i as usize]);
                (b - a).perp(&(c - a))
            })
            .collect();
        assert!(signs.iter().all(|&s| s > 0.0) || signs.iter().all(|&s| s < 0.0));
    }
}
