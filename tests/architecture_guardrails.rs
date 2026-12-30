use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(root: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(collect_files(&path, extensions));
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            out.push(path);
        }
    }
    out.sort();
    out
}

fn non_test_prefix(source: &str) -> &str {
    source.split("#[cfg(test)]").next().unwrap_or(source)
}

#[test]
fn core_layer_has_zero_upward_or_platform_dependencies() {
    let forbidden = [
        "crate::gpu",
        "crate::scenes",
        "crate::presets",
        "crate::app",
        "eframe",
        "wgpu",
        "metal::",
        "objc::",
        "println!",
        "eprintln!",
        "target_os",
    ];

    for path in collect_files(Path::new("src/core"), &["rs"]) {
        let src = fs::read_to_string(&path).unwrap();
        let prod = non_test_prefix(&src);
        for token in forbidden {
            assert!(
                !prod.contains(token),
                "Architecture violation: '{}' must not reference '{}'",
                path.display(),
                token
            );
        }
    }
}

#[test]
fn scenes_and_presets_do_not_depend_on_gpu_or_app() {
    let forbidden = ["crate::gpu", "crate::app", "eframe", "wgpu", "metal::"];
    let mut files = collect_files(Path::new("src/scenes"), &["rs"]);
    files.push(PathBuf::from("src/presets.rs"));

    for path in files {
        let src = fs::read_to_string(&path).unwrap();
        let prod = non_test_prefix(&src);
        for token in forbidden {
            assert!(
                !prod.contains(token),
                "Architecture violation: '{}' must not reference '{}'",
                path.display(),
                token
            );
        }
    }
}

#[test]
fn gpu_layer_does_not_depend_on_app_or_scenes() {
    let forbidden = ["crate::app", "crate::scenes"];
    for path in collect_files(Path::new("src/gpu"), &["rs"]) {
        let src = fs::read_to_string(&path).unwrap();
        let prod = non_test_prefix(&src);
        for token in forbidden {
            assert!(
                !prod.contains(token),
                "Architecture violation: '{}' must not reference '{}'",
                path.display(),
                token
            );
        }
    }
}

#[test]
fn codebase_has_no_decorative_banners_or_suppressed_smells() {
    for path in collect_files(Path::new("src"), &["rs"]) {
        let src = fs::read_to_string(&path).unwrap();
        assert!(
            !src.contains("// ===="),
            "Remove decorative banner comment in '{}'",
            path.display()
        );
        assert!(
            !src.contains("allow(dead_code)"),
            "Remove dead_code suppression in '{}'",
            path.display()
        );
        assert!(
            !src.contains("allow(clippy::too_many_arguments)"),
            "Refactor excessive arguments instead of suppressing lint in '{}'",
            path.display()
        );
    }

    for path in collect_files(Path::new("assets/shaders"), &["metal", "wgsl"]) {
        let src = fs::read_to_string(&path).unwrap();
        assert!(
            !src.contains("// ===="),
            "Remove decorative banner comment in '{}'",
            path.display()
        );
    }
}
