//! Shared UI/deployer policy. A multiplier is a ceiling, not a promise that a
//! game's Streamline integration requests that many generated frames.
use std::path::Path;

use crate::core::{
    gpu::{GpuInfo, NvidiaArch},
    routes::InstallRoute,
    scan::{GameEntry, UPSCALER_DLLS_DX12},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FrameGenBackend {
    None,
    RenoDxAda,
    DlssgSm86,
    RtxMfg,
}

impl FrameGenBackend {
    pub fn label(self, lang: &str) -> &'static str {
        match self {
            Self::None => crate::core::i18n::t(lang, "backend_fg_disabled"),
            Self::RenoDxAda => crate::core::i18n::t(lang, "backend_fg_renodx_ada"),
            Self::DlssgSm86 => crate::core::i18n::t(lang, "backend_fg_dlssg_sm86"),
            Self::RtxMfg => crate::core::i18n::t(lang, "backend_fg_rtx_mfg"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FrameGenCapability {
    pub backend: FrameGenBackend,
    pub reason: Option<&'static str>,
    /// SM86 without the game's own DLSS-G: OptiScaler feeds DLSS-G from the
    /// game's upscaler (DLSS, XeSS or FSR) inputs instead of the game requesting it.
    pub injected: bool,
}

/// Highest ceiling offered for a capability. Injected SM86 runs through Studio's
/// Streamline 2.14.1 DLSS-G plugin, whose 5x/6x support is unverified; upstream
/// SM86 documents that forcing more frames than a plugin supports crashes.
pub fn max_multiplier(capability: &FrameGenCapability) -> u32 {
    if capability.backend == FrameGenBackend::DlssgSm86 && !capability.injected { 6 } else { 4 }
}

/// Minimum NVIDIA driver for DLSSG SM86 0.4 (R580), as `major*100 + minor` digits.
pub const MIN_SM86_DRIVER: u32 = 58000;

pub fn framegen_capability(
    game: &GameEntry,
    gpu: &GpuInfo,
    route: InstallRoute,
) -> FrameGenCapability {
    let reject = |reason| FrameGenCapability {
        backend: FrameGenBackend::None,
        reason: Some(reason),
        injected: false,
    };
    if game.bitness != 64 {
        return reject("Frame Generation requires a 64-bit game.");
    }
    if gpu.nvidia_arch() == NvidiaArch::Ampere {
        if !game.api.eq_ignore_ascii_case("DirectX 12") && !game.api.eq_ignore_ascii_case("d3d12") {
            return reject("RTX 30 Frame Generation requires DirectX 12 (not DX11 or Vulkan).");
        }
        // SM86 0.4 needs NVIDIA driver R580+. Unknown version: allow, the runtime reports it.
        if gpu.driver_version.map(|v| v < MIN_SM86_DRIVER).unwrap_or(false) {
            return reject("RTX 30 Frame Generation (SM86 0.4) requires NVIDIA driver 580 or newer. Update the graphics driver.");
        }
        if has_native_dlssg(game) {
            return FrameGenCapability {
                backend: FrameGenBackend::DlssgSm86,
                reason: None,
                injected: false,
            };
        }
        if route != InstallRoute::OptiScaler {
            return reject("RTX 30 Frame Generation without the game's original nvngx_dlssg.dll or sl.dlss_g.dll requires the OptiScaler route (experimental DLSS-G injection).");
        }
        if !has_upscaler_inputs(game) {
            return reject("RTX 30 Frame Generation injection requires the game's own upscaler (DLSS 2+, XeSS, FSR 2 or FidelityFX API DLL) as OptiScaler input; DLSS 1.x is not supported.");
        }
        if has_game_streamline(game) {
            return reject("RTX 30 Frame Generation injection is not available for games that ship their own Streamline (sl.interposer.dll) without DLSS-G.");
        }
        return FrameGenCapability {
            backend: FrameGenBackend::DlssgSm86,
            reason: None,
            injected: true,
        };
    }
    if gpu.nvidia_arch() == NvidiaArch::Ada
        && crate::core::routes::is_frame_generation_supported(game)
    {
        return FrameGenCapability {
            backend: if route == InstallRoute::OptiScaler {
                FrameGenBackend::RtxMfg
            } else {
                FrameGenBackend::RenoDxAda
            },
            reason: None,
            injected: false,
        };
    }
    reject("Managed Frame Generation requires a compatible RTX 30/40 GPU and game. RTX 20 and unknown GPUs are not enabled.")
}

pub fn has_native_dlssg(game: &GameEntry) -> bool {
    let manifest = crate::core::journal::read_manifest(&game.dir);
    game.has_frame_generation
        && game.files.iter().any(|file| {
            let rel = file.rel.replace('\\', "/").to_ascii_lowercase();
            let name = rel.rsplit('/').next().unwrap_or("");
            let native_name = name == "nvngx_dlssg.dll" || name == "sl.dlss_g.dll";
            let injected = manifest
                .as_ref()
                .map(|m| {
                    m.added
                        .iter()
                        .any(|p| p.replace('\\', "/").eq_ignore_ascii_case(&rel))
                })
                .unwrap_or(false);
            native_name && !injected
        })
}

/// How a deployer must set up SM86 injection, re-derived from a fresh scan
/// instead of trusting the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sm86Injection {
    /// The game feeds OptiScaler through XeSS/FSR only, so OptiScaler needs
    /// Studio's nvngx_dlss.dll to replace them with DLSS.
    pub needs_dlss_runtime: bool,
}

pub fn sm86_injection(game_dir: &Path) -> Result<Option<Sm86Injection>, String> {
    let game = crate::core::scan::scan_game_directory(game_dir)
        .ok_or("Cannot verify the game's Frame Generation integration")?;
    Ok(sm86_injection_for(&game))
}

pub fn sm86_injection_for(game: &GameEntry) -> Option<Sm86Injection> {
    (!has_native_dlssg(game)).then(|| Sm86Injection { needs_dlss_runtime: !has_dlss2_input(game) })
}

/// OptiScaler ships its own XeSS/FFX DLLs, but only inside OptiScaler/,
/// which is never a DLL root. Journaled files are not the game's.
fn has_upscaler_inputs(game: &GameEntry) -> bool {
    has_dlss2_input(game) || game.has_game_dll(UPSCALER_DLLS_DX12)
}

/// DLSS 1.x integrations (e.g. Monster Hunter: World, Battlefield V) do not
/// pass the jitter/motion-vector contract of DLSS 2+, so OptiScaler cannot
/// build Frame Generation inputs from them. Unknown versions fail closed.
fn has_dlss2_input(game: &GameEntry) -> bool {
    game.has_native_dlss()
        && game.dlss_version.as_deref()
            .and_then(|v| v.split(['.', ',']).next())
            .and_then(|major| major.trim().parse::<u32>().ok())
            .map(|major| major >= 2)
            .unwrap_or(false)
}

/// A second Streamline instance (OptiScaler's) next to the game's own is
/// untested, so injection fails closed when the game ships an interposer.
fn has_game_streamline(game: &GameEntry) -> bool {
    game.has_game_dll(&["sl.interposer.dll"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(model: &str) -> GpuInfo {
        GpuInfo {
            name: format!("NVIDIA GeForce RTX {model}"),
            vendor_id: 0x10de,
            device_id: 0,
            dedicated_video_memory: 0,
            is_rtx_40: model.starts_with("40"),
            driver_version: None,
        }
    }

    fn game() -> GameEntry {
        GameEntry {
            bitness: 64,
            api: "DirectX 12".into(),
            has_frame_generation: true,
            files: vec![crate::core::scan::GameFileItem {
                rel: "bin/nvngx_dlssg.dll".into(),
                version: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn ampere_native_fg_supported_on_each_render_route() {
        for route in [
            InstallRoute::Native,
            InstallRoute::OptiScaler,
            InstallRoute::Feeder,
        ] {
            assert_eq!(
                framegen_capability(&game(), &gpu("3080"), route).backend,
                FrameGenBackend::DlssgSm86
            );
        }
    }

    #[test]
    fn sm86_needs_driver_580_but_unknown_driver_is_allowed() {
        let mut old = gpu("3080");
        old.driver_version = Some(57979);
        assert!(framegen_capability(&game(), &old, InstallRoute::Native).reason.is_some());
        old.driver_version = Some(58000);
        assert_eq!(framegen_capability(&game(), &old, InstallRoute::Native).backend, FrameGenBackend::DlssgSm86);
        old.driver_version = None;
        assert_eq!(framegen_capability(&game(), &old, InstallRoute::Native).backend, FrameGenBackend::DlssgSm86);
    }

    #[test]
    fn ampere_fails_closed_on_api_bitness_and_sr_only() {
        for api in ["DirectX 11", "Vulkan", "Undetected", "DirectX 11/12"] {
            let mut game = game();
            game.api = api.into();
            assert!(
                framegen_capability(&game, &gpu("3070"), InstallRoute::Native)
                    .reason
                    .is_some()
            );
        }
        let mut game = game();
        game.bitness = 32;
        assert!(
            framegen_capability(&game, &gpu("3070"), InstallRoute::Native)
                .reason
                .is_some()
        );
        game.bitness = 64;
        game.files[0].rel = "sl.dlss.dll".into();
        game.mfg_unlock_installed = true;
        assert!(
            framegen_capability(&game, &gpu("3070"), InstallRoute::Native)
                .reason
                .is_some()
        );
        game.files.clear();
        assert!(
            framegen_capability(&game, &gpu("3070"), InstallRoute::Native)
                .reason
                .is_some()
        );
    }

    #[test]
    fn ada_routes_unchanged_and_turing_not_exposed() {
        assert_eq!(
            framegen_capability(&game(), &gpu("4080"), InstallRoute::Native).backend,
            FrameGenBackend::RenoDxAda
        );
        assert_eq!(
            framegen_capability(&game(), &gpu("4080"), InstallRoute::OptiScaler).backend,
            FrameGenBackend::RtxMfg
        );
        assert!(
            framegen_capability(&game(), &gpu("2080"), InstallRoute::Native)
                .reason
                .is_some()
        );
    }

    fn sr_only_game(name: &str) -> GameEntry {
        let dir = std::env::temp_dir().join(format!("sm86-inject-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        GameEntry {
            dir: dir.clone(),
            exe_path: dir.join("game.exe"),
            bitness: 64,
            api: "DirectX 12".into(),
            dlss_version: Some("3.7.10".into()),
            files: vec![crate::core::scan::GameFileItem {
                rel: "nvngx_dlss.dll".into(),
                version: Some("3.7.10".into()),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn ampere_injection_requires_optiscaler_and_dlss_sr() {
        let game = sr_only_game("routes");
        let capability = framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler);
        assert_eq!(capability.backend, FrameGenBackend::DlssgSm86);
        assert!(capability.injected && capability.reason.is_none());
        assert_eq!(max_multiplier(&capability), 4);
        for route in [InstallRoute::Native, InstallRoute::Feeder] {
            assert!(framegen_capability(&game, &gpu("3080"), route).reason.is_some());
        }
        let mut dx11 = game.clone();
        dx11.api = "DirectX 11".into();
        assert!(framegen_capability(&dx11, &gpu("3080"), InstallRoute::OptiScaler).reason.is_some());
        let mut no_sr = game.clone();
        no_sr.files.clear();
        no_sr.dlss_version = None;
        assert!(framegen_capability(&no_sr, &gpu("3080"), InstallRoute::OptiScaler).reason.is_some());
        // Injection is an RTX 30 path; Ada keeps its native-FG requirement.
        assert!(framegen_capability(&game, &gpu("4080"), InstallRoute::OptiScaler).reason.is_some());
        std::fs::remove_dir_all(&game.dir).unwrap();
    }

    #[test]
    fn ampere_injection_accepts_xess_and_fsr_upscaler_inputs() {
        for dll in UPSCALER_DLLS_DX12 {
            let mut game = sr_only_game(&format!("input-{dll}"));
            game.files.clear();
            game.dlss_version = None;
            std::fs::write(game.dir.join(dll), b"game upscaler").unwrap();
            let capability = framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler);
            assert!(capability.injected && capability.reason.is_none(), "{dll}");
            assert_eq!(sm86_injection_for(&game), Some(Sm86Injection { needs_dlss_runtime: true }));
            std::fs::remove_dir_all(&game.dir).unwrap();
        }
    }

    #[test]
    fn dlss_1_is_not_an_injection_input() {
        // Monster Hunter: World ships nvngx_dlss.dll 1.1.13 and no other upscaler.
        let mut game = sr_only_game("dlss1");
        game.dlss_version = Some("1.1.13.0".into());
        game.files[0].version = Some("1.1.13.0".into());
        let capability = framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler);
        assert_eq!(capability.backend, FrameGenBackend::None);
        assert!(capability.reason.unwrap().contains("DLSS 1.x"));
        // With XeSS beside it, OptiScaler must get Studio's DLSS 2+ runtime
        // instead of the game's DLSS 1 DLL.
        std::fs::write(game.dir.join("libxess.dll"), b"game upscaler").unwrap();
        assert!(framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler).injected);
        assert_eq!(sm86_injection_for(&game), Some(Sm86Injection { needs_dlss_runtime: true }));
        // An unreadable version fails closed.
        std::fs::remove_file(game.dir.join("libxess.dll")).unwrap();
        game.dlss_version = None;
        assert!(framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler).reason.is_some());
        std::fs::remove_dir_all(&game.dir).unwrap();
    }

    #[test]
    fn upscaler_inputs_ignore_optiscaler_and_studio_files() {
        let mut game = sr_only_game("input-ownership");
        game.files.clear();
        game.dlss_version = None;
        // OptiScaler's own XeSS/FFX payload lives in OptiScaler/.
        std::fs::create_dir_all(game.dir.join("OptiScaler")).unwrap();
        std::fs::write(game.dir.join("OptiScaler").join("libxess.dll"), b"optiscaler payload").unwrap();
        assert!(!has_upscaler_inputs(&game));
        std::fs::write(game.dir.join("libxess.dll"), b"studio added").unwrap();
        crate::core::journal::save_manifest(&game.dir, &crate::core::journal::ActiveManifest {
            added: vec!["libxess.dll".into()],
            ..Default::default()
        }).unwrap();
        assert!(!has_upscaler_inputs(&game));
        assert!(framegen_capability(&game, &gpu("3080"), InstallRoute::OptiScaler).reason.is_some());
        std::fs::remove_dir_all(&game.dir).unwrap();
    }

    #[test]
    fn ampere_injection_refuses_games_with_their_own_streamline() {
        let game = sr_only_game("streamline");
        std::fs::write(game.dir.join("sl.interposer.dll"), b"game streamline").unwrap();
        let capability = framegen_capability(&game, &gpu("3070"), InstallRoute::OptiScaler);
        assert_eq!(capability.backend, FrameGenBackend::None);
        assert!(capability.reason.unwrap().contains("Streamline"));
        std::fs::remove_dir_all(&game.dir).unwrap();
    }

    #[test]
    fn native_sm86_keeps_the_six_x_ceiling() {
        let capability = framegen_capability(&game(), &gpu("3080"), InstallRoute::OptiScaler);
        assert!(!capability.injected);
        assert_eq!(max_multiplier(&capability), 6);
    }

    #[test]
    fn injected_dlssg_does_not_become_native_evidence() {
        let dir = std::env::temp_dir().join(format!("sm86-native-evidence-{}", std::process::id()));
        let mut game = game();
        game.dir = dir.clone();
        crate::core::journal::save_manifest(
            &dir,
            &crate::core::journal::ActiveManifest {
                added: vec!["bin\\nvngx_dlssg.dll".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!has_native_dlssg(&game));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
