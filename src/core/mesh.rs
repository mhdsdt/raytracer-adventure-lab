use super::geometry::{SceneObject, Triangle};
use super::math::Vec3;

pub struct RawTriangle {
    vertices: [Vec3; 3],
    normals: Option<[Vec3; 3]>,
}

pub struct MeshData {
    triangles: Vec<RawTriangle>,
}

impl MeshData {
    pub fn load_obj(path: &str) -> anyhow::Result<Self> {
        let (models, _) =
            tobj::load_obj(path, &tobj::GPU_LOAD_OPTIONS).map_err(|e| anyhow::anyhow!("{}", e))?;

        let mut triangles = Vec::new();
        for model in &models {
            let mesh = &model.mesh;
            let num_faces = mesh.indices.len() / 3;
            let has_normals = !mesh.normals.is_empty();

            for f in 0..num_faces {
                let idx = [
                    mesh.indices[f * 3] as usize,
                    mesh.indices[f * 3 + 1] as usize,
                    mesh.indices[f * 3 + 2] as usize,
                ];
                let vertices = idx.map(|i| read_vec3(&mesh.positions, i));
                let normals = has_normals.then(|| idx.map(|i| read_vec3(&mesh.normals, i)));
                triangles.push(RawTriangle { vertices, normals });
            }
        }

        if triangles.is_empty() {
            anyhow::bail!("OBJ file '{}' contains no triangles", path);
        }

        Ok(MeshData { triangles })
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn instantiate(
        &self,
        material_index: usize,
        translation: Vec3,
        scale: f32,
        yaw_degrees: f32,
    ) -> Vec<SceneObject> {
        let (sin_y, cos_y) = yaw_degrees.to_radians().sin_cos();
        self.triangles
            .iter()
            .map(|raw| {
                let [v0, v1, v2] = raw
                    .vertices
                    .map(|v| rotate_y(v * scale, sin_y, cos_y) + translation);
                let tri = if let Some(ns) = raw.normals {
                    let [n0, n1, n2] = ns.map(|n| rotate_y(n, sin_y, cos_y).normalized());
                    Triangle::with_normals(v0, v1, v2, n0, n1, n2, material_index)
                } else {
                    Triangle::new(v0, v1, v2, material_index)
                };
                SceneObject::Triangle(tri)
            })
            .collect()
    }
}

pub fn load_obj(
    path: &str,
    material_index: usize,
    translation: Vec3,
    scale: f32,
    yaw_degrees: f32,
) -> anyhow::Result<Vec<SceneObject>> {
    Ok(MeshData::load_obj(path)?.instantiate(material_index, translation, scale, yaw_degrees))
}

fn read_vec3(data: &[f32], index: usize) -> Vec3 {
    Vec3::new(data[index * 3], data[index * 3 + 1], data[index * 3 + 2])
}

fn rotate_y(v: Vec3, sin_y: f32, cos_y: f32) -> Vec3 {
    Vec3::new(v.x * cos_y + v.z * sin_y, v.y, -v.x * sin_y + v.z * cos_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_teapot_once_and_instantiate_with_transforms() {
        let mesh = MeshData::load_obj("assets/models/teapot.obj").unwrap();
        assert_eq!(mesh.triangle_count(), 2256);

        let placed = mesh.instantiate(3, Vec3::new(2.0, 0.0, -1.0), 0.5, 90.0);
        assert_eq!(placed.len(), 2256);
        for obj in &placed {
            let SceneObject::Triangle(tri) = obj else {
                panic!("expected triangle");
            };
            assert_eq!(tri.material_index, 3);
            if let Some(ns) = tri.normals {
                for n in ns {
                    assert!((n.length() - 1.0).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn load_nonexistent_obj_returns_error() {
        assert!(MeshData::load_obj("assets/models/does_not_exist.obj").is_err());
    }
}
