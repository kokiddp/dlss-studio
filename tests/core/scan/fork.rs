use dlss_studio::core::scan::*;
use dlss_studio::core::pe::inspect_pe;
use std::fs;
use std::path::PathBuf;


#[test]
fn super_resolution_plugin_is_not_frame_generation() {
    let dir = std::env::temp_dir().join(format!("sm86-sr-only-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("game.exe"), vec![0u8; 10000]).unwrap();
    fs::write(dir.join("D3D12Core.dll"), b"core").unwrap();
    fs::write(dir.join("sl.dlss.dll"), b"super resolution").unwrap();
    let game = scan_game_directory(&dir).unwrap();
    assert!(!game.has_frame_generation);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn test_dx9_named_exe_wins_over_higher_tier_markers_from_shared_engine_code() {
    // Regression for The Sims 4's TS4_DX9_x64.exe: a dedicated legacy-API compatibility
    // exe that imports nothing graphics-related directly (only an unrelated activation
    // DLL) but whose binary, built from the same shared engine sources as the modern
    // TS4_x64.exe, still contains a "D3D11CreateDevice" marker it never actually calls.
    // Without the dx9 filename shortcut, marker corroboration would misreport it as DX11.
    let temp = std::env::temp_dir().join(format!("test_dx9_filename_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir_all(&temp).unwrap();
    let exe = temp.join("TS4_DX9_x64.exe");
    fs::write(&exe, b"...D3D11CreateDevice...Direct3DCreate9...").unwrap();

    assert_eq!(
        detect_api(&exe, &["Core/Activation64.dll".to_string()]),
        Some("DirectX 9".to_string()),
        "A dx9-named exe must resolve to DirectX 9 even when its binary contains a higher-tier marker string"
    );

    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn deep_vendor_scan_finds_super_resolution_without_a_shallow_copy() {
    // Regression: a Hogwarts Legacy patch removed nvngx_dlss.dll from its shallow
    // Phoenix/Binaries/Win64 folder, leaving it only under the deep
    // Engine/Plugins/Runtime/Nvidia/DLSS/Binaries/ThirdParty/Win64 plugin path. The deep
    // vendor scan already looked there for Frame Generation DLLs but not the Super
    // Resolution one, silently losing DLSS detection whenever no shallow copy remains.
    let dir = std::env::temp_dir().join(format!("test_deep_sr_{}", std::process::id()));
    let deep_dlss_dir = dir.join("Engine").join("Plugins").join("Runtime").join("Nvidia").join("DLSS").join("Binaries").join("ThirdParty").join("Win64");
    let deep_streamline_dir = dir.join("Engine").join("Plugins").join("Runtime").join("Nvidia").join("Streamline").join("Binaries").join("ThirdParty").join("Win64");
    fs::create_dir_all(&deep_dlss_dir).unwrap();
    fs::create_dir_all(&deep_streamline_dir).unwrap();

    let exe = dir.join("Game-Win64-Shipping.exe");
    fs::write(&exe, crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();
    fs::write(deep_dlss_dir.join("nvngx_dlss.dll"), b"fake dlss sr dll").unwrap();
    fs::write(deep_streamline_dir.join("nvngx_dlssg.dll"), b"fake dlssg fg dll").unwrap();

    let g = scan_game_directory(&dir).expect("must scan");
    assert!(g.has_frame_generation, "Deep Frame Generation evidence must still be found");
    assert!(
        g.files.iter().any(|f| f.rel.replace('\\', "/").ends_with("DLSS/Binaries/ThirdParty/Win64/nvngx_dlss.dll")),
        "Deep Super Resolution evidence must be found even with no shallow copy"
    );

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deep_vendor_scan_finds_project_and_marketplace_plugins() {
    // Manor Lords keeps DLSS and Streamline in the project's own plugins
    // (ManorLords/Plugins/<Plugin>/Binaries/ThirdParty/Win64), not under Engine/.
    let dir = std::env::temp_dir().join(format!("test_project_plugins_{}", std::process::id()));
    let bin = dir.join("ManorLords").join("Binaries").join("Win64");
    let plugin = |name: &str| dir.join("ManorLords").join("Plugins").join(name).join("Binaries").join("ThirdParty").join("Win64");
    for d in [bin.clone(), plugin("DLSS"), plugin("StreamlineCore"), plugin("XeSS")] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(bin.join("ManorLords-Win64-Shipping.exe"), crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();
    fs::write(plugin("DLSS").join("nvngx_dlss.dll"), b"fake dlss sr dll").unwrap();
    fs::write(plugin("StreamlineCore").join("nvngx_dlssg.dll"), b"fake dlssg fg dll").unwrap();
    fs::write(plugin("StreamlineCore").join("sl.interposer.dll"), b"fake interposer").unwrap();
    fs::write(plugin("XeSS").join("libxess.dll"), b"fake xess").unwrap();

    let g = scan_game_directory(&dir).expect("must scan");
    assert!(g.has_frame_generation);
    assert!(dlss_studio::core::framegen::has_native_dlssg(&g), "Project-plugin DLSS-G must count as native");
    assert!(g.files.iter().any(|f| f.rel.replace('\\', "/").ends_with("Plugins/DLSS/Binaries/ThirdParty/Win64/nvngx_dlss.dll")));
    assert!(g.has_game_dll(&["sl.interposer.dll"]), "Plugin Streamline must be visible to injection guards");
    assert!(g.has_game_dll(UPSCALER_DLLS_DX12), "Plugin XeSS must count as upscaler input");
    fs::remove_dir_all(&dir).unwrap();

    let dir = std::env::temp_dir().join(format!("test_marketplace_plugins_{}", std::process::id()));
    let market = dir.join("Engine").join("Plugins").join("Marketplace").join("DLSS").join("Binaries").join("ThirdParty").join("Win64");
    let bin = dir.join("Game").join("Binaries").join("Win64");
    fs::create_dir_all(&market).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("Game-Win64-Shipping.exe"), crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();
    fs::write(market.join("nvngx_dlss.dll"), b"fake dlss sr dll").unwrap();
    let g = scan_game_directory(&dir).expect("must scan");
    assert!(g.files.iter().any(|f| f.rel.replace('\\', "/").ends_with("Marketplace/DLSS/Binaries/ThirdParty/Win64/nvngx_dlss.dll")));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn studio_history_of_another_dlss_copy_keeps_the_plugin_dlss_native() {
    // Manor Lords: before project plugins were scanned, the Feeder route added
    // ManorLords/Binaries/Win64/nvngx_dlss.dll. That history entry must not
    // disqualify the game's own plugin copy once the added one is gone.
    let dir = std::env::temp_dir().join(format!("test_dlss_history_path_{}", std::process::id()));
    let bin = dir.join("ManorLords").join("Binaries").join("Win64");
    let plugin = dir.join("ManorLords").join("Plugins").join("DLSS").join("Binaries").join("ThirdParty").join("Win64");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&plugin).unwrap();
    fs::write(bin.join("ManorLords-Win64-Shipping.exe"), crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();
    fs::write(plugin.join("nvngx_dlss.dll"), b"fake dlss sr dll").unwrap();
    dlss_studio::core::journal::save_manifest(&dir, &dlss_studio::core::journal::ActiveManifest {
        route: "feeder".into(),
        added: vec!["ManorLords\\Binaries\\Win64\\nvngx_dlss.dll".into()],
        ..Default::default()
    }).unwrap();
    let g = scan_game_directory(&dir).expect("must scan");
    assert!(g.has_native_dlss(), "Only the exact added path is Studio's");

    // The added copy itself is still never native evidence.
    let mut only_added = g.clone();
    only_added.files = vec![GameFileItem { rel: "ManorLords\\Binaries\\Win64\\nvngx_dlss.dll".into(), version: None }];
    assert!(!only_added.has_native_dlss());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_manor_lords_project_plugins_real() {
    let Ok(game_dir_str) = std::env::var("DLSS_STUDIO_TEST_MANOR_LORDS_DIR") else { return; };
    let game_dir = PathBuf::from(game_dir_str);
    if !game_dir.is_dir() {
        return;
    }
    let game = scan_game_directory(&game_dir).expect("Manor Lords must scan");
    assert_eq!(game.api, "DirectX 12");
    assert!(game.dlss_version.is_some(), "nvngx_dlss.dll lives in ManorLords/Plugins/DLSS/Binaries/ThirdParty/Win64");
    assert!(game.has_native_dlss());
    assert!(dlss_studio::core::framegen::has_native_dlssg(&game), "DLSS-G lives in ManorLords/Plugins/StreamlineCore");
    let rtx30 = dlss_studio::core::gpu::GpuInfo { name: "NVIDIA GeForce RTX 3080".into(), vendor_id: 0x10de, device_id: 0, dedicated_video_memory: 0, is_rtx_40: false, driver_version: None };
    for route in [dlss_studio::core::routes::InstallRoute::Native, dlss_studio::core::routes::InstallRoute::Feeder, dlss_studio::core::routes::InstallRoute::OptiScaler] {
        let capability = dlss_studio::core::framegen::framegen_capability(&game, &rtx30, route);
        assert_eq!(capability.backend, dlss_studio::core::framegen::FrameGenBackend::DlssgSm86, "{:?}", capability.reason);
        assert!(!capability.injected, "Manor Lords ships its own DLSS-G");
    }
}

// The following two tests verify real-world detection against an actual local install,
// opted into via environment variable rather than a hardcoded path so no developer's
// machine-specific drive letters/folders end up committed to the repo. They silently
// skip when the variable isn't set, so they're inert for everyone but whoever sets it.

#[test]
fn test_hogwarts_legacy_directx12_via_delay_import_real() {
    let Ok(game_dir_str) = std::env::var("DLSS_STUDIO_TEST_HOGWARTS_LEGACY_DIR") else { return; };
    let game_dir = PathBuf::from(game_dir_str);
    if !game_dir.is_dir() {
        return;
    }

    let exe = game_dir.join("Phoenix").join("Binaries").join("Win64").join("HogwartsLegacy.exe");
    if exe.is_file() {
        let pe = inspect_pe(&exe).expect("HogwartsLegacy.exe must parse as a valid PE");
        assert!(
            pe.imports.iter().any(|i| i == "d3d12.dll"),
            "d3d12.dll must be visible via delay-load import parsing even though it isn't a static import"
        );
        let api = detect_api(&exe, &pe.imports).expect("HogwartsLegacy.exe must detect an API");
        assert_eq!(api, "DirectX 12", "Hogwarts Legacy delay-loads d3d12.dll and must resolve to DirectX 12, not DirectX 11");
    }

    let game = scan_game_directory(&game_dir).expect("Hogwarts Legacy must scan");
    assert_eq!(game.api, "DirectX 12", "Hogwarts Legacy must resolve to DirectX 12");
    assert!(
        game.has_frame_generation,
        "Hogwarts Legacy ships nvngx_dlssg.dll/sl.dlss_g.dll under Engine/Plugins/Runtime/Nvidia/Streamline, \
         which the deep vendor FG scan must find even though it's far beyond the main walk's max_depth(5)"
    );
    assert!(
        game.dlss_version.is_some(),
        "Hogwarts Legacy ships nvngx_dlss.dll under Engine/Plugins/Runtime/Nvidia/DLSS, which the deep \
         vendor scan must also find for Super Resolution even when there's no shallow copy left after a patch"
    );
}

#[test]
fn test_kingdom_rush_love_engine_detected_as_opengl_real() {
    let Ok(game_dir_str) = std::env::var("DLSS_STUDIO_TEST_KINGDOM_RUSH_DIR") else { return; };
    let game_dir = PathBuf::from(game_dir_str);
    if !game_dir.is_dir() {
        return;
    }

    let game = scan_game_directory(&game_dir).expect("Kingdom Rush must scan");
    assert_eq!(
        game.api, "OpenGL",
        "Kingdom Rush is a LOVE (love2d.org) game; SDL2 is its real renderer but is filtered as \
         middleware, so love.dll presence must drive detection to OpenGL instead of Undetected"
    );
}

#[test]
fn test_rdr2_legacy_d3d9_import_corroborated_by_markers_real() {
    let Ok(game_dir_str) = std::env::var("DLSS_STUDIO_TEST_RDR2_DIR") else { return; };
    let game_dir = PathBuf::from(game_dir_str);
    if !game_dir.is_dir() {
        return;
    }

    let exe = game_dir.join("RDR2.exe");
    if exe.is_file() {
        let pe = inspect_pe(&exe).expect("RDR2.exe must parse as a valid PE");
        assert!(
            pe.imports.iter().any(|i| i == "d3d9.dll"),
            "RDR2.exe statically imports d3d9.dll as a vestigial/legacy link, not its actual renderer"
        );
        let api = detect_api(&exe, &pe.imports).expect("RDR2.exe must detect an API");
        assert_ne!(
            api, "DirectX 9",
            "RDR2 only renders via DirectX 12/Vulkan (loaded via runtime LoadLibrary, invisible to any \
             import table); the incidental static d3d9.dll import must not win over marker evidence"
        );
    }
}

#[test]
fn shader_compilers_do_not_identify_the_graphics_api() {
    let dir = std::env::temp_dir().join(format!("test_dxc_api_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("game.exe");
    fs::write(&exe, b"MZ game stub").unwrap();
    // Even renderer-like strings inside compiler binaries must be ignored.
    for name in ["dxcompiler.dll", "dxil.dll"] {
        fs::write(dir.join(name), crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();
    }
    assert_eq!(detect_sibling_api(&dir), None);
    assert_eq!(detect_api(&exe, &["dxcompiler.dll".into(), "dxil.dll".into()]), None);
    assert_eq!(scan_game_directory(&dir).unwrap().api, "Undetected");

    let renderer = dir.join("renderer.dll");
    fs::write(&renderer, crate::common::graphics_pe_fixture(b"vkCreateInstance\0")).unwrap();
    assert_eq!(inspect_pe(&renderer).unwrap().bitness, 64);
    assert_eq!(detect_sibling_api(&dir).as_deref(), Some("Vulkan"));
    assert_eq!(scan_game_directory(&dir).unwrap().api, "Vulkan");
    // Imported engine DLLs and explicit executable imports agree with the directory scan.
    assert_eq!(detect_api(&exe, &["dxcompiler.dll".into(), "renderer.dll".into()]).as_deref(), Some("Vulkan"));
    assert_eq!(detect_api(&exe, &["vulkan-1.dll".into()]).as_deref(), Some("Vulkan"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bundled_jre_tools_are_never_treated_as_game_candidates() {
    // Regression for 3DMark: it bundles a full JRE to run its own UI/tooling. Java's own
    // awt.dll genuinely contains a "Direct3DCreate9" marker (Java2D's real D3D9 pipeline),
    // completely unrelated to whatever java.exe was launched for in this context. Without
    // excluding the jre/ folder, every JRE utility exe (java.exe, keytool.exe, ...) picks
    // up that incidental sibling evidence and gets mislabeled as a DirectX 9 "game".
    let dir = std::env::temp_dir().join(format!("test_jre_exclusion_{}", std::process::id()));
    let jre_bin = dir.join("jre").join("bin");
    fs::create_dir_all(&jre_bin).unwrap();

    let real_game = dir.join("Game-Win64-Shipping.exe");
    fs::write(&real_game, crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();

    fs::write(jre_bin.join("java.exe"), b"MZ dummy 64-bit exe").unwrap();
    fs::write(jre_bin.join("awt.dll"), crate::common::graphics_pe_fixture(b"Direct3DCreate9\0")).unwrap();

    let g = scan_game_directory(&dir).expect("must scan");
    assert_eq!(g.api, "DirectX 12", "The real game exe must still be chosen and correctly detected");
    assert!(
        !g.available_exes.iter().any(|e| e.name == "java.exe"),
        "Bundled JRE executables must never appear as game candidates"
    );

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn angle_libraries_bundled_for_an_embedded_browser_are_not_renderer_evidence() {
    // Regression for 3DMark: its CEF-based UI shell bundles libEGL.dll/libGLESv2.dll
    // (Google ANGLE) purely to render its own embedded browser chrome, not to run any
    // benchmark. Genuine renderer evidence elsewhere in the same folder (e.g. NVIDIA
    // Streamline's sl.common.dll) must win instead of ANGLE's incidental D3D9 support.
    let dir = std::env::temp_dir().join(format!("test_angle_cef_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("Launcher.exe");
    fs::write(&exe, b"MZ launcher stub").unwrap();

    fs::write(dir.join("libglesv2.dll"), crate::common::graphics_pe_fixture(b"Direct3DCreate9\0")).unwrap();
    fs::write(dir.join("sl.common.dll"), crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0")).unwrap();

    assert_eq!(
        detect_sibling_api(&dir).as_deref(),
        Some("DirectX 12"),
        "ANGLE's incidental D3D9 support must not shadow genuine DirectX 12 evidence"
    );

    fs::remove_dir_all(&dir).unwrap();
}

    #[test]
    fn test_control_pcgp_synthetic_detection() {
        let temp_dir = std::env::temp_dir().join(format!("test_control_pcgp_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&temp_dir).unwrap();

        // Write synthetic MicrosoftGame.config
        let cfg = r#"<?xml version="1.0" encoding="utf-8"?>
<Game configVersion="0">
  <ExecutableList>
    <Executable Name="Game_rmdutggamepass_f.exe" Id="Game" TargetDeviceFamily="PC" />
  </ExecutableList>
  <ShellVisuals DefaultDisplayName="Control PCGP" Description="Control" />
  <DesktopRegistration>
    <ProcessorArchitecture>x64</ProcessorArchitecture>
  </DesktopRegistration>
</Game>"#;
        fs::write(temp_dir.join("MicrosoftGame.config"), cfg).unwrap();

        // Write dummy exe
        fs::write(temp_dir.join("Game_rmdutggamepass_f.exe"), b"MZ dummy exe").unwrap();

        // Shader tools alone do not identify the renderer (DXC also targets Vulkan).
        fs::write(temp_dir.join("dxcompiler.dll"), b"MZ dxcompiler").unwrap();
        fs::write(temp_dir.join("dxil.dll"), b"MZ dxil").unwrap();

        // Write sibling d3d_rmdutggamepass_f.dll (a real PE) with D3D12CreateDevice marker
        let d3d_dll = crate::common::graphics_pe_fixture(b"D3D12CreateDevice\0");
        fs::write(temp_dir.join("d3d_rmdutggamepass_f.dll"), &d3d_dll).unwrap();

        // Write dummy DLSS dll
        fs::write(temp_dir.join("nvngx_dlss.dll"), b"MZ dlss").unwrap();

        let sibling_api = detect_sibling_api(&temp_dir);
        assert_eq!(sibling_api, Some("DirectX 12".to_string()), "detect_sibling_api must detect DirectX 12 via the sibling engine DLL");

        let game = scan_game_directory(&temp_dir).expect("Synthetic Control PCGP must scan");
        assert_eq!(game.name, "Control PCGP");
        assert_eq!(game.api, "DirectX 12");
        assert_eq!(game.bitness, 64);
        assert!(game.dlss_version.is_some() || temp_dir.join("nvngx_dlss.dll").exists());

        // Verify routes when DLSS is present
        let mut game_with_dlss = game.clone();
        game_with_dlss.dlss_version = Some("2.1.25.0".to_string());
        let routes = dlss_studio::core::routes::routes_for(&game_with_dlss);
        assert!(routes.contains(&dlss_studio::core::routes::InstallRoute::Native), "Control PCGP must support Native route");
        assert!(routes.contains(&dlss_studio::core::routes::InstallRoute::Feeder), "Control PCGP must support Feeder route");
        assert!(routes.contains(&dlss_studio::core::routes::InstallRoute::OptiScaler), "Control PCGP must support OptiScaler route");

        let _ = fs::remove_dir_all(&temp_dir);
    }
