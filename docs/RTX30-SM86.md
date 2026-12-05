# Experimental RTX 30 Frame Generation

This fork manages `dlssg_for_sm86` as an external runtime; it does not implement
DLSS-G itself. This is experimental and has not been validated on physical RTX
hardware by the implementation author. Existing RTX 40 routes remain available.

## Eligibility and setup

1. Use Windows x64 and a GeForce RTX 30-series GPU. Studio prefers a detected
   NVIDIA adapter over an integrated adapter; ensure the game uses that adapter.
2. Select a 64-bit DirectX 12 rendering executable. Ambiguous API detection,
   DX11, Vulkan, RTX 20, and unknown GPUs fail closed.
3. The game must include its original `nvngx_dlssg.dll` or `sl.dlss_g.dll`.
   `sl.dlss.dll` is Super Resolution, not Frame Generation. Files introduced by
   Studio's manifest do not qualify as native DLSS-G support.
4. Enable **Frame Generation — DLSSG SM86 (experimental, RTX 30)** in the game
   sheet. The feature is opt-in. Choose a 2x, 3x, 4x, 5x, or 6x ceiling (5x/6x
   require the 0.3.5+ runtime; Studio pins 0.4.3).
5. Install while the game is closed. Studio downloads the pinned external
   runtime and notices from upstream, verifies SHA-256, then deploys it.
6. Start the game and enable DLSS Frame Generation in its own settings. The
   selected ceiling does not force the game to request that multiplier.

### DLSS-G injection through OptiScaler

Step 3 can be skipped on the OptiScaler route when the game ships its own
upscaler as a DLL OptiScaler can hook, and no Streamline of its own
(`sl.interposer.dll`). Accepted upscaler evidence, never counting files Studio
added or OptiScaler's own copies inside `OptiScaler/`:

| Upscaler | DLL in the deployment, executable, or game directory |
| --- | --- |
| DLSS Super Resolution 2.0+ | `nvngx_dlss.dll` (DLSS 1.x is refused) |
| XeSS | `libxess.dll` |
| FSR 2 | `ffx_fsr2_api_dx12_x64.dll` |
| FSR 3.1 / FidelityFX API | `amd_fidelityfx_dx12.dll` or `amd_fidelityfx_loader_dx12.dll` |

Statically linked FSR has no DLL to detect and is refused. DLSS 1.x integrations
(e.g. Monster Hunter: World, Battlefield V) do not provide the DLSS 2+
jitter/motion-vector inputs OptiScaler needs, and an unreadable DLSS version
fails closed. Studio then:

- writes `FGInput=upscaler`, `FGOutput=dlssg`, `FGNvngxReplacement=None` and
  `[OptiFG] HUDFix=true` into `OptiScaler.ini`, so OptiScaler requests DLSS-G
  with the inputs the game passes to its upscaler;
- for XeSS/FSR-only games, deploys Studio's `nvngx_dlss.dll` into
  `OptiScaler/` (OptiScaler's default `OptiDllPath`), so OptiScaler can
  replace the game's upscaler with DLSS; it is removed with that directory;
- sets `[DLSSG] AdaMfgUnlock=false`, leaving architecture reporting to SM86;
- deploys the complete Streamline 2.14.1 stack only into
  `OptiScaler/streamline` (no `nvngx_dlssg.dll` in the game directory, so a
  later route switch cannot leave it behind);
- deploys the same verified SM86 proxies and INI as the native path.

The ceiling is conservatively 2x–4x: 5x/6x support of the bundled Streamline
DLSS-G plugin is unverified, and upstream SM86 documents that forcing more
frames than a plugin supports breaks Frame Generation or crashes. Enable the
upscaler (DLSS, XeSS, or FSR) in the game, keep the game's own frame generation
off, and turn Frame Generation on from the OptiScaler overlay (Insert). The
deployer re-derives injection from a fresh scan, rejects ceilings above 4x and a
missing Streamline or DLSS runtime payload before changing files, and a
reinstall keeps classifying the game as injected because Studio-added DLSS and
DLSS-G files are never native evidence.

Without game-provided HUD-less color and with camera data reconstructed from
the upscaler inputs, expect possible HUD artifacts and glitches on scene cuts
and menus. Native and Feeder routes cannot inject DLSS-G.

| Studio ceiling | SM86 `MaxGeneratedFrames` |
| --- | --- |
| 2x | 1 |
| 3x | 2 |
| 4x | 3 |
| 5x | 4 |
| 6x | 5 |

Optimized mode is `1`, the compatibility preset is `Auto`, logging level is `1`,
and the runtime mode is `Bundled`. Unrelated INI sections are retained. Advanced
experimental settings are not added or exposed by Studio.

## Options

The game sheet exposes the SM86 options that matter for Frame Generation; they
are written to `dlssg_sm86.ini` on deploy and read back from it when the sheet
opens:

- **FG preset** (`[DLSSG] Preset`): `A` default, `B` UI recomposition, `C` FG Lite
  (faster, softer HUD and edges).
- **FG quality**: *Precise* (`Optimized=1`, bit-identical to the official runtime),
  *Fast* (`Optimized=2`, lossy image kernels) or *Performance* (`Mode=Performance`,
  INT8 2:4 sparse path, lower VRAM).
- **Timing HUD** (`[Debug] DebugHud=1`, `ToggleOfficialKey=F9`) and **verbose log**
  (`[Logging] Level=2`, writes `dlssg_sm86\logs\dlssg_sm86.log`).

- **Super Resolution** (`[SuperResolution] Mode`) and **Ray Reconstruction**
  (`[RayReconstruction] Mode`): *Off* (the game keeps its own DLSS), *Performance*
  (`Auto-PERF` / `Performance`, distilled sparse INT8 kernels, fastest) or
  *Precision* (`Auto-INT8` / `Mixed`, near-lossless INT8). RTX 30/20 only and they
  need NVIDIA driver R580 or newer. Upstream reports roughly 10% more real frames
  for Super Resolution and about 15% for Ray Reconstruction in path-traced titles;
  rare scenes outside its training set can show small artifacts, in which case switch
  back to Precision or Off. The SM86 loader redirects the game's DLSS calls to its own
  bundled runtimes, so the game's `nvngx_dlss.dll` / `nvngx_dlssd.dll` are not modified.

The packs (`dlssg_sm86\sr\`, `dlssg_sm86r\`, about 190 MB) are not in the upstream
Git tree, only in its release archive. When one of these options is enabled Studio
downloads that archive once (about 145 MB, SHA-256 pinned), extracts only the needed
files into the cache and hash-verifies each one. Turning a feature off on the next
deploy removes its pack from the game folder.

Big Picture does not change them: a deploy from there keeps whatever the game's
INI already holds. Restart the game after changing options.

## Payload and ownership

Pinned upstream: [dlssg_for_sm86 0.4.3, commit 75f8cd6](https://github.com/sdli1995/dlssg_for_sm86/tree/75f8cd65fa45a2166b50879c18c57d7f3d03f33c).
The files below are individually hashed in `src/core/sm86_fg.rs`:

- `version.dll`
- `alternatives/winmm.dll` → `winmm.dll`
- `alternatives/dbghelp.dll` → `dbghelp.dll`
- `alternatives/dinput8.dll` → `dinput8.dll`
- `THIRD_PARTY_NOTICES.txt` → `dlssg_sm86_THIRD_PARTY_NOTICES.txt`
- `dlssg_sm86/backend/sm86_backend.dll`, `dlssg_sm86/kernels/fg_kernels.dll` and
  `dlssg_sm86/runtime/nvngx_dlssg.dll` (bundled 310.9.16 runtime) → a `dlssg_sm86\`
  folder beside the proxies

Since 0.4.0 the proxies are small loaders and the runtime lives in that folder
(about 30 MB in total instead of four 30 MB builds). The XeSS-FG pack is not
deployed because Studio always selects `Engine=DLSS`; Super Resolution and Ray
Reconstruction packs are not deployed either and those switches stay `Off`.
Upstream 0.4.1 made an NVIDIA driver of R580 or newer a hard requirement:
older drivers leave Frame Generation disabled.

These are distinct forwarding DLLs, not four renamed copies of `version.dll`.
The first loaded proxy activates the runtime; the others forward system calls.
The initial implementation deploys all four or refuses the installation. An
occupied game/foreign-mod slot is never overwritten. A journal-owned RTXMFG
`version.dll` from the previous OptiScaler installation may be replaced.
Single-proxy profiles require title-specific load-path validation and are not
implemented. Neither `dxgi.dll` nor `d3d12.dll` is used as an SM86 proxy.

The payload is downloaded only when this backend is selected, cached separately
under Studio's components directory, and reverified before deployment. No SM86
binaries, NVIDIA runtime, or GPL runtime source are included in Studio's source
tree or executable. Downloading from upstream is not a determination that
redistribution rights have been granted. Any packaging or redistribution of
the runtime still requires review of the upstream and NVIDIA terms. Upstream
third-party notices are retained verbatim in the cache and the game directory.

### Updating from SM86 0.3.4 / 0.3.5

Studio retains the exact filename-specific 0.3.4 and 0.3.5 hashes for ownership,
upgrade, rollback, and removal. Reinstall with SM86 enabled to replace all four
proxies with the pinned 0.4.3 builds and add the `dlssg_sm86\` folder; no manual
DLL deletion is required. New payload verification accepts only 0.4.3. A failed
upgrade recovers the previous files and configuration from its checkpoint.
Foreign or externally modified files block the operation.

The 0.4 loader no longer reads `[FrameGeneration] Optimized` and
`[Compatibility] Preset` (a lone `Optimized` there disables Frame Generation), so
Studio rewrites them as `[DLSSG] Optimized=1` / `Preset=A` when it carries an
existing INI over and removes the retired `[Runtime] CacheDirectory`.
Restoring removes the managed files and the emptied `dlssg_sm86\` folders; a
folder that still holds runtime logs is left in place.

The game sheet reflects deployed renderer settings and reads SM86's
configured 2x–6x ceiling. Renderer route advisories and **Force Override**
remain available, but cannot bypass SM86 GPU/API/native-FG eligibility, payload
integrity, proxy ownership, or recovery guards.

## Rendering and restore

- SM86 never installs the RenoDX Ada MFG add-on or standalone RTXMFG alongside
  itself. The rendering route's non-FG functionality is retained.
- OptiScaler is configured to yield Frame Generation externally. Its automatic
  replacement of the game's Streamline stack is skipped for SM86; compatibility
  of this combination still needs real-game testing.
- Proxy names, backend, added files, and replaced configuration are journaled.
  A backup is required to succeed before an existing file is overwritten, and
  the manifest is persisted before each tracked write.
- Reinstalls and switches involving SM86 checkpoint the previous managed files,
  directories, settings, and manifest separately from vanilla backups. Reported
  installation errors recover that previous installation, including failures
  after new proxies and configuration have been written. First-install errors
  restore the originals.
- Interrupted switches retain a recovery marker and block further installs.
  **Restore originals** first recovers the checkpoint, then restores the vanilla
  files. If rollback itself fails (for
  example due to a file lock), keep `_DLSS5_Backup` and retry restore before
  another install.
- An unreadable or malformed active journal blocks installation and restore;
  it is never treated as permission to clean up untracked files. Preserve
  `_DLSS5_Backup` and repair the journal before retrying.
- SM86 restore removes tracked files and only empty managed directories. Files
  added by the user inside those directories are retained. Installing or
  switching routes refuses unmanaged files in renderer cleanup directories;
  move those files elsewhere before proceeding.
- Completed installs refuse to delete SM86 proxies changed by another tool.
  In-progress manifests remain recoverable after an interrupted copy.
- Reinstallation carries forward original backups and added-file ownership.
  Disabling SM86 removes its managed proxies/configuration/notices and restores
  any original configuration. A proxy changed by another tool blocks switching.
- Runtime-created logs (`dlssg_sm86/logs`) and the upstream user-level bundle
  cache are not recursively deleted; Studio does not own those directories.

Allow temporary disk space for one additional copy of the existing managed
installation during a reinstall or backend switch. Its checkpoint is removed
after a successful commit or rollback. The headless `--deploy-optiscaler` command
uses the same GPU/backend checks and downloads SM86 when its cache is missing.

DLL injection may be incompatible with anti-cheat or game policies. Existing
process and anti-cheat safeguards still apply. Do not treat this feature as
approval to use it in protected online games.

## Validation

Run on Windows:

```powershell
cargo check --locked --all-targets
cargo test --locked --bin dlss-studio
cargo test --locked --bin dlss-studio sm86_verified_payload_lifecycle -- --ignored --nocapture
```

New tests cover GPU classification, API/bitness/native-FG gating, Ada routing,
multiplier translation, INI preservation, foreign proxy rejection, old-manifest
compatibility, repeated and failed manifest saves, interrupted-switch recovery,
restore, and backup continuity.
The final command downloads and verifies both pinned proxy sets (about 240 MB),
then exercises install, reinstall, rendering/backend switches, and restoration
in a synthetic game directory. It also injects late reinstall/route-switch
failures and compares every previous file and the manifest after rollback,
and verifies that a proxy in the wrong filename slot is rejected by scanning.
It also upgrades an actual legacy-pinned proxy set and verifies that a
partially failed version upgrade restores all four old DLL hashes, its INI, and its manifest.
The DLLs are copied as data, never loaded or
executed. Windows CI runs this separately from the offline unit tests.

Before calling the feature production-ready, test Cyberpunk 2077, Black Myth:
Wukong, and Final Fantasy VII Rebirth on physical RTX 30 hardware. For each
rendering route, check 2x–6x requests, logs showing one active proxy, game
restarts, repeat installation, disabling FG, route changes, restore, and a
deliberately occupied proxy slot. Compare original-file hashes after restore.
Also repeat existing RTX 40 workflows to verify behavior has not regressed.

For DLSS-G injection, also test a DLSS SR-only, an XeSS-only, and an FSR
3.1-only D3D12 title on physical RTX 30 hardware: OptiScaler overlay FG toggling, 2x–4x, HUD and scene cuts,
`dlssg_sm86/logs/backend_*.jsonl` showing an active route, and restore.

Deferred: RTX 20, DX11, Vulkan, 6x, render-path proxies, title-specific single
slots, advanced tuning, translations of the new experimental UI text, and
injection for statically linked FSR or games bundling their own Streamline.

## Release readiness

Passing CI does not establish production readiness. In addition to the GPU/game
matrix above, a stable release requires a release build and installer/portable
smoke tests on clean Windows systems, recovery checks with file locks and low
disk space, and resolution of the applicable third-party distribution terms.
The existing release workflow supports unpublished drafts and published
prereleases; these options are honored and neither is marked as the latest
stable release. It refuses to replace an existing release automatically.
