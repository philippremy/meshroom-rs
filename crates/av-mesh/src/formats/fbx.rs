//! FBX (binary, version 7.4): written with `fbxcel`, read with `fbxcel-dom`.
//!
//! The file holds what Assimp's exporter puts in it for a textured or plain mesh, without its
//! animation and skeleton parts, which a mesh has none of: a model, its geometry and its
//! material for each mesh, and the colour texture of the material.
//!
//! Neither the colour texture nor the normals are in the geometry: the viewers that read FBX
//! shade without normals, and the texture is a file next to the mesh, as in the other formats.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Cursor, Seek, Write};
use std::path::Path;

use fbxcel::low::FbxVersion;
use fbxcel::tree::v7400::NodeHandle;
use fbxcel::writer::v7400::binary::{AttributesWriter, FbxFooter, Result as FbxResult, Writer};
use fbxcel_dom::any::AnyDocument;
use fbxcel_dom::v7400::object::TypedObjectHandle;
use fbxcel_dom::v7400::object::geometry::{MeshHandle, TypedGeometryHandle};

use crate::colored::{Look, NONE, Surface, byte, texture_file};

use super::{Polygons, Scene};

/// A node with the attributes `attributes` writes, and the children `children` writes.
fn node<W: Write + Seek>(
    writer: &mut Writer<W>,
    name: &str,
    attributes: impl FnOnce(&mut AttributesWriter<'_, W>) -> FbxResult<()>,
    children: impl FnOnce(&mut Writer<W>) -> FbxResult<()>,
) -> FbxResult<()> {
    {
        let mut attrs = writer.new_node(name)?;
        attributes(&mut attrs)?;
    }
    children(writer)?;
    writer.close_node()
}

/// A node with one integer, one string or the like, and no children.
fn leaf<W: Write + Seek>(
    writer: &mut Writer<W>,
    name: &str,
    attributes: impl FnOnce(&mut AttributesWriter<'_, W>) -> FbxResult<()>,
) -> FbxResult<()> {
    node(writer, name, attributes, |_| Ok(()))
}

/// A property of `Properties70`: name, type, label, flags and the values.
fn property<W: Write + Seek>(
    writer: &mut Writer<W>,
    name: &str,
    kind: &str,
    label: &str,
    flags: &str,
    values: &[f64],
) -> FbxResult<()> {
    leaf(writer, "P", |a| {
        a.append_string_direct(name)?;
        a.append_string_direct(kind)?;
        a.append_string_direct(label)?;
        a.append_string_direct(flags)?;
        for &v in values {
            a.append_f64(v)?;
        }
        Ok(())
    })
}

fn integer_property<W: Write + Seek>(
    writer: &mut Writer<W>,
    name: &str,
    kind: &str,
    value: i32,
) -> FbxResult<()> {
    leaf(writer, "P", |a| {
        a.append_string_direct(name)?;
        a.append_string_direct(kind)?;
        a.append_string_direct("Integer")?;
        a.append_string_direct("")?;
        a.append_i32(value)
    })
}

/// How FBX names an object: its name, a zero byte, 0x01 and its class.
fn object_name(name: &str, class: &str) -> String {
    format!("{name}\u{0}\u{1}{class}")
}

fn string<W: Write + Seek>(writer: &mut Writer<W>, name: &str, value: &str) -> FbxResult<()> {
    leaf(writer, name, |a| a.append_string_direct(value))
}

fn int<W: Write + Seek>(writer: &mut Writer<W>, name: &str, value: i32) -> FbxResult<()> {
    leaf(writer, name, |a| a.append_i32(value))
}

fn write_document<W: Write + Seek>(w: &mut Writer<W>, scene: &Scene) -> FbxResult<()> {
    const CREATOR: &str = "AliceVision (Rust)";
    node(
        w,
        "FBXHeaderExtension",
        |_| Ok(()),
        |w| {
            int(w, "FBXHeaderVersion", 1003)?;
            int(w, "FBXVersion", 7400)?;
            node(
                w,
                "CreationTimeStamp",
                |_| Ok(()),
                |w| {
                    for (name, value) in [
                        ("Version", 1000),
                        ("Year", 1970),
                        ("Month", 1),
                        ("Day", 1),
                        ("Hour", 0),
                        ("Minute", 0),
                        ("Second", 0),
                        ("Millisecond", 0),
                    ] {
                        int(w, name, value)?;
                    }
                    Ok(())
                },
            )?;
            string(w, "Creator", CREATOR)
        },
    )?;
    leaf(w, "FileId", |a| {
        a.append_binary_direct(&[
            0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b,
            0xfc, 0xf1,
        ])
    })?;
    string(w, "CreationTime", "1970-01-01 10:00:00:000")?;
    string(w, "Creator", CREATOR)?;

    node(
        w,
        "GlobalSettings",
        |_| Ok(()),
        |w| {
            int(w, "Version", 1000)?;
            node(
                w,
                "Properties70",
                |_| Ok(()),
                |w| {
                    for (name, value) in [
                        ("UpAxis", 1),
                        ("UpAxisSign", 1),
                        ("FrontAxis", 2),
                        ("FrontAxisSign", 1),
                        ("CoordAxis", 0),
                        ("CoordAxisSign", 1),
                        ("OriginalUpAxis", 1),
                        ("OriginalUpAxisSign", 1),
                    ] {
                        integer_property(w, name, "int", value)?;
                    }
                    property(w, "UnitScaleFactor", "double", "Number", "", &[1.0])?;
                    property(w, "OriginalUnitScaleFactor", "double", "Number", "", &[1.0])
                },
            )
        },
    )?;
    node(
        w,
        "Documents",
        |_| Ok(()),
        |w| {
            int(w, "Count", 1)?;
            node(
                w,
                "Document",
                |a| {
                    a.append_i64(1_000_000)?;
                    a.append_string_direct("Scene")?;
                    a.append_string_direct("Scene")
                },
                |w| {
                    node(
                        w,
                        "Properties70",
                        |_| Ok(()),
                        |w| property(w, "SourceObject", "object", "", "", &[]),
                    )?;
                    leaf(w, "RootNode", |a| a.append_i64(0))
                },
            )
        },
    )?;
    node(w, "References", |_| Ok(()), |_| Ok(()))?;

    // The objects, with an id each: for a mesh its geometry, model and material, then the
    // texture of the material.
    let meshes: Vec<_> = scene
        .meshes
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.triangles.is_empty())
        .collect();
    let id = |kind: i64, index: usize| 1_000_001 + kind * 1_000_000_000 + index as i64;
    let (geometry_id, model_id, material_id, texture_id) =
        (|i| id(0, i), |i| id(1, i), |i| id(2, i), |i| id(3, i));
    let textured: Vec<usize> = (0..scene.materials.len())
        .filter(|&m| scene.materials[m].diffuse_texture.is_some())
        .collect();

    node(
        w,
        "Definitions",
        |_| Ok(()),
        |w| {
            int(w, "Version", 100)?;
            let count = 1 + 3 + usize::from(!textured.is_empty());
            int(w, "Count", count as i32)?;
            for (name, number) in [
                ("GlobalSettings", 1),
                ("Model", meshes.len()),
                ("Geometry", meshes.len()),
                ("Material", scene.materials.len()),
            ] {
                node(
                    w,
                    "ObjectType",
                    |a| a.append_string_direct(name),
                    |w| int(w, "Count", number as i32),
                )?;
            }
            if !textured.is_empty() {
                node(
                    w,
                    "ObjectType",
                    |a| a.append_string_direct("Texture"),
                    |w| int(w, "Count", textured.len() as i32),
                )?;
            }
            Ok(())
        },
    )?;

    node(
        w,
        "Objects",
        |_| Ok(()),
        |w| {
            for (index, mesh) in &meshes {
                let name = format!("mesh{index}");
                node(
                    w,
                    "Geometry",
                    |a| {
                        a.append_i64(geometry_id(*index))?;
                        a.append_string_direct(&object_name(&name, "Geometry"))?;
                        a.append_string_direct("Mesh")
                    },
                    |w| {
                        node(w, "Properties70", |_| Ok(()), |_| Ok(()))?;
                        int(w, "GeometryVersion", 124)?;
                        leaf(w, "Vertices", |a| {
                            a.append_arr_f64_from_iter(
                                None,
                                mesh.positions.iter().flatten().map(|&v| f64::from(v)),
                            )
                        })?;
                        leaf(w, "PolygonVertexIndex", |a| {
                            a.append_arr_i32_from_iter(
                                None,
                                mesh.triangles
                                    .iter()
                                    .flat_map(|t| [t[0] as i32, t[1] as i32, !(t[2] as i32)]),
                            )
                        })?;
                        let has_uvs = !mesh.uvs.is_empty();
                        if has_uvs {
                            node(
                                w,
                                "LayerElementUV",
                                |a| a.append_i32(0),
                                |w| {
                                    int(w, "Version", 101)?;
                                    string(w, "Name", "")?;
                                    string(w, "MappingInformationType", "ByPolygonVertex")?;
                                    string(w, "ReferenceInformationType", "IndexToDirect")?;
                                    leaf(w, "UV", |a| {
                                        a.append_arr_f64_from_iter(
                                            None,
                                            mesh.uvs.iter().flatten().map(|&v| f64::from(v)),
                                        )
                                    })?;
                                    leaf(w, "UVIndex", |a| {
                                        a.append_arr_i32_from_iter(
                                            None,
                                            mesh.triangles.iter().flatten().map(|&i| i as i32),
                                        )
                                    })
                                },
                            )?;
                        }
                        node(
                            w,
                            "LayerElementMaterial",
                            |a| a.append_i32(0),
                            |w| {
                                int(w, "Version", 101)?;
                                string(w, "Name", "")?;
                                string(w, "MappingInformationType", "AllSame")?;
                                string(w, "ReferenceInformationType", "IndexToDirect")?;
                                leaf(w, "Materials", |a| a.append_arr_i32_from_iter(None, [0]))
                            },
                        )?;
                        node(
                            w,
                            "Layer",
                            |a| a.append_i32(0),
                            |w| {
                                int(w, "Version", 100)?;
                                let mut kinds = vec!["LayerElementMaterial"];
                                if has_uvs {
                                    kinds.insert(0, "LayerElementUV");
                                }
                                for kind in kinds {
                                    node(
                                        w,
                                        "LayerElement",
                                        |_| Ok(()),
                                        |w| {
                                            string(w, "Type", kind)?;
                                            int(w, "TypedIndex", 0)
                                        },
                                    )?;
                                }
                                Ok(())
                            },
                        )
                    },
                )?;
                node(
                    w,
                    "Model",
                    |a| {
                        a.append_i64(model_id(*index))?;
                        a.append_string_direct(&object_name(&name, "Model"))?;
                        a.append_string_direct("Mesh")
                    },
                    |w| {
                        int(w, "Version", 232)?;
                        node(
                            w,
                            "Properties70",
                            |_| Ok(()),
                            |w| integer_property(w, "InheritType", "enum", 1),
                        )?;
                        leaf(w, "Shading", |a| a.append_bool(true))?;
                        string(w, "Culling", "CullingOff")
                    },
                )?;
            }
            for (index, material) in scene.materials.iter().enumerate() {
                node(
                    w,
                    "Material",
                    |a| {
                        a.append_i64(material_id(index))?;
                        a.append_string_direct(&object_name(&material.name, "Material"))?;
                        a.append_string_direct("")
                    },
                    |w| {
                        int(w, "Version", 102)?;
                        string(w, "ShadingModel", "phong")?;
                        int(w, "MultiLayer", 0)?;
                        node(
                            w,
                            "Properties70",
                            |_| Ok(()),
                            |w| {
                                let color = |c: [f32; 3]| c.map(f64::from);
                                property(
                                    w,
                                    "DiffuseColor",
                                    "Color",
                                    "",
                                    "A",
                                    &color(material.diffuse),
                                )?;
                                property(
                                    w,
                                    "AmbientColor",
                                    "Color",
                                    "",
                                    "A",
                                    &color(material.ambient),
                                )?;
                                property(
                                    w,
                                    "SpecularColor",
                                    "Color",
                                    "",
                                    "A",
                                    &color(material.specular),
                                )?;
                                property(
                                    w,
                                    "ShininessExponent",
                                    "Number",
                                    "",
                                    "A",
                                    &[f64::from(material.shininess)],
                                )
                            },
                        )
                    },
                )?;
            }
            for &index in &textured {
                let file = scene.materials[index]
                    .diffuse_texture
                    .as_deref()
                    .unwrap_or("");
                node(
                    w,
                    "Texture",
                    |a| {
                        a.append_i64(texture_id(index))?;
                        a.append_string_direct(&object_name(file, "Texture"))?;
                        a.append_string_direct("")
                    },
                    |w| {
                        string(w, "Type", "TextureVideoClip")?;
                        int(w, "Version", 202)?;
                        string(w, "TextureName", &object_name(file, "Texture"))?;
                        string(w, "FileName", file)?;
                        string(w, "RelativeFilename", file)?;
                        string(w, "Texture_Alpha_Source", "None")
                    },
                )?;
            }
            Ok(())
        },
    )?;

    node(
        w,
        "Connections",
        |_| Ok(()),
        |w| {
            let connect = |w: &mut Writer<W>, child: i64, parent: i64, property: Option<&str>| {
                leaf(w, "C", |a| {
                    a.append_string_direct(if property.is_some() { "OP" } else { "OO" })?;
                    a.append_i64(child)?;
                    a.append_i64(parent)?;
                    if let Some(property) = property {
                        a.append_string_direct(property)?;
                    }
                    Ok(())
                })
            };
            for (index, mesh) in &meshes {
                connect(w, model_id(*index), 0, None)?;
                connect(w, geometry_id(*index), model_id(*index), None)?;
                connect(w, material_id(mesh.material), model_id(*index), None)?;
            }
            for &index in &textured {
                connect(
                    w,
                    texture_id(index),
                    material_id(index),
                    Some("DiffuseColor"),
                )?;
            }
            Ok(())
        },
    )?;
    node(w, "Takes", |_| Ok(()), |w| string(w, "Current", ""))
}

pub(super) fn write(path: &Path, scene: &Scene) -> io::Result<()> {
    let mut writer = Writer::new(Cursor::new(Vec::new()), FbxVersion::V7_4)
        .map_err(|e| io::Error::other(e.to_string()))?;
    write_document(&mut writer, scene).map_err(|e| io::Error::other(e.to_string()))?;
    let bytes = writer
        .finalize_and_flush(&FbxFooter::default())
        .map_err(|e| io::Error::other(e.to_string()))?
        .into_inner();
    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(&bytes)?;
    file.flush()
}

/// A layer of a geometry, as `UV` and `Colors`: values of `N` numbers, and which of them each
/// corner of the geometry's polygons has.
fn layer<const N: usize>(
    geometry: NodeHandle,
    [layer, values, index]: [&str; 3],
    corners: &[i32],
) -> Option<(Vec<[f64; N]>, Vec<u32>)> {
    let layer = geometry.first_child_by_name(layer)?;
    let attribute = |name| layer.first_child_by_name(name)?.attributes().first();
    let values = attribute(values)?
        .get_arr_f64()?
        .as_chunks::<N>()
        .0
        .to_vec();
    let indices = attribute(index).and_then(|a| a.get_arr_i32());
    let by_point = matches!(
        attribute("MappingInformationType")?.get_string()?,
        "ByVertice" | "ByVertex"
    );
    let of = |(at, &raw): (usize, &i32)| {
        let point = if raw < 0 { !raw } else { raw };
        let at = if by_point { point as usize } else { at };
        let at = match indices {
            Some(indices) => usize::try_from(*indices.get(at)?).ok()?,
            None => at,
        };
        (at < values.len()).then_some(at as u32)
    };
    let of_corners = corners.iter().enumerate();
    let of_corners = of_corners.map(|c| of(c).unwrap_or(NONE)).collect();
    Some((values, of_corners))
}

/// Adds the colours of a geometry. `kept` says which of its corners are of a polygon that was
/// taken, and `polygons` are the numbers of those polygons.
fn add_look(
    look: &mut Look,
    path: &Path,
    mesh: &MeshHandle,
    corners: &[i32],
    kept: &[bool],
    polygons: &[usize],
) {
    let first_material = look.materials.len() as u32;
    let model = mesh.models().next();
    for material in model.iter().flat_map(|m| m.materials()) {
        let properties = material.properties();
        let color = (properties.diffuse_color().ok().flatten())
            .map_or([0.6; 3], |c| [c.r, c.g, c.b].map(|v| v as f32));
        let texture = material.diffuse_texture().and_then(|texture| {
            let name = |key| {
                let node = texture.node().first_child_by_name(key)?;
                let name = node.attributes().first()?.get_string()?;
                (!name.is_empty()).then_some(name)
            };
            let name = name("RelativeFilename").or_else(|| name("FileName"))?;
            Some(texture_file(path, name))
        });
        look.materials.push(Surface { color, texture });
    }
    let count = look.materials.len() as u32 - first_material;
    if count == 0 {
        look.materials.push(Surface::default());
    }
    // One for each polygon, or the first for all.
    let of_polygons = (|| {
        let layer = mesh.node().first_child_by_name("LayerElementMaterial")?;
        let attribute = |name| layer.first_child_by_name(name)?.attributes().first();
        let mapping = attribute("MappingInformationType")?.get_string()?;
        (mapping == "ByPolygon").then_some(())?;
        attribute("Materials")?.get_arr_i32()
    })();
    look.face_materials.extend(polygons.iter().map(|&polygon| {
        let index = of_polygons.and_then(|m| m.get(polygon)).copied();
        let index = index.and_then(|i| u32::try_from(i).ok()).unwrap_or(0);
        first_material + index.min(count.saturating_sub(1))
    }));
    let add = |found: Option<Vec<u32>>, before: usize, into: &mut Vec<u32>| {
        let found = found.unwrap_or_else(|| vec![NONE; corners.len()]);
        let found = found.iter().zip(kept).filter(|(_, kept)| **kept);
        into.extend(found.map(|(&i, _)| if i == NONE { i } else { i + before as u32 }));
    };
    let before = look.uvs.len();
    let uvs = layer::<2>(mesh.node(), ["LayerElementUV", "UV", "UVIndex"], corners);
    let uvs = uvs.map(|(values, corners)| {
        look.uvs.extend(values.iter().map(|v| v.map(|v| v as f32)));
        corners
    });
    add(uvs, before, &mut look.corner_uvs);
    let before = look.colors.len();
    let names = ["LayerElementColor", "Colors", "ColorIndex"];
    let colors = layer::<4>(mesh.node(), names, corners).map(|(values, corners)| {
        let bytes = values
            .iter()
            .map(|&[r, g, b, _]| [r, g, b].map(|v| byte(v as f32)));
        look.colors.extend(bytes);
        corners
    });
    add(colors, before, &mut look.corner_colors);
}

pub(super) fn read(path: &Path, with_look: bool) -> Result<Polygons, String> {
    let file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let document = match AnyDocument::from_seekable_reader(file).map_err(|e| e.to_string())? {
        AnyDocument::V7400(_, document) => document,
        _ => return Err("only FBX 7.4 and 7.5 are read".into()),
    };
    let mut polygons = Polygons::default();
    // In the file's order: the crate's comes from a hash map, another at each run.
    let nodes = document.tree().root().children_by_name("Objects");
    let places: HashMap<_, usize> = nodes
        .flat_map(|objects| objects.children())
        .enumerate()
        .map(|(place, node)| (node.node_id(), place))
        .collect();
    let mut objects: Vec<_> = document.objects().collect();
    objects.sort_by_key(|object| places.get(&object.node().node_id()));
    for object in objects {
        let TypedObjectHandle::Geometry(TypedGeometryHandle::Mesh(mesh)) = object.get_typed()
        else {
            continue;
        };
        let vertices = mesh.polygon_vertices().map_err(|e| e.to_string())?;
        let base = polygons.vertices.len();
        for p in vertices.raw_control_points().map_err(|e| e.to_string())? {
            polygons.vertices.push([p.x as f32, p.y as f32, p.z as f32]);
        }
        let count = polygons.vertices.len() - base;
        // The last index of a polygon is stored as its bitwise complement.
        let mut face = Vec::new();
        let corners = vertices.raw_polygon_vertices();
        let (mut kept, mut taken, mut polygon) = (vec![false; corners.len()], Vec::new(), 0);
        for (at, &raw) in corners.iter().enumerate() {
            let (index, last) = if raw < 0 { (!raw, true) } else { (raw, false) };
            if index as usize >= count {
                return Err("a polygon names a vertex that does not exist".into());
            }
            face.push(base + index as usize);
            if last {
                if face.len() >= 3 {
                    kept[at + 1 - face.len()..=at].fill(true);
                    taken.push(polygon);
                    polygons.faces.push(std::mem::take(&mut face));
                } else {
                    face.clear();
                }
                polygon += 1;
            }
        }
        if with_look {
            add_look(&mut polygons.look, path, &mesh, corners, &kept, &taken);
        }
    }
    Ok(polygons)
}
