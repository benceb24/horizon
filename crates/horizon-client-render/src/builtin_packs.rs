//! Install the bundled shader pack as an ordinary game-folder pack.
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::Path;

const REVISION: u32 = 2;
const MARKER: &str = ".horizon-builtin";
const FILES: &[(&str, &[u8])] = &[
    (
        "LICENSE",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/LICENSE"),
    ),
    (
        "README.md",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/README.md"),
    ),
    (
        "bloom_blur.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/bloom_blur.wgsl"),
    ),
    (
        "bloom_down.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/bloom_down.wgsl"),
    ),
    (
        "common.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/common.wgsl"),
    ),
    (
        "entity.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/entity.wgsl"),
    ),
    (
        "horizon-shaders.toml",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/horizon-shaders.toml"),
    ),
    (
        "lighting.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/lighting.wgsl"),
    ),
    (
        "look.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/look.wgsl"),
    ),
    (
        "material.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/material.wgsl"),
    ),
    (
        "sky.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/sky.wgsl"),
    ),
    (
        "tonemap.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/tonemap.wgsl"),
    ),
    (
        "vertex.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/vertex.wgsl"),
    ),
    (
        "water.wgsl",
        include_bytes!("../../horizon-shader-api/packs/horizon_look/water.wgsl"),
    ),
];

/// Install once when startup first resolves the options path.
pub fn install(shaderpacks: &Path) {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        if let Err(error) = install_pack(shaderpacks) {
            log::warn!("Could not install built-in shader pack horizon_look: {error}");
        }
    });
}

fn install_pack(shaderpacks: &Path) -> io::Result<()> {
    let dir = shaderpacks.join("horizon_look");
    let marker = dir.join(MARKER);
    fs::create_dir_all(shaderpacks)?;
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !fs::symlink_metadata(&dir)?.is_dir()
                || !fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file())
            {
                return Ok(());
            }
            let saved = fs::read_to_string(&marker)?;
            let Some((revision, hashes)) = saved.split_once('\n') else {
                return Ok(());
            };
            if !revision.parse::<u32>().is_ok_and(|v| v < REVISION)
                || fs::read_dir(&dir)?.count() != FILES.len() + 1
            {
                return Ok(());
            }
            let mut actual = String::new();
            for &(name, _) in FILES {
                let path = dir.join(name);
                if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                    return Ok(());
                }
                actual.push_str(&fingerprint(&fs::read(path)?));
            }
            if hashes != actual {
                return Ok(());
            }
            // Invalidate the old marker before writing any file.
            fs::remove_file(&marker)?;
        }
        Err(error) => return Err(error),
    }

    let mut stamp = format!("{REVISION}\n");
    for &(name, bytes) in FILES {
        fs::write(dir.join(name), bytes)?;
        stamp.push_str(&fingerprint(bytes));
    }
    fs::write(marker, stamp)
}

fn fingerprint(bytes: &[u8]) -> String {
    format!("{:x}\n", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_an_untouched_pack_and_keeps_a_players_edits() {
        let root = tempfile::tempdir().unwrap();
        install_pack(root.path()).unwrap();
        let dir = root.path().join("horizon_look");
        let marker = dir.join(MARKER);
        let installed = fs::read_to_string(&marker).unwrap();
        let older = format!("0\n{}", installed.split_once('\n').unwrap().1);

        fs::write(&marker, &older).unwrap();
        install_pack(root.path()).unwrap();
        assert_eq!(fs::read_to_string(&marker).unwrap(), installed);

        fs::write(&marker, &older).unwrap();
        let sky = dir.join("sky.wgsl");
        fs::write(&sky, "// player edit").unwrap();
        install_pack(root.path()).unwrap();
        assert_eq!(fs::read_to_string(sky).unwrap(), "// player edit");
        assert_eq!(fs::read_to_string(marker).unwrap(), older);
    }
}
