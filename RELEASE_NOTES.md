# DLSS 5 Studio v2.0.3 ⚡

### RTX 30 fork integration

- Integrates upstream Studio 2.0.3 while retaining the fork's experimental RTX 30 backend and deployment/recovery protections.
- Updates DLSSG SM86 to pinned 0.4.3 (`75f8cd65fa45a2166b50879c18c57d7f3d03f33c`): individually verified proxies, backend, kernel pack, bundled DLSS-G runtime (XeSS-FG pack not deployed; deployed to a `dlssg_sm86\` folder) and notices. The INI is written in the 0.4 layout (`[DLSSG] Optimized` / `Preset`); 0.3.x spellings that 0.4 rejects are dropped when an INI is carried over. 0.4 requires NVIDIA driver R580 or newer. Upstream 0.3.5 fixes a defect present since 0.3.0 where re-creating the frame-generation feature (menu/resolution/quality changes, toggling frame generation) could use the wrong optimized inference kernel, causing corrupted generated frames or random crashes/driver resets.
- Adds SM86 options to the game sheet: FG preset (A/B/C), FG quality (Precise / Fast / Performance), DLSS Super Resolution and Ray Reconstruction acceleration (Off / Performance / Precision, downloaded once from the pinned release archive), in-game timing HUD and verbose log. Big Picture keeps the values already in the INI.
- Neural Rendering runtime is fetched automatically: deploying from the desktop app, Big Picture or the Frame Generation CLI downloads the Streamline + DLSS-NR bundle (`nvngx_dlssnr.dll`) from the CDN when it is missing, instead of only showing manual instructions. The guidance modal stays as the fallback if the download fails, and the startup check now also looks for `nvngx_dlssnr.dll`.
- Recognizes managed 0.3.4 and 0.3.5 DLLs for in-place upgrade, rollback, and removal; new payloads must match 0.4.3. Failed upgrades recover the old installation.
- Adds 5x and 6x ceiling options to the SM86 multiplier selector, matching the 0.3.5 runtime's raised cap (`MaxGeneratedFrames` up to 5). The Ada/RTX 40 MFG-unlock route is unaffected and remains capped at 4x.
- Restores the installed SM86 multiplier in the game sheet. Renderer **Force Override** does not bypass GPU/API/native-FG, integrity, ownership, or recovery checks.
- Big Picture mode uses the same Frame Generation policy as the desktop sheet: RTX 30 deploys SM86 with 2x–6x ceilings (downloading the verified runtime when needed) and no longer shows the RTX 40 hardware advisory.
- The game sheet has one **Neural Rendering** card on every route: enable flag, Pre-SR passes (OptiScaler) and style preset, saved per game like Frame Generation.
- Reinstalling SM86 without options (Big Picture, CLI) keeps INI values Studio cannot represent; runtime logs under `dlssg_sm86\logs` no longer block reinstalls; the Clean action keeps proxy slots another mod has taken over; downloads use a 60 s idle timeout instead of a 5 minute total deadline.
- Requires an NVIDIA driver of R580 or newer for SM86 0.4.
- RTX 30 support remains experimental; see [setup and validation](docs/RTX30-SM86.md).

### Graphics API detection fixes

- Detect DirectX 12 via delay-load imports (e.g. Hogwarts Legacy, which statically imports `d3d11.dll` but only delay-loads `d3d12.dll` for its runtime RHI switch).
- Recognize native Frame Generation and Super Resolution DLLs shipped deep under `Engine/Plugins/Runtime/**` (Nvidia Streamline/DLSS), previously invisible to the scan's depth limit — including titles where a patch removed the shallow copy entirely (e.g. Hogwarts Legacy's DLSS detection after an update).
- Recognize LOVE (love2d.org) engine games (e.g. Kingdom Rush and its sequels) as OpenGL instead of leaving them Undetected.
- Corroborate a legacy DirectX 9 static import (e.g. Red Dead Redemption 2's vestigial `d3d9.dll` link) against marker evidence instead of trusting it outright, while still trusting an exe explicitly named for its API (e.g. Sims 4's dedicated `TS4_DX9_x64.exe`) unconditionally.
- Stop excluding standalone benchmark titles whose own exe name contains "benchmark" (e.g. Bright Memory Infinite Benchmark was previously invisible to the scanner entirely); deprioritize instead of hard-excluding so a real game exe still wins when both exist in the same folder.
- Exclude bundled JRE/JDK runtimes from candidate scanning and treat ANGLE (`libEGL`/`libGLESv2`) as CEF-adjacent middleware, fixing false DirectX 9 results caused by incidental evidence in an unrelated bundled Java runtime or an embedded browser UI (e.g. 3DMark).

> **Neural Rendering deployment gating, interactive Streamline guidance with RenoDX Discord access, Cloudflare R2 add-on CDN distribution, and Skynizz v1.2.1 DLSS 5 OptiScaler integration.**

---

### 🧠 Neural Rendering & Streamline Deployment Gating

- **Proactive Model Verification & Deployment Gating**:
  - Enforced strict deployment gating across all routes (OptiScaler, Native ReShade, and Feeder): deployment will not proceed if the Neural Rendering runtime (`nvngx_dlssnr.dll`) is missing from `components/streamline/`.
  - The Game Detail "Deploy" button proactively checks cache status and brings up the guidance modal directly, preventing broken in-game injections.
- **Streamline Guidance Modal & RenoDX Discord Integration**:
  - Interactive modal providing clear instructions on completing the Streamline setup.
  - Direct inline link to the RenoDX Discord server to obtain the modded Neural Rendering runtime for RTX 20/30/40 cards.
  - Added a dynamic **"Verify & Refresh"** button that validates `is_streamline_complete()` on demand and automatically dismisses the modal with a confirmation toast once the model is detected.
  - Includes a "Manual Open Folder" button directly opening the `components/streamline/` directory in Windows Explorer.
- **Visual Add-on Cache Status Badging**:
  - The Add-ons page Streamline card now displays a prominent yellow `⚠ Incomplete` badge if base Streamline SDK files are cached but `nvngx_dlssnr.dll` is missing.
- **Detached URL Launcher (Freeze Fix)**:
  - External links now spawn in a detached background worker thread using Win32 `CREATE_NO_WINDOW (0x08000000)`, completely resolving UI freezes when users close external browser windows.

---

### 🔄 Priority-Based RenoDX Engine & Authentic PE Header Versioning

- **Priority-Based Add-on Resolution**:
  - Runtime component discovery prioritizes modern `renodx-dlss.addon64` (Priority 1) while seamlessly retaining backward compatibility with legacy `renodx-dlss5.addon64` (Priority 2 fallback) for existing installations.
  - Automatically purges conflicting alternate add-on files in the target game directory upon deployment to ensure ReShade does not attempt dual hooks.
- **Authentic PE Version Inspection & In-App Updates**:
  - Inspects actual PE file headers directly from `.addon64` binaries (detecting `v0.2026.0827.2036` on legacy files vs `v0.2026.1016.1704` on modern builds) rather than relying on stale `"latest"` entries in the manifest.
  - Older installations immediately show the `v0.2026.0827.2036 → v0.2026.1016.1704` upgrade path with a one-click `[ Update to v0.2026.1016.1704 ]` button in Settings > Add-ons.
  - Directly resolves and downloads `renodx-dlss.addon64` (~3.2 MB) from high-speed Cloudflare R2 storage without GitHub API latency or rate limits.

---

### ⚡ OptiScaler DLSS 5 v1.2.1 & Pre-SR Enhancements

- **Skynizz OptiScaler DLSS 5 v1.2.1 Integration**:
  - Upgraded built-in OptiScaler component catalog to Skynizz's v1.2.1 release featuring advanced Neural Reconstruction INI tuning, luminance stability (`CacheLowTemporal`), and x8 performance presets.
  - Direct Feature 18 parameter forwarding and robust proxy hooking.
- **Dynamic Add-on Version Discovery**:
  - Eliminated hardcoded addon version tables in favor of dynamic runtime inspection and self-healing directory unwrapping.

---

### 🌐 Cloudflare R2 Add-on CDN Distribution

- **High-Speed CDN Distribution**:
  - Migrated add-on asset hosting to dedicated Cloudflare R2 CDN storage (`pub-fc0eb49bf297443d8eb1e209c15135fe.r2.dev`) for faster, rate-limit-free worldwide downloads.
  - Maintained automated fallback resolvers across all component downloaders to guarantee resilient multi-source asset acquisition.

---

### 🛡️ Journal Parity & Vanilla Backup Continuity

- **Cryptographic File Parity & Snapshot Preservation**:
  - Preserves genuine unmodded vanilla backups through successive cross-route swaps without requiring an intermediate restore.
  - Guaranteed clean uninstall and rollback with 100% byte-for-byte file parity, preventing mod proxies from corrupting backup directories.

---

### 📦 Included Packages & Downloads

| File | Type | Description |
| :--- | :--- | :--- |
| **`dlss-studio-v2.0.3-setup.exe`** | Standalone Setup / Installer (Recommended) | Native Rust setup wizard with configurable install and data storage locations, Start Menu & Desktop shortcuts, and Windows registration. |
| **`dlss-studio-v2.0.3-portable.exe`** | Portable Executable | Standalone self-contained executable. Run anywhere with no installation required. |
| **`dlss-mip-fix.addon64`** | D3D12 Mip Companion Add-on | Standalone pure Rust ReShade companion add-on for D3D12 mip level bias tuning and texture filtering. |

---

### 📜 Previous Releases

<details>
<summary><b>DLSS 5 Studio v2.0.2 — Sunshine / Apollo Streaming Lifecycle & Smooth Big Picture Transitions</b></summary>

- **Sunshine / Apollo Stream Lifecycle Management**:
  - Registered DLSS Studio in `apps.json` with canonical Sunshine options (`auto-detach: false`, `wait-all: false`, `exit-timeout: 5`).
  - Resolves an issue where exiting Big Picture left the Moonlight stream hanging on a frozen screen. Sunshine now detects process exit immediately, terminates the stream, destroys the virtual display, and returns Moonlight to the client menu.
- **Dual-Event Streaming Process Bridge**:
  - Spawning a secondary instance via `--big-picture` signals the running desktop window to switch to Big Picture mode and holds the stream session until exit without single-instance mutex collisions.
  - Monitors both the stream exit event and desktop process lifecycle with zero CPU polling via Win32 `WaitForMultipleObjects`.
- **Smooth Enter & Exit Transitions**:
  - Added dedicated blackout transition screens (`bp_entering_title`, `bp_exiting_title` localized across all 14 supported languages) to conceal desktop window repositioning and virtual display switching.
  - Cleaned and reset launch overlay signals on desktop return to prevent freezes.
- **Refined Exit Confirmation Dialog**:
  - Simplified the Big Picture exit modal to two distinct action buttons (*Exit Big Picture* / *Cancel*).
- **Core Domain Modularization**:
  - Restructured monolithic core architecture into 18 dedicated submodules (`routes/`, `advisories/`, `payloads/`, `scan/`, `steamart/`, `journal/`, `addons/`, `platform/`, `vibepollo/`, `utils/`) for clean domain separation and improved maintainability.
- **In-Process Setup Extraction**:
  - Replaced external process invocations during setup extraction with in-process Win32 registry and process APIs for instantaneous payload unbundling.

</details>

<details>
<summary><b>DLSS 5 Studio v2.0.1 — Universal RTX 40 MFG Module & DirectX 11 OptiScaler D3D11on12 Interop</b></summary>

- **Universal RTX 40 Multi-Frame Generation (Dashdogy Core Module)**:
  - Integrated Dashdogy's standalone `RTXMFG.dll` as a first-class core component alongside RenoDX MFG Unlock.
  - Added live cache checking and dynamic GitHub API release resolution (`resolve_latest_dashdogy_mfg`) with dedicated Add-on page UI cards.
  - Automatically deploys `version.dll` and generates matching `RTXMFG-Universal.json` and `RTX40MFG-Universal.json` configuration profiles.
  - Pre-configures `OptiScaler.ini` (`[FrameGen] External = true`, `[Dx11withDx12] BuiltinMfgUnlock = true`, `UseDelayedInit = true`, and interpolation count overrides).
- **DirectX 11 OptiScaler D3D11on12 Interop & Streamline 2.14.1 Stack**:
  - Robust first-class DirectX 11 OptiScaler support bridging DX11 DLSS calls through `D3D11on12` to modern DLSS 5 Neural Rendering.
  - Deploys verified Streamline 2.14.1 stack into `OptiScaler/streamline/` and `nvngx_dlssg.dll` to root on DX11 titles, permanently eliminating `DXGI_ERROR_DEVICE_REMOVED` crashes.
  - Injected non-blocking blue configuration notice (`AdvisorySeverity::Info`) alerting users that DirectX 11 Multi-Frame Generation operates via D3D11on12 and requires an in-game DLSS setting.
- **Cumulative Injected History (`added_history.json`) & Backup Continuity**:
  - Introduced cumulative `added_history.json` tracking immune to 5-manifest rollback pruning, guaranteeing 100% clean restoration with zero orphan DLLs.
  - Carries forward genuine unmodded vanilla backups through successive route hot-swaps without intermediate restore.
- **Scanner Accuracy & Vulkan Gating**:
  - Gated Vulkan titles from reporting false positive Frame Generation support (`Unsupported (Vulkan API)`).
  - Removed `sl.dlss.dll` from the Frame Generation heuristic.
  - Prevented mod-deployed `nvngx_dlssg.dll` from triggering false Native DLSS-G detection via journal verification.
  - Sandboxed test environment for `vulkan_layer.rs` to prevent automated test runs from modifying host registry keys.
- **Dynamic Route Advisories Engine**:
  - Added `get_mfg_advisory_with_route` evaluating active route and backend limitations across Vulkan, Feeder, and DirectX 11 with zero user lockouts.
- **Multilingual Copy Refresh**:
  - Refreshed `feature_mfg_desc` and notes across all 14 supported languages to reference the Universal RTX 40 MFG module.

</details>

<details>
<summary><b>DLSS 5 Studio v2.0.0 — Big Picture Mode & Pure Rust Mip Companion Add-on</b></summary>

- **Big Picture Mode (10-Foot Television & Gamepad Interface)**:
  - Console experience with native XInput gamepad navigation, dynamic hero backdrop vignetting, full-screen game showcase, and quick store filtering.
  - Profile options: One-click "Apply & Play" and instant "Play", Neural Rendering Style presets, OptiScaler Pre-SR multi-pass tuning, and 4x Multi-Frame Generation toggling.
  - Safe exit confirmation modal requiring explicit confirmation before returning to the desktop view.
- **Pure Rust D3D12 Mip Companion Add-on (`dlss-mip-fix.addon64`)**:
  - Rebuilt the D3D12 Mip Companion Add-on in 100% pure Rust (`crates/addons/dlss-mip-addon/`), replacing legacy C++ binaries.
  - Dynamically inspects and tunes texture descriptor mip biases and resource filters at runtime to eliminate mip degradation and blur during DLSS upscaling across multi-engine titles.
- **Dynamic Startup Downloader Internationalization**:
  - Full reactive stage tracking (`Checking`, `Connecting`, `Downloading`, `Verifying`, `Retrying`) localized across all 14 supported languages with live byte and total MB formatting.
- **Robust Uninstaller Trampoline Isolation**:
  - Completely isolated uninstaller execution using unique per-process temporary binaries (`dlss_studio_uninstall_{pid}_{timestamp}.exe`) to prevent file locks during self-replacement, paired with automatic scheduled cleanup on exit.
- **Vibepollo / Apollo Streaming Integration**:
  - Automatically detects Sunshine / Apollo / Vibepollo host installations on Windows.
  - Gated settings toggle in desktop settings: cleanly adds or removes DLSS Studio Big Picture mode (`--big-picture`) in `apps.json` with elevation handling and app art.
- **Unified Multilingual Localization**:
  - Full Big Picture mode and core interface support integrated across all 14 languages leveraging the unified translation engine.

</details>

<details>
<summary><b>DLSS 5 Studio v1.0.8 — Feeder Route MFG Detection & DirectX 11 Advisory Release</b></summary>

- **Feeder Route Multi-Frame Generation Detection (Issue #7)**:
  - Resolved an issue where games utilizing the DLSS 5 Feeder route showed "Unsupported (requires native DLSS-G)" in the specifications panel despite having MFG active via the Feeder path.
  - The game detail panel now specifically inspects for active Feeder route deployments rather than checking solely for native DLSS-G.
- **DirectX 11 Route Incompatibility Advisory & Anti-Suppression**:
  - When inspecting pure DirectX 11 games (such as *A Plague Tale: Innocence*), the UI presents an explicit High Incompatibility Advisory banner explaining that Multi-Frame Generation and certain OptiScaler paths require DirectX 12 presentation pipelines.
  - Added an anti-suppression architecture ensuring prior feeder manifests or proxy hooks cannot suppress compatibility warnings.
  - Includes a "Deploy with Force Override" button (`btn_deploy_override`) with dedicated warning styles and complete localization across all 13 supported languages.
- **5-Manifest Backup Retention Engine (`prune_old_manifests`)**:
  - Implemented an automatic journal pruning engine retaining the top 5 most recent `manifest.json.done-*` backup records.
  - Automatically cleans orphaned `originals/{timestamp}` backup directories no longer referenced by active or retained manifests.

</details>

<details>
<summary><b>DLSS 5 Studio v1.0.7 — Window Drag Event Fix & Squircle Accordion Release</b></summary>

- **Window Drag Event Fix Across All Screens**: Bounded window dragging strictly to designated header surfaces (`.toolbar`, `.brand`, and empty sidebar spacer).
- **Theme-Harmonious Accordion Trigger**: 20×20px rounded squircle with razor-sharp SVG chevron matching feature checkboxes.
- **High-Contrast Light Theme Styling**: Eliminated glow washes with high-contrast rust and badge colors.
- **Toast Feedback 2-Second Auto-Dismiss Timer**: 2000ms dismiss timer with debounced multi-click reset.
- **Complete Multilingual Translation**: Localized strings across all 13 supported languages.

</details>

<details>
<summary><b>DLSS 5 Studio v1.0.6 — Route Advisory Engine & Deployment Reflection Release</b></summary>

- **Route Advisory & Force Override Engine**: Interactive advisory model with high incompatibility warnings and force override deployment.
- **Automatic Deployment State Reflection**: Restores UI controls from disk inspection.
- **Intelligent Optimal Path Auto-Selection**: Automatic optimal route selection for vanilla games.
- **Dynamic Executable Switching**: Route updates dynamically on executable switch for unpatched titles.

</details>

<details>
<summary><b>DLSS 5 Studio v1.0.5 — Graphics API Detection & Non-Game Filtering Release</b></summary>

- **Dedicated Interactive Uninstaller & Clean Directory Purge**: Dedicated uninstaller UI with temp trampoline worker pattern.
- **ReShade Framework Suite & Feeder Verification**: Bundled `DrawText.fxh` and `FontAtlas.png`.
- **Non-Game Executable Filtering**: Automatic filtering of `*config.exe`, `*settings.exe`, `*setup.exe`, etc.
- **DirectX 9 vs DirectX 10 UE3 Detection**: Fixed false positive detection on legacy Unreal Engine 3 games.
- **Relic Modular Rendering Recognition**: Supported modular render libraries (`spDx9.dll`, etc.).
- **True "Undetected" Fallback Labeling**: Replaced ambiguous DX11 fallbacks for bootstrap stubs.

</details>

<details>
<summary><b>DLSS 5 Studio v1.0.1 — Hotfix Release</b></summary>

- **DLSS 5 Feeder Neural Rendering**:
  - Restored `NeuralUplift=1` in `ReShade.ini` during Feeder route deployments.
  - Resolves an issue where Neural Reconstruction (Feature 18) was initialized in a disabled state at launch, enabling seamless DLSS-NR execution across non-DX12 titles (such as DirectX 11 executables like `bg3_dx11.exe`).
- **Setup & Installation Defaults**:
  - Defaulted install directory to `C:\DLSS 5 Studio` and data directory to `C:\DLSS 5 Studio\data` for smooth, permission-friendly installs on standard user accounts without requiring elevation prompts.
  - Added real-time visual warning banners in the setup wizard when protected system directories (`Program Files`) are manually selected.
- **Documentation & Upstream Attribution**:
  - Updated OptiScaler attribution in `README.md` to credit `wilsjo2/OptiScaler-DLSSNR-PreSR-Multipass` for the Pre-SR Multipass and DLSS-NR runtime implementation.

</details>

---

**Compatibility**: Windows 10 (1903+) or Windows 11 (64-bit) • NVIDIA GeForce RTX 20/30/40/50-Series (RTX 40-Series required for 4x Multi-Frame Generation).
