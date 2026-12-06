# S3 — App catalog: findings

Throwaway crate (`windows-rs` 0.101, `png`, `roxmltree`, `serde_json`). Run:

```powershell
cargo build --release
.\target\release\spike-catalog scan --out out [--threads 4] [--no-icons] [--bench]
.\target\release\spike-catalog props "Google Chrome"   # dump every shell property of an AppsFolder item
```

Output: `catalog.json` (recommended strategy A, with icons), `icons/<name>-<hash>-{32,64}.png`,
`dropped.json` (filtered entries + reason), `catalog-startmenu.json` (strategy B), `compare.json` (diff).
Measured on this PC (Windows 11 26300, 3 runs, release build, machine not idle).

## Recommendation

**Use `shell:AppsFolder` (strategy A) as the single source of truth for the catalog.**

| | A: `shell:AppsFolder` | B: Start Menu `.lnk` + `PackageManager` |
|---|---|---|
| Apps after filter/dedupe | 194 (214 raw) | 192 (218 raw) |
| Matches Start "All apps" | exactly (it is what Start renders) | approximation |
| Win32 + Store in one pass | yes | two code paths (`IShellLink` + WinRT) |
| Launch handle | `shell:AppsFolder\<parsing name>` works for every item | per-kind logic |
| Scan time (cold / warm) | **~350 / ~310 ms** | ~740–1180 / ~730–780 ms (lnk ~180 ms + packages ~560 ms) |
| Misses | nothing | `.url` shortcuts (Steam games), `::{CLSID}` lnk (File Explorer, Control Panel, Run: `GetPath` is empty), MSI-advertised links |
| Extras it wrongly keeps | none | multiple lnk to the same AUMID (e.g. "Project Server Accounts", "Autodesk Access User Interface") that Start collapses |
| Peak memory (scan only) | ~25 MiB | ~30 MiB |

B differs from A by only 8 entries of 194 (5 only in A: File Explorer, Control Panel, Run and 2 Steam
games; 3 only in B: lnk variants Start hides). Nothing was found in B that a user would expect and A lacks.
"Cold" here means first scan in a fresh process (OS caches warm); a true after-reboot cold scan was not measured.

### What AppsFolder gives per item (`IShellItem2`, no extra lookups)
- Name: `SIGDN_NORMALDISPLAY`. Stable launch/id handle: `SIGDN_PARENTRELATIVEPARSING` (AUMID for Store, explicit
  AUMID, `{KnownFolderGUID}\relative\path.exe`, an absolute path, or a URL).
- `System.AppUserModel.ID` (AUMID), `System.Link.TargetParsingPath` (exe), `System.Link.Arguments`.
- Store only: `System.AppUserModel.PackageInstallPath` (pid 15), `PackageFullName` (pid 21),
  `PackageFamilyName` (pid 17). windows-rs does not export these three keys; the fmtid is
  `9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3`.
- Kind detection: AUMID contains `!` (or a package full name) means Store, otherwise Win32.
- Quirks to handle: some Win32 targets are not files (`::{CLSID}` shell objects, `steam://...` URLs,
  `http(s)://` links); `Link.Arguments` is sometimes empty even if the lnk has args (Discord), so launch through
  the shell path, and use exe+args only for window matching (S1).
- Names are already disambiguated by the shell ("Visual Studio (2)").
- Win32 install location is not exposed; the catalog uses the exe's parent directory.

### Filtering (model.rs, `reject_reason`)
20 of 214 entries dropped on this PC: uninstallers (`Uninstall Node.js` via msiexec, `unins*.exe`), `.url/.chm/.html/.txt`
targets, `http(s)` links, and names such as "Release Notes", "Documentation", "Module Docs", "Report a Problem".
Store apps are never filtered (Get Help, Feedback Hub are legitimate Start entries). Review `dropped.json`: no
false positives on this PC. The name heuristics are English-only plus "desinstalar"; a user-editable
"hidden apps" list is needed anyway. Dedupe key: `store:<aumid>` or `win32:<exe>?<args>` (args are needed to tell
apart AutoCAD, Git Bash/CMD, VS developer prompts that share one exe).

## Icons (32 and 64 px PNG, straight RGBA)

- **Win32 and non-packaged**: `IShellItemImageFactory::GetImage(size, SIIGBF_ICONONLY)` on the AppsFolder item.
  It picks the best frame and returns exactly the Start menu icon. Requested 32 and 64 separately (the shell chooses
  native frames, which looked crisper than downscaling one 256 px image). All 194 apps got both sizes.
- **Store**: the shell icon is fine but may carry the manifest `BackgroundColor` plate. For the clean, transparent icon
  read the package's `AppxManifest.xml`, take `Square44x44Logo` of the matching `Application Id`, and pick the best
  `*.targetsize-N_altform-unplated.png` (smallest N >= wanted, else largest), then resample. 41 of 46 Store apps
  have unplated assets and use them. The other 5 (AMD Software, Copilot, Oh My Posh, Photos, Smart Noise
  Cancellation) fall back to the shell icon, which looked right for all of them (their art is full-bleed).
  Plain `scale-N`/`targetsize-N` (plated-form) assets are deliberately not used: they are often white glyphs meant
  for a coloured plate and would be invisible on light themes.
- **Alpha**: the shell HBITMAP (`GetDIBits`, 32 bpp, top-down) is **straight (non-premultiplied)** alpha:
  35k semi-transparent pixels had a colour channel greater than alpha, which is impossible in premultiplied data.
  Checked on white and black backgrounds, no halos. Legacy icons with an all-zero alpha channel are treated as opaque
  (none occurred here). Store PNGs are decoded straight and resampled in premultiplied space (triangle filter,
  area-averaging on downscale), then written straight.
- The `SPIKE_PREMULT=1` env var forces the premultiplied path, for comparison only.
- Not covered: dark-theme specific icons (`altform-lightunplated` is ignored), high-contrast variants.

## Timings

| Stage | Result |
|---|---|
| AppsFolder scan, cold / warm | 346-358 ms / 301-323 ms |
| Start Menu lnk scan | ~175-195 ms (175 lnk files, 3 unresolved) |
| PackageManager scan | ~550-600 ms (the cost is `GetAppListEntriesAsync` per package) |
| Icons for 194 apps x 2 sizes, 4 threads, fresh process | 1.3-1.4 s (6.7-7.4 ms/app) |
| Icons, 1 thread, fresh process | ~3.2 s (16 ms/app) |
| Icons, in-process second pass (`--bench`) | 1 thread 1.66 s, 2: 0.95 s, 4: 0.55 s, 8: 0.38 s |
| Icons, very first run on this PC | 2.6 s with 4 threads (shell icon cache cold) |
| Peak working set | scan only 25-30 MiB; with icons **~106 MiB** (current ~77 MiB after) |
| Output size | `catalog.json` ~130 KB, icons 388 PNGs, 2.0 MB |

Icon extraction is the expensive and memory-hungry stage; the catalog scan is cheap. The extra ~75 MiB after
extraction comes with the shell/icon pipeline (shell DLLs, icon handlers, decode buffers) and was not isolated further.
Threads scale well (each worker is its own STA with COM initialised).

## Recommended approach for the real `core` crate

1. **Source**: enumerate `FOLDERID_AppsFolder` through `IEnumShellItems`, read the properties above, classify
   Win32/Store, filter, dedupe. Keep `shell_path` as the universal launch handle (`ShellExecute`/`explorer
   shell:AppsFolder\...`, verified here for a Store app and a Win32 app) and keep exe/args/AUMID/install path as
   metadata for window matching and display. Do not parse `.lnk` or manifests to build the list.
2. **Threading**: one dedicated STA thread for the scan; icon workers each in their own STA. Never touch it from
   the UI thread.
3. **Icons**: Store, unplated asset first; otherwise shell. Cap at 4 workers.
   Run indexing/icon work in a **short-lived helper process** (or at least a scoped thread pool) so the ~75-100 MiB
   of shell state does not stay resident in the always-running app. This matters for the idle-memory budget.
4. **Cache**: persist `catalog.json` + `icons/` in `%LOCALAPPDATA%\Zuno`. On start, load the cache immediately
   (no scan on the UI path), then reconcile in the background (~0.35 s scan) by `id`. Re-extract an icon only
   when the fingerprint changes: Win32 = exe path + size + mtime, Store = `PackageFullName` (contains the
   version). Remove icons of vanished ids. Store a schema version so format changes trigger a rebuild.
5. **Freshness without polling** (not implemented here, to be validated in M2):
   - Win32: `ReadDirectoryChangesW` (or `notify` crate) on the two Start Menu `Programs` roots, recursive,
     debounced ~500-1000 ms because installers write many files; on event, run the reconcile scan. Alternative or
     complement: `SHChangeNotifyRegister` on the AppsFolder PIDL (`SHCNE_CREATE/DELETE/UPDATEITEM`), which is the
     same signal Start uses; needs a message-only window.
   - Store: `Windows.ApplicationModel.PackageCatalog.OpenForCurrentUser()` events (`PackageInstalling`,
     `PackageUpdating`, `PackageUninstalling`, `PackageStatusChanged`); fall back to the directory watch if it does
     not fire for an unpackaged process.
   - Safety net: one reconcile on app start and when the main window is shown after a long hidden period; no timers.
6. **Known gaps to schedule**: user "hide app" list and optional name filters per locale; portable apps not in Start
   (out of scope: only apps in the Start list are catalogued); `shell:AppsFolder` ordering/grouping into Start folders is
   not exposed (flat list only); dark/light icon variants.
