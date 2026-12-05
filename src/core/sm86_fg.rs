//! External, pinned dlssg_for_sm86 payload. No upstream code or binaries are
//! linked into Studio. Hashes cover the signed proxies, backend, kernel pack and
//! bundled DLSS-G runtime at RELEASE_COMMIT.
use crate::core::{downloader, ini::set_ini, journal};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const RELEASE_VERSION: &str = "0.4.3";
pub const RELEASE_COMMIT: &str = "75f8cd65fa45a2166b50879c18c57d7f3d03f33c";
pub const INI_NAME: &str = "dlssg_sm86.ini";
pub const NOTICE_NAME: &str = "dlssg_sm86_THIRD_PARTY_NOTICES.txt";

// (installed name, upstream path, SHA-256). These are distinct forwarding
// builds: do not rename version.dll to manufacture the other three proxies.
pub const PROXIES: [(&str, &str, &str); 4] = [
    (
        "version.dll",
        "version.dll",
        "db33d7c17abbe52c0f67a6efccb22831221535368b93d7da174512d53c91d5b6",
    ),
    (
        "winmm.dll",
        "alternatives/winmm.dll",
        "4280a3feef70d8bdfbbb4cccaaba4b9b9f281acfd406618842b633c84ed95734",
    ),
    (
        "dbghelp.dll",
        "alternatives/dbghelp.dll",
        "3d5cdfa3ac304d11e3dd660fec7d79ea748ee5728de8a4be46378a2a4b966b88",
    ),
    (
        "dinput8.dll",
        "alternatives/dinput8.dll",
        "2665009c2c35e8dc54f90da2c593a47d0ecfe53ec5321d8c54ae6dd4a8f9a156",
    ),
];
// Recognition only: keep 0.3.4 / 0.3.5 installations owned across an upgrade so
// they can be replaced, rolled back, or restored. New deployments verify only 0.4.3.
pub const LEGACY_RELEASE_COMMIT: &str = "196fcb61ef414992a6bef2d237ff609aab09f0d9";
pub const LEGACY_PROXIES: [(&str, &str, &str); 4] = [
    ("version.dll", "version.dll", "575c9bb475c836cef3c40d7195656955e14220aa9f0f7dde9d817a91911cb85f"),
    ("winmm.dll", "alternatives/winmm.dll", "84bfa1c4a68711439a92400cce5f80ce0ba3378caefb17b85e388a0fb60bc53c"),
    ("dbghelp.dll", "alternatives/dbghelp.dll", "50e1c50cb45a5512bcead3ea22da560776db67f7ab8f7fe9c583b4ecee7b7a41"),
    ("dinput8.dll", "alternatives/dinput8.dll", "ccc0fc43f9ac1a622f37c71ea480dd75641cb6426af8023ed344a89189af5c8c"),
];
const NOTICE_HASH: &str = "4963071aad4988b4b2323a35eb36ae0fbb23faba3d50be03cf0d85313f5206b9";

/// Directory beside the proxy that holds the backend, kernel pack and runtime.
pub const RUNTIME_DIR: &str = "dlssg_sm86";
/// (path relative to the game's proxy directory and to the upstream repository,
/// SHA-256). Without `fg_kernels.dll` frame generation does not start. The
/// XeSS-FG pack (`xefg\xefg_kernels.dll`, 24 MB) is not deployed because Studio
/// always selects `Engine=DLSS`; the Super Resolution / Ray Reconstruction packs
/// are not deployed either and those switches stay off.
pub const RUNTIME_FILES: [(&str, &str); 3] = [
    ("dlssg_sm86/backend/sm86_backend.dll", "bc2cb4a266c8248cf77c02eddb2da6f32a04b3f52f7c5d339403dad84a3da10f"),
    ("dlssg_sm86/kernels/fg_kernels.dll", "d57cbe0edb456da92fe61220a881b176e2d88190c1e4723f846842205dfa3bbf"),
    ("dlssg_sm86/runtime/nvngx_dlssg.dll", "cadee1aa6db3907babdc3285da2aebc4553d92b89c38ba3eae8abd8bba1bea72"),
];
/// Super Resolution / Ray Reconstruction packs. The upstream repository does not
/// track them: they only ship in the release archive, whose SHA-256 is pinned.
pub const PACK_ARCHIVE_URL: &str = "https://github.com/sdli1995/dlssg_for_sm86/releases/download/0.4.3/dlssg-release-0.4.3-x64.zip";
pub const PACK_ARCHIVE_SHA256: &str = "abc7ea3813d95558d6d46f5618145d35e413d897f61409e507e5ea951c009560";
pub const SR_FILES: [(&str, &str); 2] = [
    ("dlssg_sm86/sr/nvngx_dlss.dll", "858ccff96360c3098db9264cd6f13d04a027e09b6ce7ad5bbc297570e824b4f2"),
    ("dlssg_sm86/sr/sr_kernels.dll", "eff57889e9f1a0a8a689c9d42f9d38c1ae6e978952eed04169d0c4da23ea6816"),
];
pub const RR_FILES: [(&str, &str); 2] = [
    ("dlssg_sm86/rr/nvngx_dlssd.dll", "8be37e0da7a04852a84e45315f7d231ca59a3c3c71f6b4ea9680e883966b3cbf"),
    ("dlssg_sm86/rr/rr_kernels.dll", "8e4695b6c80ebd3bf647c0fe8e5ecbef09fe660ca20e0e45a5d49b3a99088364"),
];
/// 0.3.5 proxies (self-contained 310.9 builds). Recognition only, so managed
/// 0.3.5 installations can be upgraded, rolled back and removed.
pub const LEGACY_PROXIES_035: [(&str, &str, &str); 4] = [
    ("version.dll", "version.dll", "c3934a09399f022504227c72df0bf8c0de55f9a08880dddde898c5262cefa838"),
    ("winmm.dll", "alternatives/winmm.dll", "bc3cef25c1ccbbdccdd93db9fae845104bb6c71fd433240e26641881a7e46658"),
    ("dbghelp.dll", "alternatives/dbghelp.dll", "dfe7f44baa68d237dfe040d4b4cfc9bd44b01e661f3051996db1144e6bb388cb"),
    ("dinput8.dll", "alternatives/dinput8.dll", "4fbad08bb9360a1cd1309a82586353484fe64b7220199344ab83fae308176c6b"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sm86Payload {
    pub directory: PathBuf,
}

impl Sm86Payload {
    pub fn verify(&self) -> Result<(), String> {
        for (name, _, hash) in PROXIES {
            verify_hash(&self.directory.join(name), hash)?;
        }
        for (rel, hash) in RUNTIME_FILES {
            verify_hash(&self.directory.join(rel), hash)?;
        }
        verify_hash(&self.directory.join(NOTICE_NAME), NOTICE_HASH)
    }
}

fn verify_hash(path: &Path, expected: &str) -> Result<(), String> {
    let actual =
        downloader::compute_sha256(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if actual != expected {
        return Err(format!("SM86 integrity check failed: {}", path.display()));
    }
    Ok(())
}

impl Sm86Payload {
    /// Files a given option set needs beyond the base payload.
    pub fn pack_files(settings: &Sm86Settings) -> Vec<(&'static str, &'static str)> {
        let mut files = Vec::new();
        if settings.super_resolution != Sm86Accel::Off { files.extend(SR_FILES); }
        if settings.ray_reconstruction != Sm86Accel::Off { files.extend(RR_FILES); }
        files
    }

    /// Verifies the base payload and every pack the options require.
    pub fn verify_for(&self, settings: &Sm86Settings) -> Result<(), String> {
        self.verify()?;
        for (rel, hash) in Self::pack_files(settings) {
            if !self.directory.join(rel).is_file() {
                return Err("The SM86 Super Resolution / Ray Reconstruction pack is missing; download it first".into());
            }
            verify_hash(&self.directory.join(rel), hash)?;
        }
        Ok(())
    }
}

pub fn cache_directory() -> PathBuf {
    crate::core::addons::cache::get_components_root().join(format!("dlssg-sm86-{RELEASE_VERSION}-{RELEASE_COMMIT}"))
}

pub fn find_payload() -> Option<Sm86Payload> {
    let payload = Sm86Payload {
        directory: cache_directory(),
    };
    payload.verify().ok().map(|_| payload)
}

pub async fn ensure_payload(log: &mut Vec<String>) -> Result<Sm86Payload, String> {
    let payload = Sm86Payload {
        directory: cache_directory(),
    };
    let base =
        format!("https://raw.githubusercontent.com/sdli1995/dlssg_for_sm86/{RELEASE_COMMIT}");
    // Retain the upstream notices verbatim before accepting the DLL set.
    downloader::download_file_with_sha256(
        &format!("{base}/THIRD_PARTY_NOTICES.txt"),
        &payload.directory.join(NOTICE_NAME),
        NOTICE_HASH,
    )
    .await?;
    for (name, source, hash) in PROXIES {
        downloader::download_file_with_sha256(
            &format!("{base}/{source}"),
            &payload.directory.join(name),
            hash,
        )
        .await?;
    }
    for (rel, hash) in RUNTIME_FILES {
        downloader::download_file_with_sha256(
            &format!("{base}/{rel}"),
            &payload.directory.join(rel),
            hash,
        )
        .await?;
    }
    payload.verify()?;
    log.push(format!(
        "[SM86] Verified upstream {RELEASE_VERSION} ({RELEASE_COMMIT}), bundled DLSS-G runtime"
    ));
    Ok(payload)
}

/// DLSS-G render preset (`[DLSSG] Preset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sm86Preset {
    /// Upstream default.
    #[default]
    A,
    /// UI recomposition.
    B,
    /// FG Lite: faster, slightly softer HUD and edges.
    C,
}

impl Sm86Preset {
    pub fn as_str(self) -> &'static str {
        match self { Self::A => "A", Self::B => "B", Self::C => "C" }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_uppercase().as_str() { "A" => Some(Self::A), "B" => Some(Self::B), "C" => Some(Self::C), _ => None }
    }
}

/// Frame Generation speed/fidelity tier (`[DLSSG] Optimized` and `Mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sm86Tier {
    /// `Optimized=1`, `Mode=Quality`: output bit-identical to the official runtime.
    #[default]
    Precise,
    /// `Optimized=2`: lossy image kernels, a little faster.
    Fast,
    /// `Mode=Performance`: INT8 2:4 sparse path, lower VRAM.
    Performance,
}

/// DLSS Super Resolution / Ray Reconstruction acceleration tier. Both are RTX 30 / 20
/// only and need the extra packs (about 145 MB archive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sm86Accel {
    /// Not touched: the game keeps its own DLSS.
    #[default]
    Off,
    /// SR `Auto-PERF`, RR `Performance`: distilled / sparse kernels, fastest.
    Performance,
    /// SR `Auto-INT8`, RR `Mixed`: near-lossless INT8.
    Precision,
    /// A mode set by hand in the INI that Studio has no entry for (e.g. `M-PERF`).
    /// The value is kept as is and the pack stays installed.
    Custom,
}

impl Sm86Accel {
    fn sr_value(self) -> &'static str {
        match self { Self::Off => "Off", Self::Performance => "Auto-PERF", Self::Precision => "Auto-INT8", Self::Custom => "" }
    }
    fn rr_value(self) -> &'static str {
        match self { Self::Off => "Off", Self::Performance => "Performance", Self::Precision => "Mixed", Self::Custom => "" }
    }
    fn parse_sr(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto-perf" => Self::Performance,
            "auto-int8" => Self::Precision,
            "" | "off" => Self::Off,
            _ => Self::Custom,
        }
    }
    fn parse_rr(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "performance" => Self::Performance,
            "mixed" => Self::Precision,
            "" | "off" => Self::Off,
            _ => Self::Custom,
        }
    }
}

/// User-selectable SM86 options written to `dlssg_sm86.ini`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sm86Settings {
    pub preset: Sm86Preset,
    pub tier: Sm86Tier,
    /// In-game timing HUD (`[Debug] DebugHud=1`, `ToggleOfficialKey=F9`).
    pub debug_hud: bool,
    /// `[Logging] Level=2` instead of errors only.
    pub verbose_log: bool,
    /// `[SuperResolution] Mode`.
    pub super_resolution: Sm86Accel,
    /// `[RayReconstruction] Mode`.
    pub ray_reconstruction: Sm86Accel,
}

impl Sm86Settings {
    /// Reads the options an existing INI already holds; absent or unrecognized
    /// values fall back to the defaults.
    pub fn from_ini(text: &str) -> Self {
        let get = |section: &str, key: &str| crate::core::ini::get_ini(text, section, key);
        let tier = if get("DLSSG", "Mode").map(|v| v.trim().eq_ignore_ascii_case("Performance")).unwrap_or(false) {
            Sm86Tier::Performance
        } else if matches!(get("DLSSG", "Optimized").as_deref().map(str::trim), Some("2") | Some("3")) {
            Sm86Tier::Fast
        } else {
            Sm86Tier::Precise
        };
        Self {
            preset: get("DLSSG", "Preset").and_then(|v| Sm86Preset::parse(&v)).unwrap_or_default(),
            tier,
            debug_hud: get("Debug", "DebugHud").map(|v| v.trim() == "1").unwrap_or(false),
            verbose_log: get("Logging", "Level").and_then(|v| v.trim().parse::<u32>().ok()).map(|v| v >= 2).unwrap_or(false),
            super_resolution: get("SuperResolution", "Mode").map(|v| Sm86Accel::parse_sr(&v)).unwrap_or_default(),
            ray_reconstruction: get("RayReconstruction", "Mode").map(|v| Sm86Accel::parse_rr(&v)).unwrap_or_default(),
        }
    }
}

/// Rewrites the managed keys and keeps whatever options the INI already holds.
/// Base payload plus the packs the chosen options need. The packs only ship in the
/// release archive (about 145 MB), so they are fetched only when a feature is on.
pub async fn ensure_payload_for(settings: &Sm86Settings, log: &mut Vec<String>) -> Result<Sm86Payload, String> {
    let payload = ensure_payload(log).await?;
    let missing = Sm86Payload::pack_files(settings).into_iter()
        .filter(|(rel, hash)| verify_hash(&payload.directory.join(rel), hash).is_err())
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(payload);
    }
    let archive = payload.directory.join("pack-archive.zip");
    downloader::download_file_with_sha256(PACK_ARCHIVE_URL, &archive, PACK_ARCHIVE_SHA256).await?;
    let directory = payload.directory.clone();
    let extracted = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut zip = zip::ZipArchive::new(fs::File::open(&archive).map_err(|e| e.to_string())?)
            .map_err(|e| format!("SM86 pack archive: {e}"))?;
        for (rel, hash) in missing {
            let mut entry = zip.by_name(rel).map_err(|e| format!("SM86 pack archive lacks {rel}: {e}"))?;
            let dest = directory.join(rel);
            if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut out = fs::File::create(&dest).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            drop(out);
            if let Err(error) = verify_hash(&dest, hash) {
                let _ = fs::remove_file(&dest);
                return Err(error);
            }
        }
        let _ = fs::remove_file(&archive);
        Ok(())
    }).await.map_err(|e| e.to_string())?;
    extracted?;
    log.push("[SM86] Verified Super Resolution / Ray Reconstruction pack".to_string());
    payload.verify_for(settings)?;
    Ok(payload)
}

/// Options the game's installed INI already holds, or the defaults for a new install.
pub fn settings_for_deploy(explicit: Option<&Sm86Settings>, game_dir: &Path, exe_path: &Path) -> Sm86Settings {
    explicit.copied().unwrap_or_else(|| {
        installed_settings(&crate::core::compatibility::deployment_mod_root(game_dir, exe_path)).unwrap_or_default()
    })
}

pub fn configure_ini(base: &str, multiplier: u32) -> Result<String, String> {
    configure_ini_with(base, multiplier, None)
}

/// `settings: None` preserves the options found in `base` (defaults when absent).
pub fn configure_ini_with(base: &str, multiplier: u32, settings: Option<&Sm86Settings>) -> Result<String, String> {
    if !(2..=6).contains(&multiplier) {
        return Err("SM86 multiplier ceiling must be 2x, 3x, 4x, 5x or 6x".into());
    }
    let preserve = settings.is_none();
    let settings = settings.copied().unwrap_or_else(|| Sm86Settings::from_ini(base));
    let (optimized, mode) = match settings.tier {
        Sm86Tier::Precise => ("1", "Quality"),
        Sm86Tier::Fast => ("2", "Quality"),
        Sm86Tier::Performance => ("1", "Performance"),
    };
    let mut values: Vec<(&str, &str, String)> = vec![
        ("General", "Enabled", "1".into()),
        ("FrameGeneration", "Engine", "DLSS".into()),
        ("DLSSG", "Optimized", optimized.into()),
        ("DLSSG", "Mode", mode.into()),
        ("DLSSG", "Preset", settings.preset.as_str().into()),
        ("Logging", "Level", if settings.verbose_log { "2" } else { "1" }.into()),
        ("Logging", "Directory", "dlssg_sm86\\logs".into()),
        ("Runtime", "Mode", "Bundled".into()),
        ("Debug", "DebugHud", if settings.debug_hud { "1" } else { "0" }.into()),
        ("SuperResolution", "Mode", settings.super_resolution.sr_value().into()),
        ("RayReconstruction", "Mode", settings.ray_reconstruction.rr_value().into()),
    ];
    // `Custom` keeps whatever the INI already holds for that key.
    for (section, key, accel) in [
        ("SuperResolution", "Mode", settings.super_resolution),
        ("RayReconstruction", "Mode", settings.ray_reconstruction),
    ] {
        if accel == Sm86Accel::Custom {
            let kept = crate::core::ini::get_ini(base, section, key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            if let Some(entry) = values.iter_mut().find(|(s, k, _)| *s == section && *k == key) {
                entry.2 = kept.unwrap_or_else(|| "Off".into());
            }
        }
    }
    if settings.debug_hud {
        // Keep a hotkey the user already chose.
        let key = crate::core::ini::get_ini(base, "Debug", "ToggleOfficialKey")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "F9".into());
        values.push(("Debug", "ToggleOfficialKey", key));
    }
    // No options supplied (Big Picture, CLI, reinstall): keep every value the INI
    // already holds, including ones Studio has no control for (Optimized=3, a custom
    // hotkey, SR presets such as M-PERF). Only keys the INI lacks get defaults.
    let mut keep_hotkey = false;
    if preserve {
        for (section, key, value) in values.iter_mut() {
            if let Some(existing) = crate::core::ini::get_ini(base, section, key) {
                // Structural keys (enable switch, engine, runtime mode, log directory)
                // are always rewritten; only the user-facing options are kept.
                let optional = matches!((*section, *key),
                    ("DLSSG", _) | ("Logging", "Level") | ("Debug", "DebugHud")
                    | ("SuperResolution", "Mode") | ("RayReconstruction", "Mode"));
                if optional && !existing.trim().is_empty() {
                    *value = existing.trim().to_string();
                }
            }
        }
        if let Some(key) = crate::core::ini::get_ini(base, "Debug", "ToggleOfficialKey") {
            if !key.trim().is_empty() && !values.iter().any(|(s, k, _)| *s == "Debug" && *k == "ToggleOfficialKey") {
                values.push(("Debug", "ToggleOfficialKey", key.trim().to_string()));
            }
            keep_hotkey = true;
        }
    }
    // Spellings from 0.3.x INIs. 0.4.x no longer reads them, and a lone
    // `[FrameGeneration] Optimized` is `configuration_invalid`, which leaves
    // frame generation disabled, so they are dropped when an INI is carried over.
    let mut retired = vec![
        ("FrameGeneration", "Optimized"),
        ("Compatibility", "Preset"),
        ("Compatibility", "OptimizedKernels"),
        ("Runtime", "CacheDirectory"),
    ];
    if !settings.debug_hud && !keep_hotkey {
        retired.push(("Debug", "ToggleOfficialKey"));
    }
    // Remove every existing occurrence of managed keys first: Windows INI
    // readers differ in how they handle duplicate keys/sections. Updating only
    // the first occurrence could leave an old 6x ceiling effective at runtime.
    let mut section = String::new();
    let newline = if base.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = base.lines().filter(|line| {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
        }
        if trimmed.starts_with(';') || trimmed.starts_with('#') { return true; }
        let Some((key, _)) = trimmed.split_once('=') else { return true; };
        let ceiling = section.eq_ignore_ascii_case("FrameGeneration") && key.trim().eq_ignore_ascii_case("MaxGeneratedFrames");
        !ceiling
            && !values.iter().any(|(s, k, _)| section.eq_ignore_ascii_case(s) && key.trim().eq_ignore_ascii_case(k))
            && !retired.iter().any(|(s, k)| section.eq_ignore_ascii_case(s) && key.trim().eq_ignore_ascii_case(k))
    }).collect::<Vec<_>>().join(newline);
    for (section, key, value) in values {
        text = set_ini(&text, section, key, &value);
    }
    Ok(set_ini(
        &text,
        "FrameGeneration",
        "MaxGeneratedFrames",
        &(multiplier - 1).to_string(),
    ))
}

/// Strong recognition: only current/previous pinned DLLs in their proper slots
/// are automatically removable. Deployment verification accepts current only.
/// A string such as "Streamline" alone must never authorize deleting a DLL.
pub fn is_proxy(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    downloader::compute_sha256(path)
        .map(|hash| is_proxy_hash(name, &hash))
        .unwrap_or(false)
}

fn is_proxy_hash(installed_name: &str, hash: &str) -> bool {
    PROXIES
        .iter()
        .chain(LEGACY_PROXIES.iter())
        .chain(LEGACY_PROXIES_035.iter())
        .any(|(name, _, expected)| name.eq_ignore_ascii_case(installed_name) && *expected == hash)
}

pub fn installed_settings(mod_root: &Path) -> Option<Sm86Settings> {
    fs::read_to_string(mod_root.join(INI_NAME)).ok().map(|text| Sm86Settings::from_ini(&text))
}

pub fn installed_multiplier(mod_root: &Path) -> Option<u32> {
    let text = fs::read_to_string(mod_root.join(INI_NAME)).ok()?;
    let generated = crate::core::ini::get_ini(&text, "FrameGeneration", "MaxGeneratedFrames")?
        .parse::<u32>().ok()?;
    (1..=5).contains(&generated).then_some(generated.saturating_add(1))
}

/// Default deployment requires the complete coordinating tool-proxy set.
/// This intentionally fails closed on conflicts instead of guessing which
/// remaining name will load. Single-slot title profiles are deferred.
pub fn check_proxy_slots(mod_root: &Path, game_dir: &Path, previous_rtxmfg: Option<&Path>) -> Result<(), String> {
    let previous = journal::read_manifest(game_dir);
    for (name, _, _) in PROXIES {
        let path = mod_root.join(name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "Cannot inspect SM86 proxy slot {}: {error}",
                    path.display()
                ))
            }
        };
        let managed = previous
            .as_ref()
            .map(|m| {
                m.added.iter().any(|rel| game_dir.join(rel) == path)
                    || m.replaced.iter().any(|item| game_dir.join(&item.rel) == path)
            })
            .unwrap_or(false);
        let prior_rtxmfg = name == "version.dll"
            && previous
                .as_ref()
                .map(|m| {
                    m.route == "optiscaler"
                        && m.frame_gen_backend
                            != Some(crate::core::framegen::FrameGenBackend::DlssgSm86)
                })
                .unwrap_or(false)
            && matches_payload(&path, previous_rtxmfg);
        if !managed || !metadata.is_file() || !(is_proxy(&path) || prior_rtxmfg) {
            return Err(format!("SM86 proxy slot is occupied: {}. Restore the previous installation or remove the conflicting mod explicitly; no files were changed.", path.display()));
        }
    }
    Ok(())
}

/// Ownership plus identical bytes is required to replace a legacy backend.
/// Generic text markers must not authorize overwriting a different user's mod.
pub(crate) fn matches_payload(path: &Path, expected: Option<&Path>) -> bool {
    let Some(expected) = expected else { return false; };
    match (downloader::compute_sha256(path), downloader::compute_sha256(expected)) {
        (Ok(actual), Ok(expected)) => actual == expected,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ini::get_ini;

    #[test]
    #[ignore = "Downloads the 145 MB release archive and hash-verifies the SR/RR packs"]
    fn sr_rr_packs_download_and_verify() {
        let settings = Sm86Settings { super_resolution: Sm86Accel::Precision, ray_reconstruction: Sm86Accel::Performance, ..Default::default() };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let payload = runtime.block_on(ensure_payload_for(&settings, &mut Vec::new())).unwrap();
        payload.verify_for(&settings).unwrap();
        assert!(!payload.directory.join("pack-archive.zip").exists(), "archive is removed after extraction");
        // Features that are off need no pack.
        assert!(Sm86Payload::pack_files(&Sm86Settings::default()).is_empty());
    }

    #[test]
    fn settings_are_written_and_read_back() {
        let chosen = Sm86Settings { preset: Sm86Preset::C, tier: Sm86Tier::Performance, debug_hud: true, verbose_log: true, super_resolution: Sm86Accel::Performance, ray_reconstruction: Sm86Accel::Precision };
        let ini = configure_ini_with("[Unrelated]\nKey=1\n", 3, Some(&chosen)).unwrap();
        assert_eq!(get_ini(&ini, "DLSSG", "Preset"), Some("C".into()));
        assert_eq!(get_ini(&ini, "DLSSG", "Mode"), Some("Performance".into()));
        assert_eq!(get_ini(&ini, "DLSSG", "Optimized"), Some("1".into()));
        assert_eq!(get_ini(&ini, "Debug", "DebugHud"), Some("1".into()));
        assert_eq!(get_ini(&ini, "Debug", "ToggleOfficialKey"), Some("F9".into()));
        assert_eq!(get_ini(&ini, "Logging", "Level"), Some("2".into()));
        assert_eq!(get_ini(&ini, "SuperResolution", "Mode"), Some("Auto-PERF".into()));
        assert_eq!(get_ini(&ini, "RayReconstruction", "Mode"), Some("Mixed".into()));
        assert_eq!(Sm86Settings::from_ini(&ini), chosen);
        // Fast tier is Optimized=2 with the Quality mode.
        let fast = configure_ini_with("", 2, Some(&Sm86Settings { tier: Sm86Tier::Fast, ..Default::default() })).unwrap();
        assert_eq!(get_ini(&fast, "DLSSG", "Optimized"), Some("2".into()));
        assert_eq!(get_ini(&fast, "DLSSG", "Mode"), Some("Quality".into()));
        assert_eq!(get_ini(&fast, "Debug", "ToggleOfficialKey"), None);
        // No settings supplied (reinstall, Big Picture): keep what the INI holds.
        let kept = configure_ini_with(&ini, 5, None).unwrap();
        assert_eq!(Sm86Settings::from_ini(&kept), chosen);
        assert_eq!(get_ini(&kept, "FrameGeneration", "MaxGeneratedFrames"), Some("4".into()));
        assert_eq!(Sm86Settings::from_ini(&configure_ini("", 4).unwrap()), Sm86Settings::default());
        assert_eq!(get_ini(&ini, "Unrelated", "Key"), Some("1".into()));
    }

    #[test]
    fn hand_set_sr_mode_survives_ui_round_trip_and_keeps_its_pack() {
        let base = "[SuperResolution]\nMode=M-PERF\n[Debug]\nDebugHud=1\nToggleOfficialKey=F8\n";
        let loaded = Sm86Settings::from_ini(base);
        assert_eq!(loaded.super_resolution, Sm86Accel::Custom);
        assert!(!Sm86Payload::pack_files(&loaded).is_empty());
        let out = configure_ini_with(base, 4, Some(&loaded)).unwrap();
        assert_eq!(get_ini(&out, "SuperResolution", "Mode"), Some("M-PERF".into()));
        assert_eq!(get_ini(&out, "Debug", "ToggleOfficialKey"), Some("F8".into()));
        let off = Sm86Settings { super_resolution: Sm86Accel::Off, ..loaded };
        let out = configure_ini_with(base, 4, Some(&off)).unwrap();
        assert_eq!(get_ini(&out, "SuperResolution", "Mode"), Some("Off".into()));
    }

    #[test]
    fn reinstall_without_options_keeps_values_studio_cannot_represent() {
        let custom = "[DLSSG]\nOptimized=3\nMode=Quality\nPreset=B\n[Logging]\nLevel=3\n[Debug]\nDebugHud=0\nToggleOfficialKey=F8\n[SuperResolution]\nMode=M-PERF\n[FrameGeneration]\nEngine=XeSS\n";
        let kept = configure_ini_with(custom, 3, None).unwrap();
        assert_eq!(get_ini(&kept, "DLSSG", "Optimized"), Some("3".into()));
        assert_eq!(get_ini(&kept, "DLSSG", "Preset"), Some("B".into()));
        assert_eq!(get_ini(&kept, "Logging", "Level"), Some("3".into()));
        assert_eq!(get_ini(&kept, "Debug", "ToggleOfficialKey"), Some("F8".into()));
        assert_eq!(get_ini(&kept, "SuperResolution", "Mode"), Some("M-PERF".into()));
        // The XeSS pack is not deployed, so the engine is always forced back to DLSS.
        assert_eq!(get_ini(&kept, "FrameGeneration", "Engine"), Some("DLSS".into()));
        assert_eq!(get_ini(&kept, "FrameGeneration", "MaxGeneratedFrames"), Some("2".into()));
        // Explicit options still win.
        let explicit = configure_ini_with(custom, 3, Some(&Sm86Settings::default())).unwrap();
        assert_eq!(get_ini(&explicit, "DLSSG", "Optimized"), Some("1".into()));
        assert_eq!(get_ini(&explicit, "Debug", "ToggleOfficialKey"), None);
    }

    #[test]
    fn upgrade_drops_0_3_spellings_that_0_4_rejects() {
        let old = "[FrameGeneration]
Optimized=1
MaxGeneratedFrames=3
[Compatibility]
Preset=Auto
SpoofArchToGame=1
[Runtime]
CacheDirectory=
Mode=Auto
";
        let ini = configure_ini(old, 4).unwrap();
        assert_eq!(get_ini(&ini, "FrameGeneration", "Optimized"), None);
        assert_eq!(get_ini(&ini, "Compatibility", "Preset"), None);
        assert_eq!(get_ini(&ini, "Runtime", "CacheDirectory"), None);
        assert_eq!(get_ini(&ini, "DLSSG", "Optimized"), Some("1".into()));
        assert_eq!(get_ini(&ini, "DLSSG", "Preset"), Some("A".into()));
        assert_eq!(get_ini(&ini, "FrameGeneration", "Engine"), Some("DLSS".into()));
        assert_eq!(get_ini(&ini, "Runtime", "Mode"), Some("Bundled".into()));
        assert_eq!(get_ini(&ini, "FrameGeneration", "MaxGeneratedFrames"), Some("3".into()));
        assert_eq!(get_ini(&ini, "Compatibility", "SpoofArchToGame"), Some("1".into()));
    }

    #[test]
    fn multiplier_ceiling_and_unrelated_settings() {
        for multiplier in 2..=6 {
            let ini = configure_ini("; keep me\n[Unrelated]\nKey=value\n", multiplier).unwrap();
            assert_eq!(
                get_ini(&ini, "FrameGeneration", "MaxGeneratedFrames"),
                Some((multiplier - 1).to_string())
            );
            assert_eq!(get_ini(&ini, "DLSSG", "Optimized"), Some("1".into()));
            assert!(ini.contains("; keep me"));
            assert!(ini.contains("Key=value"));
            assert!(!ini.contains("ForcePluginFrames"));
            assert!(!ini.contains("ForceGeneratedFrames"));
        }
        for invalid in [0, 1, 7, u32::MAX] {
            assert!(configure_ini("", invalid).is_err());
        }
    }

    #[test]
    fn refuses_unknown_proxy_and_never_deletes_it() {
        let dir = std::env::temp_dir().join(format!("sm86-conflict-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("version.dll");
        fs::write(&path, b"original game DLL Streamline").unwrap();
        assert!(check_proxy_slots(&dir, &dir, None).is_err());
        assert!(!is_proxy(&path));
        assert_eq!(fs::read(&path).unwrap(), b"original game DLL Streamline");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn journal_ownership_does_not_authorize_replacing_a_different_proxy() {
        let root = std::env::temp_dir().join(format!("sm86-owned-conflict-{}", std::process::id()));
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        let expected = root.join("RTXMFG.dll");
        fs::write(&expected, b"expected RTXMFG").unwrap();
        fs::write(game.join("version.dll"), b"another Streamline mod").unwrap();
        journal::save_manifest(&game, &journal::ActiveManifest {
            route: "optiscaler".into(), added: vec!["version.dll".into()], ..Default::default()
        }).unwrap();
        assert!(check_proxy_slots(&game, &game, Some(&expected)).is_err());
        fs::copy(&expected, game.join("version.dll")).unwrap();
        assert!(check_proxy_slots(&game, &game, Some(&expected)).is_ok());
        journal::save_manifest(&game, &journal::ActiveManifest {
            route: "optiscaler".into(),
            replaced: vec![journal::ManifestItem { rel: "version.dll".into(), ..Default::default() }],
            ..Default::default()
        }).unwrap();
        assert!(check_proxy_slots(&game, &game, Some(&expected)).is_ok());
        fs::write(game.join("version.dll"), b"externally replaced owned slot").unwrap();
        assert!(check_proxy_slots(&game, &game, Some(&expected)).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_managed_ini_keys_cannot_override_the_ceiling() {
        let ini = configure_ini("[FrameGeneration]\nMaxGeneratedFrames=5\nmaxgeneratedframes=99\n; keep comment\n[FrameGeneration]\nMaxGeneratedFrames=5\n[Custom]\nMaxGeneratedFrames=77\n", 2).unwrap();
        assert_eq!(ini.matches("MaxGeneratedFrames=1").count(), 1);
        assert!(!ini.contains("=5"));
        assert!(!ini.contains("=99"));
        assert!(ini.contains("MaxGeneratedFrames=77"));
        assert!(ini.contains("; keep comment"));
    }

    #[test]
    fn payload_integrity_rejects_tampered_files() {
        let dir = std::env::temp_dir().join(format!("sm86-tamper-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("version.dll"), b"modified payload").unwrap();
        assert!(Sm86Payload { directory: dir.clone() }.verify().unwrap_err().contains("integrity"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn proxy_hash_must_match_installed_name() {
        let version_hash = PROXIES
            .iter()
            .find(|(name, _, _)| *name == "version.dll")
            .map(|(_, _, hash)| *hash)
            .unwrap();
        assert!(is_proxy_hash("version.dll", version_hash));
        assert!(!is_proxy_hash("winmm.dll", version_hash));
    }

    #[test]
    fn managed_0_3_5_proxies_stay_owned_but_are_not_deployable() {
        for (name, _, hash) in LEGACY_PROXIES_035 {
            assert!(is_proxy_hash(name, hash));
            assert!(!PROXIES.iter().any(|p| p.2 == hash), "0.4.3 deployment must require the new bytes");
        }
    }

    #[test]
    fn legacy_identity_is_recognized_only_in_its_own_slot() {
        for (name, _, hash) in LEGACY_PROXIES {
            assert!(is_proxy_hash(name, hash));
            for (other, _, _) in PROXIES {
                if name != other { assert!(!is_proxy_hash(other, hash)); }
            }
            assert!(!PROXIES.iter().any(|p| p.2 == hash), "current deployment must require new bytes");
        }
    }

    #[test]
    fn installed_ceiling_uses_the_deployment_directory_for_all_layouts() {
        use crate::core::compatibility::deployment_mod_root;
        let dir = std::env::temp_dir().join(format!("sm86-ceiling-layouts-{}", std::process::id()));
        for layout in ["ordinary", "nested", "mod-organizer"] {
            let root = dir.join(layout);
            let game_dir = if layout == "mod-organizer" { root.join("Stock Game") } else { root.clone() };
            let exe_dir = if layout == "ordinary" { game_dir.clone() } else { game_dir.join("bin/x64") };
            fs::create_dir_all(&exe_dir).unwrap();
            if layout == "mod-organizer" {
                fs::write(root.join("ModOrganizer.exe"), b"manager").unwrap();
            }
            let expected = if layout == "mod-organizer" { &root } else { &exe_dir };
            assert_eq!(deployment_mod_root(&game_dir, &exe_dir.join("game.exe")), *expected);
            for ceiling in 2..=6 {
                // A stale INI in the game root must not override the actual deployment.
                fs::write(game_dir.join(INI_NAME), configure_ini("", 4).unwrap()).unwrap();
                fs::write(expected.join(INI_NAME), configure_ini("", ceiling).unwrap()).unwrap();
                let resolved = deployment_mod_root(&game_dir, &exe_dir.join("game.exe"));
                assert_eq!(installed_multiplier(&resolved), Some(ceiling), "{layout}");
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_installed_sm86_ceiling_without_leaking_an_invalid_value() {
        let dir = std::env::temp_dir().join(format!("sm86-ceiling-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for ceiling in 2..=6 {
            fs::write(dir.join(INI_NAME), configure_ini("", ceiling).unwrap()).unwrap();
            assert_eq!(installed_multiplier(&dir), Some(ceiling));
        }
        fs::write(dir.join(INI_NAME), "[FrameGeneration]\nMaxGeneratedFrames=6\n").unwrap();
        assert_eq!(installed_multiplier(&dir), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
