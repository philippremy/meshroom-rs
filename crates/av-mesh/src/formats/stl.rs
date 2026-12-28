//! STL: binary, or text as Assimp writes it; read through `stl_io`.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::{Polygons, Scene, WriteOptions, face_normal, text_number};

/// Every triangle of the scene, as its three points.
fn triangles(scene: &Scene) -> impl Iterator<Item = [[f32; 3]; 3]> + '_ {
    scene.meshes.iter().flat_map(|mesh| {
        mesh.triangles.iter().map(|t| {
            [
                mesh.positions[t[0] as usize],
                mesh.positions[t[1] as usize],
                mesh.positions[t[2] as usize],
            ]
        })
    })
}

pub(super) fn write(path: &Path, scene: &Scene, options: WriteOptions) -> io::Result<()> {
    let mut file = BufWriter::new(File::create(path)?);
    if options.ascii {
        writeln!(file, "solid AssimpScene")?;
        for [a, b, c] in triangles(scene) {
            let n = face_normal(a, b, c);
            writeln!(
                file,
                " facet normal {} {} {}",
                text_number(n[0]),
                text_number(n[1]),
                text_number(n[2])
            )?;
            writeln!(file, "  outer loop")?;
            for v in [a, b, c] {
                writeln!(
                    file,
                    "  vertex {} {} {}",
                    text_number(v[0]),
                    text_number(v[1]),
                    text_number(v[2])
                )?;
            }
            writeln!(file, "  endloop")?;
            writeln!(file, " endfacet\n")?;
        }
        writeln!(file, "endsolid AssimpScene")?;
    } else {
        // Written by hand: `stl_io` wants the whole list at once, and a mesh can have millions.
        let count: usize = scene.meshes.iter().map(|m| m.triangles.len()).sum();
        let mut header = [0u8; 80];
        header[..11].copy_from_slice(b"AssimpScene");
        file.write_all(&header)?;
        file.write_all(&(count as u32).to_le_bytes())?;
        for [a, b, c] in triangles(scene) {
            for v in [face_normal(a, b, c), a, b, c].iter().flatten() {
                file.write_all(&v.to_le_bytes())?;
            }
            file.write_all(&[0, 0])?;
        }
    }
    file.flush()
}

pub(super) fn read(path: &Path) -> Result<Polygons, String> {
    let mut file = io::BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let mesh = stl_io::read_stl(&mut file).map_err(|e| e.to_string())?;
    Ok(Polygons {
        vertices: mesh.vertices.iter().map(|v| [v[0], v[1], v[2]]).collect(),
        faces: mesh.faces.iter().map(|f| f.vertices.to_vec()).collect(),
        look: Default::default(),
    })
}
