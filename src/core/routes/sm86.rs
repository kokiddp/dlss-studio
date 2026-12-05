//! Frame Generation backend orchestration (DLSSG SM86, RTXMFG, Ada add-on)
//! wrapped around the three rendering routes. Fork-specific; the routes
//! themselves only expose `*_inner` renderers and thin public wrappers.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use crate::core::journal::{ActiveManifest, save_manifest, append_history, HistoryRow};
use crate::core::payloads::PayloadBundle;
use super::common::{DeployOptions, DeployResult, track_and_copy, track_and_write};
use super::InstallRoute;

pub(super) const OPTISCALER_STREAMLINE_FILES: [&str; 6] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlssg.dll",
];

/// Validate BEFORE route cleanup, then use the existing renderer with a single
/// FG implementation. The SM86 route never deploys RTXMFG or the Ada add-on.
pub(super) fn deploy_with_framegen(
    opts: &DeployOptions,
    payloads: &PayloadBundle,
    route: InstallRoute,
    deploy: fn(&DeployOptions, &PayloadBundle) -> Result<DeployResult, String>,
) -> Result<DeployResult, String> {
    use crate::core::{framegen::{FrameGenBackend, framegen_capability}, sm86_fg};
    crate::core::journal::read_manifest_checked(&opts.game_dir).map_err(|e| e.to_string())?;
    let backend = opts.frame_gen_backend.unwrap_or(if !opts.mfg_unlock {
        FrameGenBackend::None
    } else if route == InstallRoute::OptiScaler {
        FrameGenBackend::RtxMfg
    } else { FrameGenBackend::RenoDxAda });
    let sm86 = backend == FrameGenBackend::DlssgSm86;
    if crate::core::install_checkpoint::is_pending(&opts.game_dir) {
        return Err("An interrupted installation needs recovery. Use Restore originals before installing again.".into());
    }
    if (backend == FrameGenBackend::RtxMfg && route != InstallRoute::OptiScaler)
        || (backend == FrameGenBackend::RenoDxAda && route == InstallRoute::OptiScaler)
    { return Err("Frame Generation backend does not match the rendering route".into()); }
    let mod_root = crate::core::compatibility::deployment_mod_root(&opts.game_dir, &opts.exe_path);
    crate::core::install_guards::assert_game_closed(&opts.game_dir, Some(&opts.exe_path))?;
    let mut previous_ada_addon = None;
    // Explicit backends use exactly the UI's policy, re-evaluated on a fresh
    // scan. The legacy CLI boolean remains compatible with existing callers.
    if opts.frame_gen_backend.is_some() && backend != FrameGenBackend::None {
        let gpu = opts.frame_gen_gpu.as_ref().ok_or("Frame Generation requires detected GPU information")?;
        let mut game = crate::core::scan::scan_game_directory(&opts.game_dir).ok_or("Cannot verify the game's Frame Generation integration")?;
        game.exe_path = opts.exe_path.clone();
        game.api = opts.api.clone();
        game.bitness = crate::core::pe::inspect_pe(&opts.exe_path).ok_or("Cannot verify game executable bitness")?.bitness;
        let capability = framegen_capability(&game, gpu, route);
        if capability.backend != backend {
            return Err(capability.reason.unwrap_or("Requested Frame Generation backend does not match the GPU/game capability").into());
        }
        let ceiling = crate::core::framegen::max_multiplier(&capability);
        if sm86 && opts.mfg_multiplier > ceiling {
            return Err(format!("This SM86 installation supports at most a {ceiling}x ceiling"));
        }
        if let Some(injection) = capability.injected.then(|| crate::core::framegen::sm86_injection_for(&game)).flatten() {
            check_injection_payloads(payloads, injection)?;
        }
    }
    if sm86 {
        let game_root = fs::canonicalize(&opts.game_dir).map_err(|e| e.to_string())?;
        let proxy_root = fs::canonicalize(&mod_root).map_err(|e| e.to_string())?;
        if !proxy_root.starts_with(&game_root) {
            return Err("SM86 proxy directory must resolve inside the game directory".into());
        }
        sm86_fg::configure_ini("", opts.mfg_multiplier)?;
        let wanted = sm86_fg::settings_for_deploy(opts.sm86_settings.as_ref(), &opts.game_dir, &opts.exe_path);
        payloads.sm86.as_ref().ok_or("Verified SM86 payload is missing; download it first")?.verify_for(&wanted)?;
        sm86_fg::check_proxy_slots(&mod_root, &opts.game_dir, payloads.rtxmfg_dll.as_deref())?;
        previous_ada_addon = check_sm86_addon_conflicts(&opts.game_dir, &mod_root, payloads.renodx_mfgunlock_addon.as_deref())?;
        // User-imported add-ons must not reintroduce a second FG implementation
        // (or overwrite a reserved proxy) later in the rendering install.
        let state = crate::core::state::load_state();
        for custom in state.addon_files.iter().filter(|a| state.addons.contains(&a.path)) {
            let name = Path::new(&custom.path).file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.eq_ignore_ascii_case("renodx-mfgunlock.addon64") || sm86_fg::PROXIES.iter().any(|p| p.0.eq_ignore_ascii_case(name)) {
                return Err(format!("Disable conflicting custom add-on before using SM86: {name}"));
            }
        }
        // Avoid following an externally controlled INI/notice symlink.
        for name in [sm86_fg::INI_NAME, sm86_fg::NOTICE_NAME] {
            let path = mod_root.join(name);
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if !meta.is_file() { return Err(format!("SM86 target is not a regular file: {}", path.display())); }
            }
        }
    }
    let previous_ini = if sm86 && mod_root.join(sm86_fg::INI_NAME).exists() {
        Some(fs::read_to_string(mod_root.join(sm86_fg::INI_NAME)).map_err(|e| e.to_string())?)
    } else { None };
    let transactional = sm86 || crate::core::journal::read_manifest(&opts.game_dir)
        .map(|m| m.frame_gen_backend == Some(FrameGenBackend::DlssgSm86)).unwrap_or(false);
    if transactional {
        check_cleanup_directory_ownership(&opts.game_dir, &mod_root)?;
        crate::core::install_checkpoint::begin(&opts.game_dir).map_err(|e| e.to_string())?;
    }
    let outcome = (|| -> Result<DeployResult, String> {
        if let Some(addon) = previous_ada_addon {
            fs::remove_file(addon).map_err(|e| format!("Cannot remove previous managed Ada MFG add-on: {e}"))?;
        }
        // Preserve the INI on same-backend reinstalls. Backend switches remove only
        // manifest-owned, hash-recognized proxies and restore any original config.
        if !sm86 { remove_managed_sm86(&opts.game_dir)?; }
        let mut render_opts = opts.clone();
        render_opts.mfg_unlock = matches!(backend, FrameGenBackend::RenoDxAda | FrameGenBackend::RtxMfg);
        let mut result = deploy(&render_opts, payloads)?;
        let mut manifest = crate::core::journal::read_manifest(&opts.game_dir).ok_or("Installer did not save its manifest")?;
        manifest.frame_gen_backend = Some(backend);
        if sm86 {
            let payload = payloads.sm86.as_ref().ok_or("SM86 payload disappeared")?;
            deploy_sm86_files(opts, payload, &mod_root, previous_ini.as_deref(), &mut manifest, &mut result.log_lines)?;
            result.log_lines.push(format!("[SM86] Enabled {}x ceiling; select DLSS Frame Generation in the game. Actual multiplier is game-dependent.", opts.mfg_multiplier));
        }
        manifest.deployment_in_progress = false;
        if let Err(error) = save_manifest(&opts.game_dir, &manifest) {
            return Err(error.to_string());
        }
        if transactional {
            crate::core::install_checkpoint::finish(&opts.game_dir).map_err(|e| e.to_string())?;
        }
        result.replaced = manifest.replaced.len();
        result.added = manifest.added.len();
        if sm86 {
            let _ = append_history(&HistoryRow {
                date: crate::core::journal::now_timestamp_str(),
                dir: opts.game_dir.to_string_lossy().to_string(),
                game_name: opts.game_name.clone(), action: "install_sm86".into(),
                replaced: result.replaced, added: result.added,
            });
        }
        Ok(result)
    })();
    outcome.map_err(|error| if transactional { rollback_sm86(&opts.game_dir, error) } else { error })
}

/// Injected DLSS-G has no game-side Streamline to fall back on: without the
/// complete stack OptiScaler would silently run without Frame Generation.
/// XeSS/FSR-only games also need Studio's DLSS runtime for OptiScaler to use.
pub(super) fn check_injection_payloads(payloads: &PayloadBundle, injection: crate::core::framegen::Sm86Injection) -> Result<(), String> {
    let ready = payloads.streamline_dir.as_ref()
        .map(|dir| OPTISCALER_STREAMLINE_FILES.iter().all(|f| dir.join(f).is_file()))
        .unwrap_or(false);
    if !ready {
        return Err("DLSS-G injection requires the complete Streamline 2.14.1 runtime (including sl.dlss_g.dll and nvngx_dlssg.dll); download components first".into());
    }
    if injection.needs_dlss_runtime && !payloads.nvngx_dlss_dll.as_ref().map(|p| p.is_file()).unwrap_or(false) {
        return Err("DLSS-G injection in a game without DLSS requires Studio's nvngx_dlss.dll runtime; download components first".into());
    }
    Ok(())
}

fn rollback_sm86(game_dir: &Path, error: String) -> String {
    if crate::core::install_checkpoint::is_pending(game_dir) {
        return match crate::core::install_checkpoint::recover(game_dir) {
            Ok(()) => format!("{error}. Installation rolled back; previous installation restored."),
            Err(rollback) => format!("{error}. Rollback failed: {rollback}. Keep _DLSS5_Backup and use Restore originals before retrying."),
        };
    }
    if crate::core::journal::read_manifest(game_dir).is_none() {
        return format!("{error}. No tracked installation to roll back.");
    }
    match crate::core::journal::restore_game(game_dir) {
        Ok(_) => format!("{error}. Installation rolled back; original files restored."),
        Err(rollback) => format!("{error}. Rollback failed: {rollback}. Keep _DLSS5_Backup and use Restore originals before retrying."),
    }
}

// Legacy renderer cleanup removes entire asset directories. For SM86
// transactions, require ownership of every file before allowing that cleanup.
fn check_cleanup_directory_ownership(game_dir: &Path, mod_root: &Path) -> Result<(), String> {
    let manifest = crate::core::journal::read_manifest_checked(game_dir).map_err(|e| e.to_string())?;
    let mut directories = Vec::new();
    for root in [game_dir, mod_root] {
        for name in ["reshade-shaders", "host64", "OptiScaler"] { directories.push(root.join(name)); }
    }
    if let Some(ref manifest) = manifest {
        directories.extend(manifest.added_dirs.iter().map(|rel| game_dir.join(rel)));
    }
    for directory in directories {
        if !directory.exists() { continue; }
        for entry in walkdir::WalkDir::new(&directory).follow_links(false) {
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().is_symlink() {
                return Err(format!("Cleanup directory contains a symlink: {}. Resolve it before installing.", entry.path().display()));
            }
            if !entry.file_type().is_file() { continue; }
            // The SM86 runtime writes its own logs under dlssg_sm86\logs once the game
            // has run; they are runtime output, not user files, and are never deleted
            // by renderer cleanup.
            // Scoped to the game folder: a parent such as D:\logs\... must not match.
            if let Ok(relative) = entry.path().strip_prefix(game_dir) {
                let parts = relative.components().map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase()).collect::<Vec<_>>();
                if let Some(at) = parts.iter().position(|c| c == crate::core::sm86_fg::RUNTIME_DIR) {
                    if parts.get(at + 1).map(|c| c == "logs").unwrap_or(false) { continue; }
                }
            }
            let owned = manifest.as_ref().map(|m| {
                m.added.iter().any(|rel| game_dir.join(rel) == entry.path())
                    || m.replaced.iter().any(|item| game_dir.join(&item.rel) == entry.path())
            }).unwrap_or(false);
            if !owned {
                return Err(format!("Unmanaged file would be removed by renderer cleanup: {}. Move it out of the managed directory before installing; no files were changed.", entry.path().display()));
            }
        }
    }
    Ok(())
}

fn check_sm86_addon_conflicts(game_dir: &Path, mod_root: &Path, expected: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let path = mod_root.join("renodx-mfgunlock.addon64");
    if !path.exists() { return Ok(None); }
    let previous = crate::core::journal::read_manifest(game_dir);
    if previous.as_ref().map(|m| m.added.iter().any(|rel| game_dir.join(rel) == path)).unwrap_or(false)
        && crate::core::sm86_fg::matches_payload(&path, expected)
    {
        Ok(Some(path))
    } else {
        Err("An unmanaged or externally changed RenoDX MFG add-on conflicts with SM86. Resolve it explicitly before installing.".into())
    }
}

/// Joins an upstream-style `a/b/c` path component by component so journaled
/// paths use one separator style.
fn join_rel(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

fn deploy_sm86_files(
    opts: &DeployOptions,
    payload: &crate::core::sm86_fg::Sm86Payload,
    mod_root: &Path,
    previous_ini: Option<&str>,
    manifest: &mut ActiveManifest,
    log: &mut Vec<String>,
) -> Result<(), String> {
    use crate::core::sm86_fg;
    let backup = crate::core::journal::backup_dir(&opts.game_dir).join(manifest.backup_prefix.as_deref().unwrap_or(""));
    manifest.frame_gen_proxies.clear();
    for (name, _, _) in sm86_fg::PROXIES {
        let dest = mod_root.join(name);
        let rel = dest.strip_prefix(&opts.game_dir).map_err(|_| "SM86 proxies must be inside the game directory")?.to_string_lossy().to_string();
        manifest.frame_gen_proxies.push(rel);
        track_and_copy(manifest, &opts.game_dir, &backup, &payload.directory.join(name), &dest, "sm86_proxy", log).map_err(|e| e.to_string())?;
    }
    let ini = mod_root.join(sm86_fg::INI_NAME);
    let text = sm86_fg::configure_ini_with(previous_ini.unwrap_or(""), opts.mfg_multiplier, opts.sm86_settings.as_ref())?;
    track_and_write(manifest, &opts.game_dir, &backup, &ini, &text, "sm86_config", log).map_err(|e| e.to_string())?;
    track_and_copy(manifest, &opts.game_dir, &backup, &payload.directory.join(sm86_fg::NOTICE_NAME), &mod_root.join(sm86_fg::NOTICE_NAME), "sm86_notice", log).map_err(|e| e.to_string())?;
    // Backend, kernel pack and bundled runtime live in dlssg_sm86\ beside the proxy.
    let runtime_dir = mod_root.join(sm86_fg::RUNTIME_DIR);
    match fs::symlink_metadata(&runtime_dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("SM86 runtime target is not a directory: {}", runtime_dir.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(&runtime_dir).map_err(|e| e.to_string())?;
            let rel = runtime_dir.strip_prefix(&opts.game_dir).map_err(|_| "SM86 runtime must be inside the game directory")?.to_string_lossy().to_string();
            if !manifest.added_dirs.contains(&rel) { manifest.added_dirs.push(rel); }
        }
        Err(error) => return Err(error.to_string()),
    }
    for (rel, _) in sm86_fg::RUNTIME_FILES {
        track_and_copy(manifest, &opts.game_dir, &backup, &payload.directory.join(rel), &join_rel(mod_root, rel), "sm86_runtime", log).map_err(|e| e.to_string())?;
    }
    // Super Resolution / Ray Reconstruction packs: only what the written INI enables.
    // Preflight already hash-verified the packs for exactly these settings.
    let effective = sm86_fg::Sm86Settings::from_ini(&text);
    let needed = sm86_fg::Sm86Payload::pack_files(&effective);
    for (rel, _) in &needed {
        track_and_copy(manifest, &opts.game_dir, &backup, &payload.directory.join(rel), &join_rel(mod_root, rel), "sm86_pack", log).map_err(|e| e.to_string())?;
    }
    // A feature switched off leaves its previous pack behind (about 100 MB): drop
    // it when Studio put it there, before the journal is committed.
    for (rel, _) in sm86_fg::SR_FILES.iter().chain(sm86_fg::RR_FILES.iter()).filter(|f| !needed.contains(f)) {
        let dest = join_rel(mod_root, rel);
        let journal_rel = dest.strip_prefix(&opts.game_dir).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        if manifest.added.contains(&journal_rel) && dest.is_file() {
            fs::remove_file(&dest).map_err(|e| e.to_string())?;
            manifest.added.retain(|r| r != &journal_rel);
        }
    }
    Ok(())
}

fn remove_managed_sm86(game_dir: &Path) -> Result<(), String> {
    use crate::core::{framegen::FrameGenBackend, sm86_fg};
    let Some(mut manifest) = crate::core::journal::read_manifest(game_dir) else { return Ok(()); };
    if manifest.frame_gen_backend != Some(FrameGenBackend::DlssgSm86) { return Ok(()); }
    // Verify the entire set before removing anything. Never erase a DLL that
    // another mod has replaced since our install.
    for rel in &manifest.frame_gen_proxies {
        let path = game_dir.join(rel);
        if path.exists() && !sm86_fg::is_proxy(&path) {
            return Err(format!("Managed SM86 proxy changed externally: {}. Resolve the conflict before switching backends.", path.display()));
        }
    }
    let mut targets = manifest.frame_gen_proxies.clone();
    for rel in &manifest.frame_gen_proxies {
        let parent = Path::new(rel).parent().unwrap_or(Path::new(""));
        for name in [sm86_fg::INI_NAME, sm86_fg::NOTICE_NAME] {
            let target = parent.join(name).to_string_lossy().to_string();
            if !targets.contains(&target) { targets.push(target); }
        }
        for (runtime, _) in sm86_fg::RUNTIME_FILES.iter().chain(sm86_fg::SR_FILES.iter()).chain(sm86_fg::RR_FILES.iter()) {
            let target = parent.join(runtime).to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR);
            if !targets.contains(&target) { targets.push(target); }
        }
    }
    // Journal entries may mix `/` and `\` and differ in case; compare normalised.
    let norm = |s: &str| s.replace('/', "\\").to_ascii_lowercase();
    let wanted = targets.iter().map(|t| norm(t)).collect::<std::collections::HashSet<_>>();
    let added_now = manifest.added.clone();
    for rel in added_now.iter().filter(|r| wanted.contains(&norm(r))) {
        let path = game_dir.join(rel);
        if path.is_file() { fs::remove_file(&path).map_err(|e| e.to_string())?; }
    }
    for item in manifest.replaced.iter().filter(|r| wanted.contains(&norm(&r.rel))) {
        let path = game_dir.join(&item.rel);
        let original = crate::core::journal::restore::find_backup_file(&crate::core::journal::backup_dir(game_dir), manifest.backup_prefix.as_deref(), &item.rel);
        if !original.is_file() { return Err(format!("Original backup for {} not found", item.rel)); }
        fs::copy(original, &path).map_err(|e| e.to_string())?;
    }
    manifest.added.retain(|rel| !wanted.contains(&norm(rel)));
    // Remove the runtime directories this install created, deepest first. A
    // directory that still holds anything else (logs, user files) is kept.
    let mut dirs = manifest.added_dirs.iter()
        .filter(|rel| Path::new(rel.as_str()).components().next().map(|c| c.as_os_str() == std::ffi::OsStr::new(sm86_fg::RUNTIME_DIR)).unwrap_or(false)
            || rel.replace('/', std::path::MAIN_SEPARATOR_STR).split(std::path::MAIN_SEPARATOR).any(|part| part == sm86_fg::RUNTIME_DIR))
        .cloned().collect::<Vec<_>>();
    dirs.sort_by_key(|rel| std::cmp::Reverse(Path::new(rel).components().count()));
    for rel in dirs {
        if fs::remove_dir(game_dir.join(&rel)).is_ok() || !game_dir.join(&rel).exists() {
            manifest.added_dirs.retain(|d| d != &rel);
        }
    }
    manifest.frame_gen_proxies.clear();
    manifest.frame_gen_backend = Some(FrameGenBackend::None);
    save_manifest(game_dir, &manifest).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::optiscaler::{deploy_optiscaler_inner, deploy_optiscaler_with_bundle};
    use super::super::native::{deploy_native_dlss5_inner, deploy_native_dlss5_with_bundle};
    use super::super::feeder::{deploy_feeder_inner, deploy_feeder_with_bundle};
    use crate::core::ini::get_ini;
    use crate::core::journal::ManifestItem;
    use super::super::common::carry_forward_existing_backups;

    fn create_mock_pe64() -> Vec<u8> {
        let mut data = vec![0u8; 1024];
        data[0..2].copy_from_slice(b"MZ");
        data[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        data[0x80..0x84].copy_from_slice(b"PE\0\0");
        data[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
        data[0x94..0x96].copy_from_slice(&0xF0u16.to_le_bytes()); // SizeOfOptionalHeader
        data[0x98..0x9A].copy_from_slice(&0x020Bu16.to_le_bytes()); // PE32+ (64-bit) magic
        data
    }

    impl PayloadBundle {
        pub fn create_mock(temp: &Path) -> Self {
            let opti_dir = temp.join("mock_opti_payload");
            fs::create_dir_all(opti_dir.join("OptiScaler")).unwrap();
            let optiscaler_dll = opti_dir.join("OptiScaler.dll");
            fs::write(&optiscaler_dll, b"MOCK_OPTISCALER_PE_BYTES").unwrap();
            let optiscaler_ini = opti_dir.join("OptiScaler.ini");
            fs::write(&optiscaler_ini, b"[DlssNr]\nEnabled=false\n\n[Plugins]\nLoadReshade=true\n\n[FrameGen]\nExternal=false\n").unwrap();
        
            let nr_dll = temp.join("nvngx_dlssnr.dll");
            fs::write(&nr_dll, b"MOCK_DLSSNR_PE_BYTES").unwrap();
        
            let rtxmfg = temp.join("RTXMFG.dll");
            fs::write(&rtxmfg, b"MOCK_RTXMFG_PE_BYTES").unwrap();
        
            let reshade = temp.join("ReShade64.dll");
            fs::write(&reshade, b"MOCK_RESHADE_PE_BYTES").unwrap();
        
            let reshade32 = temp.join("ReShade32.dll");
            fs::write(&reshade32, b"MOCK_RESHADE32_PE_BYTES").unwrap();
        
            let renodx = temp.join("renodx-dlss5.addon64");
            fs::write(&renodx, b"MOCK_RENODX_PE_BYTES").unwrap();
        
            let fix = temp.join("dlss5-d3d12-fix.addon64");
            fs::write(&fix, b"MOCK_D3D12_FIX_PE_BYTES").unwrap();
        
            let mfgunlock = temp.join("renodx-mfgunlock.addon64");
            fs::write(&mfgunlock, b"MOCK_MFGUNLOCK_PE_BYTES").unwrap();
        
            let snippet = temp.join("nvngx.dll_dlssnr.dll");
            fs::write(&snippet, b"MOCK_SNIPPET_PE_BYTES").unwrap();
        
            let streamline_dir = temp.join("mock_streamline");
            fs::create_dir_all(&streamline_dir).unwrap();
            fs::write(streamline_dir.join("sl.interposer.dll"), b"MOCK_SL_INTERPOSER").unwrap();
            fs::write(streamline_dir.join("sl.common.dll"), b"MOCK_SL_COMMON").unwrap();
            fs::write(streamline_dir.join("sl.dlss_g.dll"), b"MOCK_SL_DLSSG").unwrap();
            fs::write(streamline_dir.join("sl.reflex.dll"), b"MOCK_SL_REFLEX").unwrap();
            fs::write(streamline_dir.join("sl.pcl.dll"), b"MOCK_SL_PCL").unwrap();
            fs::write(streamline_dir.join("nvngx_dlssg.dll"), b"MOCK_NVNGX_DLSSG").unwrap();
        
            let feeder_dir = temp.join("mock_feeder");
            let feeder_shaders = feeder_dir.join("feeder-shaders");
            fs::create_dir_all(feeder_shaders.join("Shaders")).unwrap();
            fs::create_dir_all(feeder_shaders.join("Textures")).unwrap();
            fs::write(feeder_shaders.join("Shaders").join("DLSS5_Feed.fx"), b"// mock feed").unwrap();
            fs::write(feeder_shaders.join("Shaders").join("vort_Motion.fx"), b"// mock motion").unwrap();
            fs::write(feeder_shaders.join("Shaders").join("DrawText.fxh"), b"// mock drawtext").unwrap();
            fs::write(feeder_shaders.join("Textures").join("FontAtlas.png"), b"MOCK_PNG").unwrap();
            let mock_addon64 = feeder_dir.join("dlss5-feed.addon64");
            fs::write(&mock_addon64, b"MOCK_FEEDER_ADDON_64").unwrap();
        
            let mock_addon32 = feeder_dir.join("dlss5-feed.addon32");
            fs::write(&mock_addon32, b"MOCK_FEEDER_ADDON_32").unwrap();
        
            let mock_host64 = feeder_dir.join("dlss5-feed-host64.exe");
            fs::write(&mock_host64, b"MOCK_FEEDER_HOST64_EXE").unwrap();
        
            let mock_feeder = crate::core::addons::FeederComponents {
                addon64: mock_addon64,
                addon32: Some(mock_addon32),
                host64: Some(mock_host64),
                shader_dir: feeder_shaders,
                vk_layer_dir: None,
            };
        
            let mock_dgvoodoo_dir = temp.join("mock_dgvoodoo");
            fs::create_dir_all(&mock_dgvoodoo_dir).unwrap();
            let mock_d3d9_x86 = mock_dgvoodoo_dir.join("D3D9_x86.dll");
            let mock_d3d9_x64 = mock_dgvoodoo_dir.join("D3D9_x64.dll");
            let mock_d3d8_x86 = mock_dgvoodoo_dir.join("D3D8_x86.dll");
            let mock_dg_conf = mock_dgvoodoo_dir.join("dgVoodoo.conf");
            fs::write(&mock_d3d9_x86, b"MOCK_DGVOODOO_D3D9_X86").unwrap();
            fs::write(&mock_d3d9_x64, b"MOCK_DGVOODOO_D3D9_X64").unwrap();
            fs::write(&mock_d3d8_x86, b"MOCK_DGVOODOO_D3D8_X86").unwrap();
            fs::write(&mock_dg_conf, b"[DirectX]\ndgVoodooWatermark = true\n[General]\nDisableAndPassThru = true\n").unwrap();
        
            let mock_dgvoodoo = crate::core::addons::DgVoodooComponents {
                d3d9_x86: mock_d3d9_x86,
                d3d9_x64: mock_d3d9_x64,
                d3d8_x86: Some(mock_d3d8_x86),
                conf: mock_dg_conf,
            };
        
            let dlss_dll = temp.join("nvngx_dlss.dll");
            fs::write(&dlss_dll, b"MOCK_DLSS_PE_BYTES").unwrap();
        
            PayloadBundle {
                sm86: None,
                optiscaler_dll,
                optiscaler_ini,
                optiscaler_dir: Some(opti_dir.join("OptiScaler")),
                nvngx_dlss_dll: Some(dlss_dll),
                nvngx_dlssnr_dll: Some(nr_dll),
                nvngx_snippet_dll: Some(snippet),
                rtxmfg_dll: Some(rtxmfg),
                reshade64_dll: Some(reshade),
                reshade32_dll: Some(reshade32),
                renodx_dlss5_addon: Some(renodx),
                dlss5_d3d12_fix_addon: Some(fix),
                renodx_mfgunlock_addon: Some(mfgunlock),
                feeder_components: Some(mock_feeder),
                streamline_dir: Some(streamline_dir),
                dgvoodoo: Some(mock_dgvoodoo),
            }
        }
    }

    use crate::core::state::STATE_TEST_MUTEX;

    fn sm86_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sm86-{name}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn corrupt_journal_blocks_deployment_before_renderer_mutations() {
        let game = sm86_test_dir("corrupt-deploy");
        fs::create_dir_all(game.join("_DLSS5_Backup")).unwrap();
        fs::write(game.join("_DLSS5_Backup/manifest.json"), b"{broken").unwrap();
        fs::write(game.join("dxgi.dll"), b"keep existing renderer").unwrap();
        let payloads = PayloadBundle::create_mock(&game.join("payloads"));
        let opts = DeployOptions { game_dir: game.clone(), ..Default::default() };
        fn must_not_deploy(_: &DeployOptions, _: &PayloadBundle) -> Result<DeployResult, String> {
            panic!("renderer must not run with an invalid journal");
        }
        let error = deploy_with_framegen(&opts, &payloads, InstallRoute::OptiScaler, must_not_deploy).unwrap_err();
        assert!(error.contains("Invalid installation journal"));
        assert_eq!(fs::read(game.join("dxgi.dll")).unwrap(), b"keep existing renderer");
        assert_eq!(fs::read(game.join("_DLSS5_Backup/manifest.json")).unwrap(), b"{broken");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn sm86_route_cleanup_rejects_unmanaged_directory_contents() {
        let game = sm86_test_dir("directory-ownership");
        fs::create_dir_all(game.join("reshade-shaders")).unwrap();
        fs::write(game.join("reshade-shaders/managed.fx"), b"managed").unwrap();
        save_manifest(&game, &ActiveManifest {
            added: vec!["reshade-shaders/managed.fx".into()],
            added_dirs: vec!["reshade-shaders".into()], ..Default::default()
        }).unwrap();
        assert!(check_cleanup_directory_ownership(&game, &game).is_ok());
        fs::write(game.join("reshade-shaders/user.fx"), b"user data").unwrap();
        assert!(check_cleanup_directory_ownership(&game, &game).is_err());
        assert_eq!(fs::read(game.join("reshade-shaders/user.fx")).unwrap(), b"user data");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn runtime_logs_do_not_block_a_reinstall() {
        let game = sm86_test_dir("runtime-logs");
        fs::create_dir_all(game.join("dlssg_sm86/logs")).unwrap();
        fs::write(game.join("dlssg_sm86/fg.dll"), b"managed").unwrap();
        save_manifest(&game, &ActiveManifest {
            added: vec!["dlssg_sm86\\fg.dll".into()],
            added_dirs: vec!["dlssg_sm86".into()], ..Default::default()
        }).unwrap();
        // The game has run: the runtime wrote its own log under dlssg_sm86\logs.
        fs::write(game.join("dlssg_sm86/logs/dlssg_sm86.log"), b"log").unwrap();
        assert!(check_cleanup_directory_ownership(&game, &game).is_ok());
        // Anything else the user put in the managed folder is still protected.
        fs::write(game.join("dlssg_sm86/user.txt"), b"user").unwrap();
        assert!(check_cleanup_directory_ownership(&game, &game).is_err());
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn updated_studio_owned_file_is_not_backed_up_as_an_original() {
        let root = sm86_test_dir("owned-update");
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        let backup = crate::core::journal::backup_dir(&game).join("originals/test");
        let src = root.join("notice.txt");
        let dest = game.join("custom_studio_file.dat");
        let mut manifest = ActiveManifest { backup_prefix: Some("originals/test".into()), ..Default::default() };
        fs::write(&src, b"version one").unwrap();
        track_and_copy(&mut manifest, &game, &backup, &src, &dest, "test", &mut Vec::new()).unwrap();
        fs::write(&src, b"version two, longer").unwrap();
        track_and_copy(&mut manifest, &game, &backup, &src, &dest, "test", &mut Vec::new()).unwrap();
        assert!(manifest.added.iter().any(|a| a == "custom_studio_file.dat"));
        assert!(manifest.replaced.is_empty(), "an owned file must not become a vanilla original");
        assert!(!backup.join("custom_studio_file.dat").exists());
        assert_eq!(fs::read(&dest).unwrap(), b"version two, longer");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_files_are_journaled_and_restore_preserves_original_ini() {
        use crate::core::{framegen::FrameGenBackend, sm86_fg};
        let root = sm86_test_dir("restore");
        let game = root.join("game");
        let bin = game.join("bin");
        let payload_dir = root.join("payload");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&payload_dir).unwrap();
        for (name, _, _) in sm86_fg::PROXIES { fs::write(payload_dir.join(name), b"synthetic proxy").unwrap(); }
        fs::write(payload_dir.join(sm86_fg::NOTICE_NAME), b"synthetic notices").unwrap();
        for (rel, _) in sm86_fg::RUNTIME_FILES {
            fs::create_dir_all(payload_dir.join(rel).parent().unwrap()).unwrap();
            fs::write(payload_dir.join(rel), b"synthetic runtime").unwrap();
        }
        let original = "; original\n[User]\nKeep=1\n";
        fs::write(bin.join(sm86_fg::INI_NAME), original).unwrap();
        fs::write(bin.join("user-mod.dll"), b"do not touch").unwrap();
        let opts = DeployOptions { game_dir: game.clone(), mfg_multiplier: 4, ..Default::default() };
        let mut manifest = ActiveManifest {
            frame_gen_backend: Some(FrameGenBackend::DlssgSm86),
            deployment_in_progress: true,
            backup_prefix: Some("originals/sm86-test".into()),
            ..Default::default()
        };
        deploy_sm86_files(&opts, &sm86_fg::Sm86Payload { directory: payload_dir }, &bin, Some(original), &mut manifest, &mut Vec::new()).unwrap();
        let saved = crate::core::journal::read_manifest(&game).unwrap();
        assert_eq!(saved.frame_gen_proxies.len(), 4);
        assert_eq!(saved.added.len(), 5 + sm86_fg::RUNTIME_FILES.len());
        assert_eq!(saved.replaced.len(), 1);
        for (rel, _) in sm86_fg::RUNTIME_FILES { assert!(bin.join(rel).is_file()); }
        assert_eq!(get_ini(&fs::read_to_string(bin.join(sm86_fg::INI_NAME)).unwrap(), "FrameGeneration", "MaxGeneratedFrames"), Some("3".into()));
        crate::core::journal::restore_game(&game).unwrap();
        assert_eq!(fs::read_to_string(bin.join(sm86_fg::INI_NAME)).unwrap(), original);
        assert_eq!(fs::read(bin.join("user-mod.dll")).unwrap(), b"do not touch");
        for (name, _, _) in sm86_fg::PROXIES { assert!(!bin.join(name).exists()); }
        assert!(!bin.join(sm86_fg::NOTICE_NAME).exists());
        assert!(!bin.join(sm86_fg::RUNTIME_DIR).exists(), "emptied runtime directories are removed");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_packs_follow_the_options_and_are_removed_when_switched_off() {
        use crate::core::{framegen::FrameGenBackend, sm86_fg};
        let root = sm86_test_dir("packs");
        let game = root.join("game");
        let bin = game.join("bin");
        let payload_dir = root.join("payload");
        fs::create_dir_all(&bin).unwrap();
        for (name, _, _) in sm86_fg::PROXIES { fs::create_dir_all(&payload_dir).unwrap(); fs::write(payload_dir.join(name), b"p").unwrap(); }
        fs::write(payload_dir.join(sm86_fg::NOTICE_NAME), b"n").unwrap();
        for (rel, _) in sm86_fg::RUNTIME_FILES.iter().chain(sm86_fg::SR_FILES.iter()).chain(sm86_fg::RR_FILES.iter()) {
            fs::create_dir_all(payload_dir.join(rel).parent().unwrap()).unwrap();
            fs::write(payload_dir.join(rel), b"x").unwrap();
        }
        let payload = sm86_fg::Sm86Payload { directory: payload_dir };
        let mut opts = DeployOptions { game_dir: game.clone(), mfg_multiplier: 3, ..Default::default() };
        opts.sm86_settings = Some(sm86_fg::Sm86Settings {
            super_resolution: sm86_fg::Sm86Accel::Performance,
            ray_reconstruction: sm86_fg::Sm86Accel::Precision,
            ..Default::default()
        });
        let mut manifest = ActiveManifest {
            frame_gen_backend: Some(FrameGenBackend::DlssgSm86),
            deployment_in_progress: true,
            backup_prefix: Some("originals/sm86-packs".into()),
            ..Default::default()
        };
        deploy_sm86_files(&opts, &payload, &bin, None, &mut manifest, &mut Vec::new()).unwrap();
        for (rel, _) in sm86_fg::SR_FILES.iter().chain(sm86_fg::RR_FILES.iter()) { assert!(bin.join(rel).is_file(), "{rel}"); }
        let ini = fs::read_to_string(bin.join(sm86_fg::INI_NAME)).unwrap();
        assert_eq!(get_ini(&ini, "SuperResolution", "Mode"), Some("Auto-PERF".into()));
        assert_eq!(get_ini(&ini, "RayReconstruction", "Mode"), Some("Mixed".into()));

        // Reinstall with Ray Reconstruction off: its pack goes, Super Resolution stays.
        opts.sm86_settings = Some(sm86_fg::Sm86Settings { super_resolution: sm86_fg::Sm86Accel::Performance, ..Default::default() });
        deploy_sm86_files(&opts, &payload, &bin, Some(&ini), &mut manifest, &mut Vec::new()).unwrap();
        for (rel, _) in sm86_fg::RR_FILES { assert!(!bin.join(rel).exists(), "{rel}"); }
        for (rel, _) in sm86_fg::SR_FILES { assert!(bin.join(rel).is_file(), "{rel}"); }

        // Every pack and runtime file is journaled so restore and backend switches own it.
        for (rel, _) in sm86_fg::RUNTIME_FILES.iter().chain(sm86_fg::SR_FILES.iter()) {
            let journaled = join_rel(Path::new(""), rel).to_string_lossy().to_string();
            assert!(manifest.added.iter().any(|a| a.ends_with(&journaled)), "{rel} is not journaled: {:?}", manifest.added);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_restore_keeps_runtime_directory_with_user_files() {
        use crate::core::{framegen::FrameGenBackend, sm86_fg};
        let root = sm86_test_dir("restore-logs");
        let game = root.join("game");
        let bin = game.join("bin");
        let payload_dir = root.join("payload");
        fs::create_dir_all(&bin).unwrap();
        for (name, _, _) in sm86_fg::PROXIES { fs::create_dir_all(&payload_dir).unwrap(); fs::write(payload_dir.join(name), b"p").unwrap(); }
        fs::write(payload_dir.join(sm86_fg::NOTICE_NAME), b"n").unwrap();
        for (rel, _) in sm86_fg::RUNTIME_FILES {
            fs::create_dir_all(payload_dir.join(rel).parent().unwrap()).unwrap();
            fs::write(payload_dir.join(rel), b"r").unwrap();
        }
        let opts = DeployOptions { game_dir: game.clone(), mfg_multiplier: 2, ..Default::default() };
        let mut manifest = ActiveManifest {
            frame_gen_backend: Some(FrameGenBackend::DlssgSm86),
            deployment_in_progress: true,
            backup_prefix: Some("originals/sm86-logs".into()),
            ..Default::default()
        };
        deploy_sm86_files(&opts, &sm86_fg::Sm86Payload { directory: payload_dir }, &bin, None, &mut manifest, &mut Vec::new()).unwrap();
        fs::create_dir_all(bin.join("dlssg_sm86/logs")).unwrap();
        fs::write(bin.join("dlssg_sm86/logs/dlssg_sm86.log"), b"runtime log").unwrap();
        crate::core::journal::restore_game(&game).unwrap();
        for (rel, _) in sm86_fg::RUNTIME_FILES { assert!(!bin.join(rel).exists()); }
        assert_eq!(fs::read(bin.join("dlssg_sm86/logs/dlssg_sm86.log")).unwrap(), b"runtime log");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_failed_copy_is_recoverable_from_write_ahead_journal() {
        let game = sm86_test_dir("failed-copy");
        let mut manifest = ActiveManifest {
            frame_gen_backend: Some(crate::core::framegen::FrameGenBackend::DlssgSm86),
            backup_prefix: Some("originals/test".into()), ..Default::default()
        };
        let dest = game.join("original.cfg");
        fs::write(&dest, b"original").unwrap();
        let result = track_and_copy(&mut manifest, &game, &game.join("_DLSS5_Backup/originals/test"), &game.join("missing.dll"), &dest, "config", &mut Vec::new());
        assert!(result.is_err());
        assert_eq!(crate::core::journal::read_manifest(&game).unwrap().replaced.len(), 1);
        crate::core::journal::restore_game(&game).unwrap();
        assert_eq!(fs::read(dest).unwrap(), b"original");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn sm86_reinstall_carries_original_config_and_added_ownership() {
        let game = sm86_test_dir("reinstall");
        let old_backup = game.join("_DLSS5_Backup/originals/first");
        fs::create_dir_all(&old_backup).unwrap();
        fs::write(old_backup.join("dlssg_sm86.ini"), b"original config").unwrap();
        let old = ActiveManifest {
            backup_prefix: Some("originals/first".into()),
            frame_gen_proxies: vec!["dbghelp.dll".into()],
            added: vec!["dbghelp.dll".into(), "dlssg_sm86_THIRD_PARTY_NOTICES.txt".into()],
            replaced: vec![ManifestItem { rel: "dlssg_sm86.ini".into(), ..Default::default() }],
            ..Default::default()
        };
        save_manifest(&game, &old).unwrap();
        let mut next = ActiveManifest::default();
        let next_backup = game.join("_DLSS5_Backup/originals/second");
        carry_forward_existing_backups(&game, &next_backup, &mut next, &mut Vec::new()).unwrap();
        assert_eq!(next.added, old.added);
        assert_eq!(next.frame_gen_proxies, old.frame_gen_proxies);
        assert_eq!(next.replaced.len(), 1);
        assert_eq!(fs::read(next_backup.join("dlssg_sm86.ini")).unwrap(), b"original config");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn sm86_backend_switch_refuses_externally_replaced_proxy() {
        let game = sm86_test_dir("changed-proxy");
        fs::write(game.join("version.dll"), b"another mod").unwrap();
        save_manifest(&game, &ActiveManifest {
            frame_gen_backend: Some(crate::core::framegen::FrameGenBackend::DlssgSm86),
            frame_gen_proxies: vec!["version.dll".into()],
            added: vec!["version.dll".into()], ..Default::default()
        }).unwrap();
        assert!(remove_managed_sm86(&game).is_err());
        assert!(crate::core::journal::restore_game(&game).is_err());
        assert_eq!(fs::read(game.join("version.dll")).unwrap(), b"another mod");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn old_manifests_default_to_no_sm86_backend() {
        let manifest: ActiveManifest = serde_json::from_str(r#"{"route":"native","version":1}"#).unwrap();
        assert_eq!(manifest.frame_gen_backend, None);
        assert!(manifest.frame_gen_proxies.is_empty());
    }

    #[test]
    fn sm86_switch_removes_only_a_manifest_owned_ada_addon() {
        let game = sm86_test_dir("ada-conflict");
        let addon = game.join("renodx-mfgunlock.addon64");
        fs::write(&addon, b"ada addon").unwrap();
        assert!(check_sm86_addon_conflicts(&game, &game, Some(&addon)).is_err());
        save_manifest(&game, &ActiveManifest {
            added: vec!["renodx-mfgunlock.addon64".into()], ..Default::default()
        }).unwrap();
        assert!(check_sm86_addon_conflicts(&game, &game, None).is_err());
        assert_eq!(check_sm86_addon_conflicts(&game, &game, Some(&addon)).unwrap(), Some(addon.clone()));
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn sm86_disabling_restores_original_config_and_clears_metadata() {
        use crate::core::{framegen::FrameGenBackend, sm86_fg};
        let game = sm86_test_dir("disable");
        let backup = game.join("_DLSS5_Backup/originals/first");
        fs::create_dir_all(&backup).unwrap();
        fs::write(backup.join(sm86_fg::INI_NAME), b"user original").unwrap();
        fs::write(game.join(sm86_fg::INI_NAME), b"managed ini").unwrap();
        fs::write(game.join(sm86_fg::NOTICE_NAME), b"managed notices").unwrap();
        save_manifest(&game, &ActiveManifest {
            frame_gen_backend: Some(FrameGenBackend::DlssgSm86),
            frame_gen_proxies: vec!["version.dll".into(), "dbghelp.dll".into()],
            added: vec!["version.dll".into(), "dbghelp.dll".into(), sm86_fg::NOTICE_NAME.into()],
            replaced: vec![ManifestItem { rel: sm86_fg::INI_NAME.into(), ..Default::default() }],
            backup_prefix: Some("originals/first".into()), ..Default::default()
        }).unwrap();
        remove_managed_sm86(&game).unwrap();
        let manifest = crate::core::journal::read_manifest(&game).unwrap();
        assert_eq!(manifest.frame_gen_backend, Some(FrameGenBackend::None));
        assert!(manifest.frame_gen_proxies.is_empty());
        assert!(manifest.added.is_empty());
        assert_eq!(fs::read(game.join(sm86_fg::INI_NAME)).unwrap(), b"user original");
        assert!(!game.join(sm86_fg::NOTICE_NAME).exists());
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn restore_missing_original_keeps_active_journal_and_current_file() {
        let game = sm86_test_dir("missing-original");
        fs::write(game.join("original.cfg"), b"current").unwrap();
        save_manifest(&game, &ActiveManifest {
            replaced: vec![ManifestItem { rel: "original.cfg".into(), ..Default::default() }],
            backup_prefix: Some("originals/missing".into()), ..Default::default()
        }).unwrap();
        assert!(crate::core::journal::restore_game(&game).is_err());
        assert!(crate::core::journal::read_manifest(&game).is_some());
        assert_eq!(fs::read(game.join("original.cfg")).unwrap(), b"current");
        fs::remove_dir_all(game).unwrap();
    }

    fn sm86_injection_game(name: &str) -> (PathBuf, PathBuf) {
        let root = sm86_test_dir(name);
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        let mut executable = create_mock_pe64();
        executable.resize(10000, 0);
        executable[1000..1017].copy_from_slice(b"D3D12CreateDevice");
        fs::write(game.join("SrOnlyGame.exe"), executable).unwrap();
        // Any real PE with a 2+ file version stands in for a DLSS 2+ runtime;
        // DLSS 1.x and unversioned files are refused as injection inputs.
        fs::copy(r"C:\Windows\System32\kernel32.dll", game.join("nvngx_dlss.dll")).unwrap();
        (root, game)
    }

    fn sm86_injection_opts(game: &Path) -> DeployOptions {
        DeployOptions {
            game_dir: game.to_path_buf(), exe_path: game.join("SrOnlyGame.exe"), api: "DirectX 12".into(),
            mfg_multiplier: 4, frame_gen_backend: Some(crate::core::framegen::FrameGenBackend::DlssgSm86),
            frame_gen_gpu: Some(crate::core::gpu::GpuInfo { name: "NVIDIA GeForce RTX 3080".into(), vendor_id: 0x10de, device_id: 0, dedicated_video_memory: 0, is_rtx_40: false, driver_version: None }),
            ..Default::default()
        }
    }

    #[test]
    fn sm86_injection_feeds_dlssg_from_an_isolated_streamline_stack() {
        let (root, game) = sm86_injection_game("inject-render");
        let payloads = PayloadBundle::create_mock(&root.join("payloads"));
        deploy_optiscaler_inner(&sm86_injection_opts(&game), &payloads).unwrap();
        let ini = fs::read_to_string(game.join("OptiScaler.ini")).unwrap();
        assert_eq!(get_ini(&ini, "FrameGen", "FGInput"), Some("upscaler".into()));
        assert_eq!(get_ini(&ini, "FrameGen", "FGOutput"), Some("dlssg".into()));
        assert_eq!(get_ini(&ini, "FrameGen", "External"), Some("true".into()));
        assert_eq!(get_ini(&ini, "DLSSG", "AdaMfgUnlock"), Some("false".into()));
        for name in OPTISCALER_STREAMLINE_FILES {
            assert!(game.join("OptiScaler").join("streamline").join(name).is_file(), "{name}");
        }
        // No root DLSS-G: route switches remove only the OptiScaler directory.
        assert!(!game.join("nvngx_dlssg.dll").exists());
        assert!(!game.join("sl.interposer.dll").exists());
        // Reinstalls must keep classifying the game as injected.
        assert_eq!(crate::core::framegen::sm86_injection(&game).unwrap(), Some(crate::core::framegen::Sm86Injection { needs_dlss_runtime: false }));
        crate::core::journal::restore_game(&game).unwrap();
        assert!(!game.join("OptiScaler").join("streamline").join("sl.dlss_g.dll").exists());
        assert_eq!(fs::read(game.join("nvngx_dlss.dll")).unwrap(), fs::read(r"C:\Windows\System32\kernel32.dll").unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_injection_replaces_xess_with_studio_dlss_inside_optiscaler() {
        let (root, game) = sm86_injection_game("inject-xess");
        fs::remove_file(game.join("nvngx_dlss.dll")).unwrap();
        fs::write(game.join("libxess.dll"), b"original XeSS runtime").unwrap();
        let payloads = PayloadBundle::create_mock(&root.join("payloads"));
        deploy_optiscaler_inner(&sm86_injection_opts(&game), &payloads).unwrap();
        assert_eq!(fs::read(game.join("OptiScaler").join("nvngx_dlss.dll")).unwrap(), b"MOCK_DLSS_PE_BYTES");
        assert!(!game.join("nvngx_dlss.dll").exists());
        assert_eq!(get_ini(&fs::read_to_string(game.join("OptiScaler.ini")).unwrap(), "FrameGen", "FGInput"), Some("upscaler".into()));
        // The managed DLSS copy must never turn the game into a DLSS title.
        assert_eq!(crate::core::framegen::sm86_injection(&game).unwrap(), Some(crate::core::framegen::Sm86Injection { needs_dlss_runtime: true }));
        crate::core::journal::restore_game(&game).unwrap();
        assert!(!game.join("OptiScaler").join("nvngx_dlss.dll").exists());
        assert_eq!(fs::read(game.join("libxess.dll")).unwrap(), b"original XeSS runtime");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_injection_without_dlss_requires_the_dlss_runtime_payload() {
        let _state_lock = STATE_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let (root, game) = sm86_injection_game("inject-xess-preflight");
        fs::remove_file(game.join("nvngx_dlss.dll")).unwrap();
        fs::write(game.join("libxess.dll"), b"original XeSS runtime").unwrap();
        let mut payloads = PayloadBundle::create_mock(&root.join("payloads"));
        payloads.nvngx_dlss_dll = None;
        let error = deploy_optiscaler_with_bundle(&sm86_injection_opts(&game), &payloads).unwrap_err();
        assert!(error.contains("nvngx_dlss.dll"), "{error}");
        assert!(crate::core::journal::read_manifest(&game).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sm86_injection_preflight_rejects_before_changing_files() {
        let _state_lock = STATE_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let (root, game) = sm86_injection_game("inject-preflight");
        let mut payloads = PayloadBundle::create_mock(&root.join("payloads"));
        let mut opts = sm86_injection_opts(&game);
        opts.mfg_multiplier = 6;
        let error = deploy_optiscaler_with_bundle(&opts, &payloads).unwrap_err();
        assert!(error.contains("4x"), "{error}");
        opts.mfg_multiplier = 4;
        payloads.streamline_dir = None;
        let error = deploy_optiscaler_with_bundle(&opts, &payloads).unwrap_err();
        assert!(error.contains("Streamline"), "{error}");
        // Native and Feeder routes cannot inject DLSS-G.
        assert!(deploy_native_dlss5_with_bundle(&opts, &payloads).is_err());
        assert!(crate::core::journal::read_manifest(&game).is_none());
        assert!(!game.join("OptiScaler.ini").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Downloads about 120 MB of pinned DLLs; copies them as data without loading them"]
    fn sm86_verified_payload_lifecycle() {
        use crate::core::{framegen::FrameGenBackend, gpu::GpuInfo, sm86_fg};
        let _state_lock = STATE_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let root = sm86_test_dir("verified-lifecycle");
        let game = root.join("game");
        let bin = game.join("bin").join("x64");
        fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("SyntheticGame.exe");
        let mut executable = create_mock_pe64();
        executable.resize(10000, 0);
        executable[1000..1017].copy_from_slice(b"D3D12CreateDevice");
        fs::write(&exe, executable).unwrap();
        let originals = [
            ("D3D12Core.dll", "original D3D12 runtime"),
            ("dxgi.dll", "original game graphics library"),
            ("nvngx_dlss.dll", "original SR runtime"),
            ("nvngx_dlssg.dll", "original FG runtime"),
            ("sl.interposer.dll", "original interposer"),
            ("sl.dlss_g.dll", "original FG plugin"),
            (sm86_fg::INI_NAME, "; preserve original\n[Custom]\nKeep=1\n"),
            ("user-mod.dll", "unrelated user data"),
        ];
        for (name, contents) in originals { fs::write(bin.join(name), contents).unwrap(); }
        let mut payloads = PayloadBundle::create_mock(&root.join("payloads"));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        payloads.sm86 = Some(runtime.block_on(sm86_fg::ensure_payload(&mut Vec::new())).unwrap());
        let mut opts = DeployOptions {
            game_name: Some("Synthetic SM86 integration test".into()),
            game_dir: game.clone(), exe_path: exe, api: "DirectX 12".into(),
            mfg_multiplier: 4, frame_gen_backend: Some(FrameGenBackend::DlssgSm86),
            frame_gen_gpu: Some(GpuInfo { name: "NVIDIA GeForce RTX 3080".into(), vendor_id: 0x10de, device_id: 0, dedicated_video_memory: 0, is_rtx_40: false, driver_version: None }),
            ..Default::default()
        };
        // Preflight must leave the game unchanged when a slot has a foreign owner.
        fs::write(bin.join("dbghelp.dll"), b"foreign mod").unwrap();
        assert!(deploy_native_dlss5_with_bundle(&opts, &payloads).is_err());
        assert!(crate::core::journal::read_manifest(&game).is_none());
        assert_eq!(fs::read(bin.join("dxgi.dll")).unwrap(), originals[1].1.as_bytes());
        fs::remove_file(bin.join("dbghelp.dll")).unwrap();

        // Upgrade a real legacy-pinned installation. Legacy hashes remain
        // recognized for ownership/recovery, but cannot be supplied as a new payload.
        deploy_native_dlss5_with_bundle(&opts, &payloads).unwrap();
        let legacy = root.join("legacy-payload");
        for (name, source, hash) in sm86_fg::LEGACY_PROXIES {
            let url = format!("https://raw.githubusercontent.com/sdli1995/dlssg_for_sm86/{}/{source}", sm86_fg::LEGACY_RELEASE_COMMIT);
            runtime.block_on(crate::core::downloader::download_file_with_sha256(&url, &legacy.join(name), hash)).unwrap();
            fs::copy(legacy.join(name), bin.join(name)).unwrap();
            assert!(sm86_fg::is_proxy(&bin.join(name)));
        }
        assert!(sm86_fg::Sm86Payload { directory: legacy }.verify().is_err());
        let legacy_ini = sm86_fg::configure_ini(originals[6].1, 2).unwrap();
        fs::write(bin.join(sm86_fg::INI_NAME), &legacy_ini).unwrap();
        let legacy_manifest = fs::read(crate::core::journal::backup_dir(&game).join("manifest.json")).unwrap();
        assert!(crate::core::scan::scan_game_directory(&game).unwrap().mfg_unlock_installed);
        fn fail_during_version_upgrade(opts: &DeployOptions, payloads: &PayloadBundle) -> Result<DeployResult, String> {
            deploy_native_dlss5_inner(opts, payloads)?;
            let root = opts.exe_path.parent().unwrap();
            fs::copy(payloads.sm86.as_ref().unwrap().directory.join("version.dll"), root.join("version.dll")).unwrap();
            Err("Simulated interruption during SM86 version upgrade".into())
        }
        let upgrade_error = deploy_with_framegen(&opts, &payloads, InstallRoute::Native, fail_during_version_upgrade).unwrap_err();
        assert!(upgrade_error.contains("previous installation restored"), "{upgrade_error}");
        for (name, _, hash) in sm86_fg::LEGACY_PROXIES {
            assert_eq!(crate::core::downloader::compute_sha256(&bin.join(name)).unwrap(), hash);
        }
        assert_eq!(fs::read_to_string(bin.join(sm86_fg::INI_NAME)).unwrap(), legacy_ini);
        assert_eq!(fs::read(crate::core::journal::backup_dir(&game).join("manifest.json")).unwrap(), legacy_manifest);

        for deploy in [deploy_native_dlss5_with_bundle, deploy_native_dlss5_with_bundle, deploy_optiscaler_with_bundle, deploy_feeder_with_bundle] {
            let result = deploy(&opts, &payloads).unwrap();
            assert!(result.success);
            for (name, _, hash) in sm86_fg::PROXIES {
                assert_eq!(crate::core::downloader::compute_sha256(&bin.join(name)).unwrap(), hash);
            }
            assert!(!bin.join("renodx-mfgunlock.addon64").exists());
            assert!(!bin.join("RTXMFG-Universal.json").exists());
            assert_eq!(fs::read(bin.join("sl.interposer.dll")).unwrap(), originals[4].1.as_bytes());
            let manifest = crate::core::journal::read_manifest(&game).unwrap();
            assert_eq!(manifest.frame_gen_backend, Some(FrameGenBackend::DlssgSm86));
            assert_eq!(manifest.frame_gen_proxies.len(), 4);
            if manifest.route == "optiscaler" {
                assert_eq!(get_ini(&fs::read_to_string(bin.join("OptiScaler.ini")).unwrap(), "FrameGen", "External"), Some("true".into()));
            }
        }
        // A failure after the renderer and SM86 proxies/INI have changed must
        // recover the entire previous installation, not uninstall it.
        let before_manifest = fs::read(crate::core::journal::backup_dir(&game).join("manifest.json")).unwrap();
        let before_files: Vec<_> = walkdir::WalkDir::new(&game).into_iter()
            .filter_entry(|entry| entry.file_name() != "_DLSS5_Backup")
            .map(|entry| entry.unwrap()).filter(|entry| entry.file_type().is_file())
            .map(|entry| (entry.path().strip_prefix(&game).unwrap().to_path_buf(), fs::read(entry.path()).unwrap()))
            .collect();
        let local_payload = root.join("failure-payload");
        fs::create_dir_all(&local_payload).unwrap();
        let verified = payloads.sm86.as_ref().unwrap().directory.clone();
        for name in sm86_fg::PROXIES.iter().map(|p| p.0).chain(std::iter::once(sm86_fg::NOTICE_NAME)) {
            fs::copy(verified.join(name), local_payload.join(name)).unwrap();
        }
        for (rel, _) in sm86_fg::RUNTIME_FILES {
            fs::create_dir_all(local_payload.join(rel).parent().unwrap()).unwrap();
            fs::copy(verified.join(rel), local_payload.join(rel)).unwrap();
        }
        payloads.sm86 = Some(sm86_fg::Sm86Payload { directory: local_payload.clone() });
        fn fail_late(opts: &DeployOptions, payloads: &PayloadBundle) -> Result<DeployResult, String> {
            let result = deploy_native_dlss5_inner(opts, payloads)?;
            // Preflight already verified the payload. Emulate a source becoming
            // unavailable just before the last tracked SM86 copy.
            fs::remove_file(payloads.sm86.as_ref().unwrap().directory.join(crate::core::sm86_fg::NOTICE_NAME)).unwrap();
            Ok(result)
        }
        fn fail_late_same_route(opts: &DeployOptions, payloads: &PayloadBundle) -> Result<DeployResult, String> {
            let result = deploy_feeder_inner(opts, payloads)?;
            fs::remove_file(payloads.sm86.as_ref().unwrap().directory.join(crate::core::sm86_fg::NOTICE_NAME)).unwrap();
            Ok(result)
        }
        opts.mfg_multiplier = 2;
        let failures: [(InstallRoute, fn(&DeployOptions, &PayloadBundle) -> Result<DeployResult, String>); 2] = [
            (InstallRoute::Native, fail_late),
            (InstallRoute::Feeder, fail_late_same_route),
        ];
        for (route, failing_renderer) in failures {
        fs::copy(verified.join(sm86_fg::NOTICE_NAME), local_payload.join(sm86_fg::NOTICE_NAME)).unwrap();
        let failure = deploy_with_framegen(&opts, &payloads, route, failing_renderer).unwrap_err();
        assert!(failure.contains("previous installation restored"), "{failure}");
        assert_eq!(fs::read(crate::core::journal::backup_dir(&game).join("manifest.json")).unwrap(), before_manifest);
        for (rel, bytes) in &before_files { assert_eq!(fs::read(game.join(rel)).unwrap(), *bytes, "Failed reinstall changed {}", rel.display()); }
        let after_count = walkdir::WalkDir::new(&game).into_iter()
            .filter_entry(|entry| entry.file_name() != "_DLSS5_Backup")
            .map(|entry| entry.unwrap()).filter(|entry| entry.file_type().is_file()).count();
        assert_eq!(after_count, before_files.len(), "Failed reinstall left new files behind");
        assert!(!crate::core::install_checkpoint::is_pending(&game));
        }
        payloads.sm86 = Some(sm86_fg::Sm86Payload { directory: verified });
        opts.mfg_multiplier = 4;

        // Copilot's slot-specific recognizer must also drive scan-time status.
        assert!(crate::core::scan::scan_game_directory(&game).unwrap().mfg_unlock_installed);
        fs::copy(bin.join("version.dll"), bin.join("winmm.dll")).unwrap();
        assert!(!sm86_fg::is_proxy(&bin.join("winmm.dll")));
        assert!(!crate::core::scan::scan_game_directory(&game).unwrap().mfg_unlock_installed);
        assert!(deploy_native_dlss5_with_bundle(&opts, &payloads).is_err());
        fs::copy(payloads.sm86.as_ref().unwrap().directory.join("winmm.dll"), bin.join("winmm.dll")).unwrap();

        // Switch to Ada, then RTXMFG, then SM86: no two FG backends may coexist.
        opts.frame_gen_backend = Some(FrameGenBackend::RenoDxAda);
        assert!(deploy_native_dlss5_with_bundle(&opts, &payloads).is_err(), "Ada backend must reject an Ampere GPU");
        opts.frame_gen_gpu.as_mut().unwrap().name = "NVIDIA GeForce RTX 4080".into();
        deploy_native_dlss5_with_bundle(&opts, &payloads).unwrap();
        for (name, _, _) in sm86_fg::PROXIES { assert!(!bin.join(name).exists()); }
        assert_eq!(fs::read_to_string(bin.join(sm86_fg::INI_NAME)).unwrap(), originals[6].1);
        opts.frame_gen_backend = Some(FrameGenBackend::RtxMfg);
        deploy_optiscaler_with_bundle(&opts, &payloads).unwrap();
        opts.frame_gen_backend = Some(FrameGenBackend::DlssgSm86);
        opts.frame_gen_gpu.as_mut().unwrap().name = "NVIDIA GeForce RTX 3080".into();
        deploy_optiscaler_with_bundle(&opts, &payloads).unwrap();
        assert!(!bin.join("RTXMFG-Universal.json").exists());
        fs::write(bin.join("version.dll"), b"changed externally").unwrap();
        assert!(crate::core::journal::restore_game(&game).is_err());
        assert_eq!(fs::read(bin.join("version.dll")).unwrap(), b"changed externally");
        fs::copy(payloads.sm86.as_ref().unwrap().directory.join("version.dll"), bin.join("version.dll")).unwrap();
        crate::core::journal::restore_game(&game).unwrap();
        for (name, contents) in originals { assert_eq!(fs::read(bin.join(name)).unwrap(), contents.as_bytes(), "Original file was not restored: {name}"); }
        for (name, _, _) in sm86_fg::PROXIES { assert!(!bin.join(name).exists()); }
        assert!(!bin.join(sm86_fg::NOTICE_NAME).exists());
        assert!(!crate::core::journal::has_backup_available(&game));

        // Injection on an SR-only game: real proxies next to OptiScaler's own
        // Streamline stack, reinstallable and fully restorable.
        let (inject_root, inject_game) = sm86_injection_game("verified-injection");
        let inject_opts = sm86_injection_opts(&inject_game);
        for _ in 0..2 {
            deploy_optiscaler_with_bundle(&inject_opts, &payloads).unwrap();
            for (name, _, hash) in sm86_fg::PROXIES {
                assert_eq!(crate::core::downloader::compute_sha256(&inject_game.join(name)).unwrap(), hash);
            }
            let ini = fs::read_to_string(inject_game.join("OptiScaler.ini")).unwrap();
            assert_eq!(get_ini(&ini, "FrameGen", "FGOutput"), Some("dlssg".into()));
            assert_eq!(crate::core::journal::read_manifest(&inject_game).unwrap().frame_gen_backend, Some(FrameGenBackend::DlssgSm86));
        }
        crate::core::journal::restore_game(&inject_game).unwrap();
        for (name, _, _) in sm86_fg::PROXIES { assert!(!inject_game.join(name).exists()); }
        assert!(!inject_game.join("OptiScaler.ini").exists());
        assert!(!inject_game.join("OptiScaler").join("streamline").join("sl.dlss_g.dll").exists());
        assert_eq!(fs::read(inject_game.join("nvngx_dlss.dll")).unwrap(), fs::read(r"C:\Windows\System32\kernel32.dll").unwrap());
        fs::remove_dir_all(inject_root).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
