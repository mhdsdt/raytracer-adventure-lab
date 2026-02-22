use super::geometry::{SceneObject, Triangle};
use super::math::Vec3;

/// Load an OBJ file and return triangles as scene objects.
/// Applies uniform `scale` and `translation` to all vertices.
/// All triangles are assigned the given `material_index`.
pub fn load_obj(
    path: &str,
    material_index: usize,
    translation: Vec3,
    scale: f32,
) -> anyhow::Result<Vec<SceneObject>> {
    let (models, _) =
        tobj::load_obj(path, &tobj::GPU_LOAD_OPTIONS).map_err(|e| anyhow::anyhow!("{}", e))?;

    let mut triangles = Vec::new();

    for model in &models {
        let mesh = &model.mesh;
        let num_faces = mesh.indices.len() / 3;
        let has_normals = !mesh.normals.is_empty();

        for f in 0..num_faces {
            let i0 = mesh.indices[f * 3] as usize;
            let i1 = mesh.indices[f * 3 + 1] as usize;
            let i2 = mesh.indices[f * 3 + 2] as usize;

            let v0 = transform_vertex(&mesh.positions, i0, scale, translation);
            let v1 = transform_vertex(&mesh.positions, i1, scale, translation);
            let v2 = transform_vertex(&mesh.positions, i2, scale, translation);

            let tri = if has_normals {
                let n0 = extract_normal(&mesh.normals, i0);
                let n1 = extract_normal(&mesh.normals, i1);
                let n2 = extract_normal(&mesh.normals, i2);
                Triangle::with_normals(v0, v1, v2, n0, n1, n2, material_index)
            } else {
                Triangle::new(v0, v1, v2, material_index)
            };

            triangles.push(SceneObject::Triangle(tri));
        }
    }

    if triangles.is_empty() {
        anyhow::bail!("OBJ file '{}' contains no triangles", path);
    }

    println!(
        "Loaded '{}': {} triangles from {} mesh(es)",
        path,
        triangles.len(),
        models.len()
    );

    Ok(triangles)
}

fn transform_vertex(positions: &[f32], index: usize, scale: f32, translation: Vec3) -> Vec3 {
    let x = positions[index * 3];
    let y = positions[index * 3 + 1];
    let z = positions[index * 3 + 2];
    Vec3::new(x * scale + translation.x, y * scale + translation.y, z * scale + translation.z)
}

fn extract_normal(normals: &[f32], index: usize) -> Vec3 {
    Vec3::new(
        normals[index * 3],
        normals[index * 3 + 1],
        normals[index * 3 + 2],
    )
    .normalized()
}
