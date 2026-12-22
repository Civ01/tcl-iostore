# Development and test environment

How to rebuild, from nothing, the machine tcl-iostore is developed and tested on: the build,
the automated tests with real game containers, and Total Commander running the plugin under
Wine. Written after the workspace was purged on 2026-12-22 and rebuilt; every step here was run
then. `tools/env/setup.sh` does all of it in one go (§2).

## 1. What the environment is

| Item | Version / location | Why |
|---|---|---|
| OS | Ubuntu 24.04.5 LTS (noble), x86_64, root | sandbox image |
| Rust | stable (1.97.0 on 2026-12-22), targets `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-gnu` | tests on Linux, plugin DLL for TC |
| MinGW | `mingw-w64` 11.0.1 (gcc 13-win32) | linker for the Windows target |
| **Wine** | **WineHQ `winehq-stable` 11.0.0.0~noble-1** (`/opt/wine-stable`, `wine --version` = `wine-11.0`) | same version as all earlier TC runs, so results compare |
| X | Xvfb `:99` 1600×1000×24 + openbox 3.6.1, xdotool, ImageMagick `import` | TC needs a display and a window manager (maximise, focus) |
| Total Commander | 11.58.1 x64 portable (project file `tcmd115801x64_portable.7z`), evaluation copy | the host the plugin runs in |
| Plugin repo | `/home/claude/tcl-iostore` (Civ01/tcl-iostore, `main`) | |
| Fork | `/home/claude/retoc` (Civ01/retoc, **branch `tcl-iostore`**; `master` untouched) | crates `iostore` + `retoc` |
| Cargo override | `/home/claude/.cargo/config.toml` (`[patch]` → fork checkout) | build against the local fork |
| repak | `/home/claude/src/repak` (Civ01/repak, branch `oodle-search-paths`), CLI built | unpacks the reference `.pak`s |
| tcl-uepak | `/home/claude/src/tcl-uepak` (reference only) | origin of the Wine kit |
| Archives | `/home/claude/archives/` | the project files (samples, Oodle, TC) |
| Samples | `/home/claude/testdata/{vanilla,c58,g1r,ue50,shaders,same58}`; `/home/claude/samples` = symlinks (`IOSTORE_SAMPLES`) | tests |
| Oodle | `/home/claude/deps/{oo2core_9_win64.dll,liboo2corelinux64.so.9}` (`IOSTORE_OODLE`) | Oodle containers |
| N2 reference | `/home/claude/legacyref/{moadra58,shader58}/{game,legacy}` (`IOSTORE_LEGACY_REF`) | engine legacy cook vs Zen cook |
| Wine prefix | `/home/claude/wp` (`C:\tc\portable` = TC, `C:\tc\wincmd.ini`, `C:\game\Moadra\Content\Paks` = game copy, `C:\src`, `C:\out`) | TC runs |
| Screenshots | `/home/claude/scratch/*.png` | TC runs |

Nothing outside the two git repos survives a purge. The project files (claude.ai Project
"PackerPlugin for TotalCommander 11+") are the source for everything binary.

## 2. Rebuild after a purge

1. **Repos.** If `/home/claude/tcl-iostore` is missing, clone Civ01/tcl-iostore there (it's attached
   to the session; `git clone https://github.com/Civ01/tcl-iostore`).
2. **Project files → `/home/claude/archives/`.** Claude fetches them with the Projects tool
   (`project_read` on each blob saves it to a temporary file; copy it over, dropping the
   `project-file-<uuid>-` prefix): `IOStore_UEVanilla_test_containers_v3.7z`,
   `IOStore_UEVanilla58_test_containers_COMPRESSED.7z`, `IOStore_GameSpecific_test_containers_v1.7z`,
   `IOStore_GameSpecific_test_containers_UE50_v2.7z`, `IOStore_UEVanilla58_test_containers_SHADERBYTECODE_v2.7z`,
   `5.8_samples_full_same_asset.7z`, `oo2core_9_win64.dll`, `liboo2corelinux64.so.9`,
   `tcmd115801x64_portable.7z`. (Outside Claude: download them from the Project.)
3. **Run** `tools/env/setup.sh` (all steps, ~15 min; or by step:
   `apt wine rust repos samples tools legacyref tc`). It installs the packages and WineHQ 11.0,
   adds the Windows target, checks out the fork branch and writes the cargo override, extracts the
   samples, builds repak/retoc CLIs and `wkeys.exe`, builds the N2 reference, builds the plugin DLL
   and creates the Wine prefix with TC and the plugin installed.
4. **Check** (§6): `cargo test --release` with the variables of §4 → all pass;
   `tools/tc-wine/t start` → TC comes up past the trial screen.

## 3. Building

```sh
cd /home/claude/tcl-iostore
cargo test --release                                   # Linux, tests (§4)
cargo build --release --target x86_64-pc-windows-gnu   # → target/x86_64-pc-windows-gnu/release/uetoc.dll (~2.4 MB)
git checkout Cargo.lock                                # ALWAYS after building, see below
```
- **Cargo.lock.** The override in `/home/claude/.cargo/config.toml` (outside the repo, so it applies
  to builds under `/home/claude`) points `iostore`/`retoc` at the fork checkout and rewrites
  `Cargo.lock` with path entries on every build. CI builds with `--locked`, so a committed patched
  lock fails CI. Before committing: `git checkout Cargo.lock`; never `git commit -a` blindly.
- **After pushing new fork commits**, update the lock to them:
  `mv /home/claude/.cargo/config.toml{,.off}; cargo update -p iostore -p retoc; cargo check --locked;
  mv /home/claude/.cargo/config.toml{.off,}`, keep a copy of that `Cargo.lock`, and put it back
  before committing (later builds rewrite it again).
- **Formatting:** never `cargo fmt` the whole crate (the code isn't rustfmt-formatted; it once
  rewrote 2,700 lines). New files may be formatted.
- CI (GitHub Actions, `windows-latest`, MSVC, static CRT via `.cargo/config.toml` in the repo):
  `cargo test --locked`, release build, package artifact `uetoc-wcx64`. Watch with
  `gh run list -R Civ01/tcl-iostore -L 1`.
- The fork: `cd /home/claude/retoc && cargo test --release -p retoc` — 1 known failure,
  `test_zen_asset_identity_conversion` (its 5.7 case feeds 5.6 files; fails on upstream master too).

## 4. Tests

```sh
cd /home/claude/tcl-iostore
IOSTORE_SAMPLES=/home/claude/samples IOSTORE_OODLE=/home/claude/deps \
IOSTORE_LEGACY_REF=/home/claude/legacyref cargo test --release
git checkout -q Cargo.lock; rm -rf /tmp/uetoc-pack-tests /tmp/uetoc-test-*
```
- 52 tests, ~10 s. Without the variables the sample tests skip (that's what CI runs).
- `IOSTORE_SAMPLES`: a folder of sample sets; every `global.utoc` below it is a game (20 now).
  The SHADERBYTECODE set is **not** linked in: shader-only sets break the read tests. Folder names
  must keep their version tags (`ue5.6`, `5.8`, `g1r`, `ue50` …): the legacy round trip derives the
  engine version from the path.
- `IOSTORE_OODLE`: folder with `liboo2corelinux64.so.9` (Oodle samples, G1R).
- `IOSTORE_LEGACY_REF`: the N2 reference from `tools/env/make_legacyref.sh` — the engine's own
  legacy cook (from the SHADERBYTECODE sample's `.pak`s) next to its IoStore cook; expect
  "29 packages identical to the engine's cook".
- Optional, for specific checks: `VALIDATE_SELF=<global.utoc>` (ValidateOnReplace over a whole game),
  `RETOC_LEGACY_REF` (retoc CLI `to-legacy` output for byte comparison), `LEGACY_PICK`,
  `LEGACY_FILTER`, `IOSTORE_UNVERSIONED_56` (an unversioned 5.6 `.utoc`).
- Large real games, never uploaded anywhere: `tools/fetch_isle_server.sh` (The Isle server, ~1 GB,
  encrypted) and `tools/fetch_ark_server.sh` (ARK server, ~3.5 GB, one 3.5 GB chunk) via anonymous
  Steam (DepotDownloader built from source with .NET; "InitializeSteam failed" is transient).
- Clean up after test runs: `/tmp/uetoc-pack-tests`, `/tmp/uetoc-test-*` (disk space).
- Useful CLIs: `/home/claude/retoc/target/release/retoc` (`unpack-raw`, `to-legacy`, `to-zen`,
  `dump-test`; needs `liboo2corelinux64.so.9` **next to the binary**), `/home/claude/src/repak/target/release/repak`.
  Comparing a container the plugin changed with the original: the `.ucas` bytes differ (other
  zlib); compare the uncompressed chunks instead:
  `retoc unpack-raw a.utoc A; retoc unpack-raw b.utoc B` (each with its `global.utoc` next to it),
  then `cmp` the files in `A/chunks` and `B/chunks`.

## 5. Total Commander under Wine

Driver: `tools/tc-wine/t` (ported from tcl-uepak's kit). All Wine calls go through it.

```sh
T=/home/claude/tcl-iostore/tools/tc-wine/t
$T init       # once: new prefix, TC unpacked, wincmd.ini, game copy, plugin installed
$T install    # after every DLL build (copies uetoc.wcx64; keeps the installed uetoc.ini)
$T start      # Xvfb + openbox, TC, answers the trial screen, maximises to 1600x1000
$T paths      # left: "c:\src\*.*"  right: "c:\game\Moadra\Content\Paks\*.*"
$T k tab home down down down down ctrl+pgdn   # keys by virtual-key code (wkeys.exe)
$T dump       # dialogs and their controls, e.g. [TDLGZIP] "Pack files", buttons, checkboxes
$T shot NAME  # /home/claude/scratch/NAME.png (Claude looks at it with Read)
$T log 20     # plugin log (DebugLog=1 is set on first install)
$T restore    # copy the game containers back after packing tests
$T stop
```
- TC: `C:\tc\portable\TOTALCMD64.EXE /i=C:\tc\wincmd.ini /f=C:\tc\wcx_ftp.ini`. The ini
  (`tools/tc-wine/wincmd.ini`) registers the plugin for `ucas` and `utoc`
  (`ucas=223,C:\tc\portable\plugins\wcx\uetoc\uetoc.wcx64`; 223 = the plugin's `GetPackerCaps`),
  shows hidden files (the `$chunks`/`$legacy`/mount folders are Hidden) and opens the two panels.
- Plugin folder `C:\tc\portable\plugins\wcx\uetoc\`: `uetoc.wcx64`, `uetoc.ini`, `deps\oo2core_9_win64.dll`,
  `uetoc.log`.
- The game copy is the 5.8 Zlib sample (Moadra: `global`, `pakchunk2` = DebugInfo mod,
  `pakchunk11` = SML mod, each with its `.pak`).

Typical flows (verified 2026-12-22):
- **Open a container:** right panel, cursor on `pakchunk11-Windows.ucas`, `ctrl+pgdn` (or `enter`).
  `.utoc` opens as the info file (`<ContainerId>.txt`).
- **Extract:** select an item, `f5` → `[TDLGUNZIP] "Unpack files"` → `enter`.
- **Pack onto the open container:** focus the left panel, select, `f5` → `[TDLGZIP] "Pack files"` →
  `enter` → TC's own overwrite question `[TOverWriteForm]` when names exist → `alt+a` (Overwrite all).
  The plugin log then shows `N steps (… replace, … copy, … new)` and `-> OK`.
- **New container:** `alt+f5`, keep the `ucas:` prefix, edit only the name, `enter`; then the
  plugin's mount-point dialog.
- Check results with `$T log`, `$T dump` and the retoc chunk comparison (§4), not by byte-comparing
  `.ucas` files.

## 6. Smoke test after a rebuild (what was run on 2026-12-22)

1. `cargo test --release` with the three variables → `52 passed` (legacy reference: 29 identical).
2. `cargo build --release --target x86_64-pc-windows-gnu` → `uetoc.dll` 2,400,256 bytes.
3. `t init; t start` → trial screen answered, TC maximised, panel paths as above.
4. Open `pakchunk11-Windows.ucas` → `$chunks`, `$legacy`, `Moadra`; log: TOC v8, 55 items (49 files).
5. F5 `Moadra` out to `C:\src` → 16 files, log `hash: Match`.
6. F5 them back onto the open container → TC overwrite → `alt+a` → log `16 steps (16 replace …)`,
   `-> OK … rebuilt`; `retoc unpack-raw` of the result vs the original sample: 17 of 17 chunks
   identical. `t restore`.

## 7. Edge cases, issues and workarounds

**Wine**
- Use WineHQ 11.0, not Ubuntu's `wine` 9.0: its wineserver crashes (`free(): invalid pointer`) when
  `TMPDIR` is set. The driver unsets `TMPDIR` for every call anyway.
- A fresh prefix's `wineboot` blocks on the Wine Mono/Gecko installer dialog (nothing visible on
  Xvfb, `wineserver -w` never returns). Create prefixes with `WINEDLLOVERRIDES="mscoree,mshtml="`;
  TC needs neither. If stuck: kill `wineboot`/`wineserver -w`, `wineserver -k`, rerun `t init`.
- Wine's C: reports no `FILE_NAMED_STREAMS`, so the `:uetoc.source` stream (N7) is never written
  under Wine (correct behaviour). Real stream checks only on Windows (CI asserts it).
- Wine's dialog font draws ⚠ and → as boxes (fine on Windows).

**Driving TC**
- `xdotool` keystrokes can arrive garbled under Wine/Xvfb; use `t k` (`wkeys.exe`, SendInput with
  virtual-key codes from inside Wine). `xdotool` mouse clicks are reliable (`t click X Y`).
- The trial screen asks for a random button 1–3; a wrong one closes TC. `t start` reads the number
  with `wkeys dump` and presses it.
- Know which panel is active before `tab` (it toggles). After a pack TC keeps focus on the source
  panel. When unsure, click into the panel: left ≈ (400,500), right ≈ (1200,500) when maximised.
- Send one action, then check (`t dump`, `t paths`, `t log`) before the next; a long key chain that
  outruns a dialog lands in the wrong window (happened 2026-12-22: F5 copied `$chunks` out instead
  of packing).
- Command line when maximised: y ≈ 983; after typing, `esc` closes the autocomplete list before
  `enter`. `t cd PATH` types into it.
- Inside a container you can't `cd` into subpaths; open the container, then walk with
  `home`/`down`/`enter`.
- Alt+F5: keep the `ucas:` prefix when editing the target name (typing over it selects ZIP), and
  wait ~1 s before typing (early keys truncate the path).
- TC asks its own Overwrite question before calling `PackFiles` when names collide.
- After any failed `OpenArchive` TC adds "Error in packed file"; after a refusal (`E_EABORTED`) it
  adds "User abort!". Both are TC's, not the plugin's.
- TC caches the packer caps in `wincmd.ini` (`ucas=223,…`). If `GetPackerCaps` changes, update the
  number there (or reinstall the plugin in TC).
- Xvfb or openbox can die between sessions: `t x` (or `t start`) restarts them; TC must then be
  restarted and is re-maximised by `t start`.
- A killed TC leaves its Lister temp file; the next view asks to overwrite it.

**Samples and data**
- The 5.8 SHADERBYTECODE `.pak`s label their entries Zlib but store gzip streams; repak leaves
  them compressed. `make_legacyref.sh` decompresses them (43 files). (Open tcl-uepak follow-up.)
- Earlier runs had two more sets, `vanilla2` and `vanilla3` (35 games then, 20 now). They were most
  likely older copies (v1/v2) of the vanilla archive: the current v3 set alone covers every engine
  version 4.27–5.8, encrypted 4.27 and The Isle. No version or container type is missing; the
  uploads of 2026-12-22 contain no other sample sets (checked).
- G1R imports packages outside the sample: `$legacy` writes `/Engine/UnknownPackage` placeholders
  there, and the legacy round-trip test skips the import comparison for them.
- A container the plugin changed has a rebuilt container header chunk; compare its store entries,
  not its bytes (the tests do).

**Sandbox**
- Network: an allowlist via a proxy. Package registries, dl.winehq.org, GitHub (attached repos and
  anonymous clones of public ones) and Steam's CDN worked. Downloads in scripts must use those.
- A background command is stopped a few minutes after Claude's reply; run long steps in the
  foreground with a long timeout.
- Disk: ~1.4 GB of samples; test runs leave copies in `/tmp`; clean up (§4).
- The session's container can be replaced: everything under `/home/claude` except what's pushed
  is gone. Push work in progress before long pauses.
