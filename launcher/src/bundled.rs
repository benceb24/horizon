//! The game shipped beside the launcher: a release folder named `game` next to the launcher's
//! program (horizon-client, horizon-ctl, horizon-prepare, horizon-server, research-lock.json, the
//! exporters' sources and a `developer.json` naming its commit). At startup it is installed once as
//! a local developer version (`developer-<bundle>`, copied into the versions folder as
//! `developer-install` does) and selected, so Play never looks for a version online. The `.hmod`
//! files in `mods/` beside it are copied into the selected instance's `horizon-mods/`, where the
//! launcher's own Mods page puts them; a new mod starts off, as an installed one does.
use crate::{backend, i18n::trf};
use std::{fs, path::Path, path::PathBuf};

/// The folder beside the launcher's program that holds the game.
pub const FOLDER: &str = "game";

/// Installs and selects the game beside the launcher, if there is one, and copies the mods
/// beside it; says why on failure.
pub fn install() {
    if let Err(error) = copy_mods() {
        eprintln!(
            "{}",
            trf(
                "The mods beside the launcher weren't copied: {error}",
                &[("error", &error)]
            )
        );
    }
    let Some(dir) = beside() else {
        return;
    };
    if let Err(error) = install_from(&dir) {
        eprintln!(
            "{}",
            trf(
                "The game beside the launcher ({folder}) wasn't installed: {error}",
                &[
                    ("folder", &dir.display().to_string()),
                    ("error", &error)
                ],
            )
        );
    }
}

/// `game/` beside the launcher's program, when it holds a game.
fn beside() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let dir = program.parent()?.join(FOLDER);
    (dir.join(backend::CLIENT).is_file() && dir.join("research-lock.json").is_file())
        .then_some(dir)
}

/// The bundle's id, from its `developer.json` (`bundle`, written when it was packaged).
fn bundle_id(dir: &Path) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Record {
        bundle: String,
    }
    let path = dir.join("developer.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let record: Record =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if record.bundle.is_empty() || !record.bundle.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}: invalid bundle id", path.display()));
    }
    Ok(record.bundle)
}

fn install_from(dir: &Path) -> Result<(), String> {
    let tag = format!("developer-{}", bundle_id(dir)?);
    if !backend::is_installed(&tag) {
        let _publication =
            crate::run_leases::installation().map_err(crate::native_mods::cache_error)?;
        let root = backend::version_dir("");
        fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        let staging = tempfile::Builder::new()
            .prefix(".bundled-")
            .tempdir_in(&root)
            .map_err(|e| e.to_string())?;
        let package = staging.path().join("package");
        copy_tree(dir, &package)?;
        crate::run_leases::publish(&package).map_err(crate::native_mods::cache_error)?;
        fs::write(package.join(backend::COMPLETE), "").map_err(|e| e.to_string())?;
        let destination = backend::version_dir(&tag);
        // A copy left without its mark by an earlier start that stopped halfway.
        if destination.exists() {
            fs::remove_dir_all(&destination)
                .map_err(|e| format!("{}: {e}", destination.display()))?;
        }
        fs::rename(&package, &destination)
            .map_err(|e| format!("{}: {e}", destination.display()))?;
        crate::instances::use_version(&tag)?;
        // The resources an earlier bundle prepared, when the Minecraft pins and the preparer's
        // output are the same (`backend::resources_compatible`): no preparing after an update.
        backend::reuse_prepared_for(&tag);
        remove_older_bundles(&tag);
        return Ok(());
    }
    // Installed before: selected again only when the selected version is gone.
    if crate::instances::selected().java.is_none()
        && crate::instances::selected()
            .resolve_version(None)
            .map_or(true, |selected| !backend::is_installed(&selected))
    {
        crate::instances::use_version(&tag)?;
    }
    Ok(())
}

/// `mods/*.hmod` beside the launcher, into the selected Horizon instance's `horizon-mods/`
/// when that copy is missing or differs.
fn copy_mods() -> Result<(), String> {
    let Some(mods) = std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join("mods")))
        .filter(|dir| dir.is_dir())
    else {
        return Ok(());
    };
    let instance = crate::instances::selected();
    if instance.java.is_some() {
        return Ok(());
    }
    let target = instance.home.join(crate::browser::java::MODS_DIR);
    for entry in fs::read_dir(&mods).map_err(|e| format!("{}: {e}", mods.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("hmod")) {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        let to = target.join(name);
        let new = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if fs::read(&to).is_ok_and(|old| old == new) {
            continue;
        }
        fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        fs::write(&to, new).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(())
}

/// Earlier bundles (`developer.json` with a `bundle` id), once `current` is installed: removed
/// unless an instance still pins one or it is selected.
fn remove_older_bundles(current: &str) {
    let pinned: Vec<String> = crate::instances::list()
        .into_iter()
        .filter_map(|instance| instance.version)
        .collect();
    let selected = crate::instances::selected().resolve_version(None).ok();
    for tag in backend::installed() {
        if tag == current
            || !tag.starts_with("developer-")
            || pinned.contains(&tag)
            || selected.as_deref() == Some(tag.as_str())
            || bundle_id(&backend::version_dir(&tag)).is_err()
        {
            continue;
        }
        if let Err(error) = backend::remove_version(&tag) {
            eprintln!("{tag}: the earlier bundle wasn't removed: {error}");
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)
                .map_err(|e| format!("{}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}
