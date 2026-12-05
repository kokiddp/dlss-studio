use std::fs;
use std::path::Path;
use super::clean::{clean_untracked_mods, clean_untracked_mods_with_exe, is_corrupted_or_mod_backup};
use super::manifest::{backup_dir, read_manifest_checked, resolve_target_path};

pub fn has_backup_available(game_dir: &Path) -> bool {
    let bdir = backup_dir(game_dir);
    bdir.join("manifest.json").exists()
}

/// Locates a backed-up original: the journaled prefix first, then `originals/`
/// (directly or under any prefix folder).
pub(crate) fn find_backup_file(bdir: &Path, prefix: Option<&str>, rel: &str) -> std::path::PathBuf {
    let primary = match prefix {
        Some(p) => bdir.join(p).join(rel),
        None => bdir.join(rel),
    };
    if primary.exists() {
        return primary;
    }
    let direct = bdir.join("originals").join(rel);
    if direct.is_file() {
        return direct;
    }
    if let Ok(entries) = fs::read_dir(bdir.join("originals")) {
        for entry in entries.flatten() {
            let candidate = entry.path().join(rel);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    primary
}

pub fn restore_game(game_dir: &Path) -> std::io::Result<bool> {
    if crate::core::install_checkpoint::is_pending(game_dir) {
        crate::core::install_checkpoint::recover(game_dir)?;
    }
    restore_game_impl(game_dir, false)
}

pub(crate) fn restore_failed_install(game_dir: &Path) -> std::io::Result<bool> {
    restore_game_impl(game_dir, true)
}

fn restore_game_impl(game_dir: &Path, rollback: bool) -> std::io::Result<bool> {
    crate::core::logger::info("restore", &format!("Initiating restore for game: {}", game_dir.display()));
    let manifest = match read_manifest_checked(game_dir)? {
        Some(m) => m,
        None => {
            // Fallback: clean untracked mods if no manifest is found
            let cleaned = clean_untracked_mods(game_dir)?;
            let bdir = backup_dir(game_dir);
            if bdir.exists() {
                let originals = bdir.join("originals");
                if !originals.exists() || fs::read_dir(&originals).map(|mut d| d.next().is_none()).unwrap_or(true) {
                    let _ = fs::remove_dir_all(&bdir);
                }
            }
            crate::core::logger::info("restore", &format!("No active manifest found for {}; cleaned untracked mods: {:?}", game_dir.display(), cleaned));
            return Ok(!cleaned.is_empty());
        }
    };

    let exe_opt = manifest.game_exe.as_ref()
        .or_else(|| manifest.game.as_ref().and_then(|g| g.exe.as_ref()))
        .map(|e| game_dir.join(e));

    if let Err(e) = crate::core::install_guards::assert_game_closed(game_dir, exe_opt.as_deref()) {
        crate::core::logger::warn("restore", &format!("Cannot restore while game is running: {}", e));
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, e));
    }

    let bdir = backup_dir(game_dir);
    let sm86 = manifest.frame_gen_backend == Some(crate::core::framegen::FrameGenBackend::DlssgSm86);

    if sm86 && !manifest.deployment_in_progress && !rollback {
        for rel in &manifest.frame_gen_proxies {
            let path = game_dir.join(rel);
            if path.exists() && !crate::core::pe::is_dlssg_sm86_proxy(&path) {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("SM86 proxy changed externally: {}. Resolve the conflict before restoring.", path.display())));
            }
        }
    }

    // A missing original is an error, not a successful restore. Leave the
    // active manifest intact so recovery can be retried.
    for item in &manifest.replaced {
        let original = find_backup_file(&bdir, manifest.backup_prefix.as_deref(), &item.rel);
        if !original.is_file() {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("Original backup missing: {}", original.display())));
        }
    }

    // ========================================================
    // STEP 1: Delete all added mod files, directories & untracked mods
    // ========================================================
    for rel in &manifest.added {
        let target_file = resolve_target_path(game_dir, rel);
        if target_file.exists() {
            fs::remove_file(&target_file)?;
            crate::core::logger::debug("restore", &format!("Removed mod file: {}", target_file.display()));
        }
    }

    let mut added_dirs = manifest.added_dirs.iter().collect::<Vec<_>>();
    added_dirs.sort_by_key(|rel| std::cmp::Reverse(Path::new(rel).components().count()));
    for rel in added_dirs {
        let target_dir = resolve_target_path(game_dir, rel);
        if target_dir.exists() {
            if rollback || sm86 {
                // Tracked files were removed individually. A nonempty directory
                // may contain files added by the user after installation.
                match fs::remove_dir(&target_dir) {
                    Ok(()) => {},
                    Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => continue,
                    Err(error) => return Err(error),
                }
            } else {
                fs::remove_dir_all(&target_dir)?;
            }
            crate::core::logger::debug("restore", &format!("Removed mod directory: {}", target_dir.display()));
        }
    }

    // Also purge known leftover injected mod files and unregister vulkan layer
    // The SM86 path owns an exact journaled set. A blanket cleanup here can
    // erase an unrelated mod or the original configuration just restored.
    if !rollback && !sm86 {
        clean_untracked_mods_with_exe(game_dir, exe_opt.as_deref())?;
    }
    let _ = crate::core::vulkan_layer::unregister_vulkan_layer(game_dir);

    // ========================================================
    // STEP 2: Restore all original files from backup
    // ========================================================
    for item in &manifest.replaced {
        let backup_file = find_backup_file(&bdir, manifest.backup_prefix.as_deref(), &item.rel);

        let target_file = resolve_target_path(game_dir, &item.rel);
        if backup_file.exists() {
            // Safety check: if the backed-up file was actually a proxy hook or mod file
            // that was mistakenly copied to backup during a prior dirty install, NEVER restore it!
            if is_corrupted_or_mod_backup(&backup_file) {
                crate::core::logger::warn("restore", &format!("Skipping corrupted backup file (is proxy hook or mod): {}", backup_file.display()));
                if target_file.exists() {
                    let _ = fs::remove_file(&target_file);
                }
                continue;
            }

            if let Some(parent) = target_file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&backup_file, &target_file)?;
            crate::core::logger::debug("restore", &format!("Restored original file: {}", target_file.display()));
        }
    }

    // ========================================================
    // STEP 3: Remove _DLSS5_Backup entirely (pristine game folder)
    // ========================================================
    if rollback {
        // The install checkpoint lives inside the backup directory and is still
        // needed by the caller: drop only the failed installation's journal.
        let manifest_path = bdir.join("manifest.json");
        if manifest_path.exists() {
            fs::remove_file(&manifest_path)?;
        }
    } else if bdir.exists() {
        let _ = fs::remove_dir_all(&bdir);
        crate::core::logger::info("restore", &format!("Removed backup directory: {}", bdir.display()));
    }

    crate::core::logger::info("restore", &format!("Restore successfully completed for {}", game_dir.display()));

    Ok(true)
}
