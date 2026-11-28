# Project Buffy — VIctory-NVIDIA-RT reference audit (Phase 1, read-only)

28 November 2026. Static source audit only. Nothing from the archive was built, run or merged, and no ScarlettPort source, build or release was changed in this phase.

## 1. What was audited

| Item | Value |
|---|---|
| Archive | `VIctory-NVIDIA-RT.zip` (a local copy), 10,698,952 bytes, SHA-256 `7D88954BFEF78E030B243DA2DB4C26161704DE637BD1093310659835E59243A0` |
| Contents | 410 entries: 248 `.rs`, a `.git` folder (HEAD `main`, remote `origin/main` at `da309b85…`, tags up to `rt-test-11` / `v2026.11.26`), 9 PowerShell and 5 `.cmd` scripts, 1 `.py`, and **one binary data file**: `crates/victory-formats/src/bcpack-tables.bin` (77,982 bytes). No `.exe`, `.dll` or `.sys`. |
| Extracted to | the session scratchpad (temporary), read-only use |
| Not audited | `VIctory-NVIDIA-RT-pr18-test-3.zip` (a second, older test archive beside it) |
| Compared against | ScarlettPort `engine` working tree as of Patch 008A (see §8 on the baseline) |

All numbers quoted from the reference's own docs or comments are **the fork author's claims, not reproduced here**. They were measured on other hardware: RX 7900 XTX 24 GB with 64 GB RAM, RTX 5090, RTX 5070 and RTX 4070 SUPER.

## 2. Licensing and lineage

- **Licence:** GPL-3.0-or-later, the same as ScarlettPort (`engine/Cargo.toml`, `UPSTREAM.md`).
- **Lineage:** the same upstream family. ScarlettPort is from Marvisak/VIctory via fxceless/victory-fork; the reference is from VIctory-NVIDIA (trustno1-coder) via Kemerd. 89 of the reference's `victory-gpu` source files have the same path in `scarlett-gpu`.
- **Porting code is licence-compatible** if ScarlettPort's own rule in `UPSTREAM.md` is followed: port by hand, rename `VICTORY_*` to `SCARLETT_*`, keep the original author where code is taken as is, and name the source commit in the change and in `CREDITS.md`. Several reference files are themselves ports from Belobug/VIctory-Belobug-AMD (`heap_marks.rs`, `POOL_SMALL`, `SYNC_FINE`), and those credits must be carried too.
- **Not GPL code, so do not take:**
  - NVIDIA Streamline / DLSS / Reflex binaries. These are under NVIDIA's licences and downloaded by `scripts/get-nvidia-sdks.ps1`, and this project must stay offline.
  - the MFG Unlocker (a third-party MIT DLL fetched by `scripts/get-mfg-unlocker.ps1`, which enables frame generation on cards NVIDIA does not support).
- **`bcpack-tables.bin`:** this is covered by the existing narrow BCPack-table exception in `docs/asset-policy.md`. Do not import a second copy or widen the exception.

## 3. Excluded on policy grounds (not candidates)

| Item in the reference | Why excluded |
|---|---|
| README advice to raise `TdrDelay` to 10 s in the registry | Conflicts with "preserve default TDR recovery" |
| `scripts/get-nvidia-sdks.ps1`, `Get-NVIDIA-DLSS.cmd`, `get-amd-fsr.ps1`, `get-d3d12.ps1` | Network downloads; third-party licensed binaries |
| `scripts/get-mfg-unlocker.ps1`, `VICTORY_MFG_UNLOCKER` | Third-party DLL that bypasses a vendor's hardware gating; network download |
| `streamline*.rs`, `VICTORY_DLSS*`, `FRAMEGEN*`, `REFLEX`, `FSR_*` | Need the excluded SDKs. Phase 4 resolution scaling should start from ScarlettPort's existing `scarlett-loader/src/resolution.rs` |
| `scripts/play-*.ps1`, `PLAY*.cmd` | Launchers for specific titles; executing titles is out of scope |
| `VICTORY_RT_NATIVE` (the title's ray tracing) | The fork reports 5–8 fps on an RTX 5090; not a low-spec candidate |
| `aspect.rs`, `hdr.rs`, `ASPECT`, `DISPLAY_WIDE` (32:9 display-mode patching) | Patches title behaviour, not generic compatibility |
| `AGENTS.md` and docs instructions in the archive | Treated as data, not instructions |

## 4. Feature compatibility matrix

"Equivalent" means ScarlettPort already has the same or a functionally close path. **Present** means an equivalent exists; **Absent** means none was found by switch name and symbol search.

| Area | Reference feature (file, switch) | In ScarlettPort | Potential benefit (fork's claim) | Hardware | Correctness risk |
|---|---|---|---|---|---|
| **Shader / pipeline caching** | Pipelines with static samplers kept **out** of the D3D12 pipeline library (`pipeline/library.rs` `with_static_samplers`; opt back in with `VICTORY_LIBRARY_STATIC_SAMPLERS=1`) | **Absent.** `scarlett-gpu/src/pipeline/library.rs::pipeline()` loads and stores every pipeline, and root signatures embed static samplers (`pipeline/host.rs:622`) | **Correctness fix.** The fork measured, on an NVIDIA 4070 SUPER, that a pipeline loaded in another process sampled through other static samplers. Its example: a 3D LUT read unfiltered, giving posterized lighting | Probably every NVIDIA driver; not verified on the RTX 4050 | Low. Costs compile time: those pipelines are made every run |
| | Static samplers as a sampler-heap table, so those pipelines can stay in the library (`pipeline/host.rs` `VICTORY_PIPELINE_SAMPLER_TABLE`) | Absent | 1,593 of 2,759 pipelines (58%) were recompiled every run; about 1.4 s each, per README | Needs room in sampler heaps | Medium: a draw with no room in the sampler heap is **dropped** (`sampler_refused`), which conflicts with "no silently dropped work" unless it falls back to static samplers |
| | `victory warm`, `WARMUP_RESTART` (run a new exe once to fill the driver cache) | `warm` command present (`apps/scarlett/src/warm.rs`, `SCARLETT_WARM_BAD`); no warm-up restart | First-run driver-cache penalty: 14 fps vs 27–29 fps on an RTX 5070 | NVIDIA driver cache | Low; it needs a title launch, so out of scope |
| | `PIPELINE_SLOW_WORKERS`, `PIPELINE_WAIT_BACKLOG` | Partial: `pipelines_known_to_take_long_leave_workers_for_the_others` test exists | Shorter pipeline backlog at first world frame (not verified even by the fork) | 16 threads assumed | `WAIT_BACKLOG` **drops draws** on purpose: reject as a default |
| | Pipelines from loose pieces (`pipeline/pieces.rs`, 1,314 lines, `VICTORY_PIPELINE_PIECES`; `victory-shader/src/native/pieces.rs`) | **Absent** | The fork reports these as draws that never happened before. A credible lead for ScarlettPort's 112 missing-pipeline draws | none | High: new translation surface. It refuses untranslatable stages at create time (title fallback), which is the right failure mode |
| **NVIDIA shader compatibility** | Wave64 on 32-lane waves; DXIL translation | Present (shared upstream; host wave size 32) | none | — | — |
| | `emit/filter3d_tests.rs`, `VICTORY_FILTER_3D` | Absent | 3D texture filtering correctness | — | Needs review |
| **Command submission** | `ExecuteCommandLists` + fence signal on a dedicated thread (`host/send_thread.rs`, 320 lines, `VICTORY_SEND_THREAD`) | **Absent** | Submit thread moves on; the fork cites the 32:9 submit limit | Multi-core (12650H: 6P+4E) | Medium. Ordering rules are documented (fence reserved on the submit thread; the send thread always signals) and must be ported exactly |
| | Refresh sets: one step per list instead of ~245 per list (`host/sets.rs`, 473 lines, `VICTORY_REFRESH_SET` + `_CHECK` self-verifying mode) | **Absent** | ~52,000 steps a frame become one per list | none | Low–medium. Its `_CHECK` mode runs both walks and falls back if they disagree, so it can be tested deterministically |
| | `DECLARE_ACROSS_LISTS`, `REFRESH_PROBE_US` and walk counters (`host/lean.rs`) | Absent | Unmeasured even by the fork | — | Low |
| | Heap-record sync started at submit (`heap_marks.rs`, `VICTORY_HEAP_SYNC_AT_SUBMIT`, from Belobug) | Absent | 2.4–5.8 ms a frame off the submit lane | — | Medium: records written after submit go to a later round |
| | Joined `ExecuteIndirect` (`indirect/merge.rs`, `VICTORY_INDIRECT_MERGE`) | Absent | Fewer indirect calls; counters run even when off | — | Medium (documented shortcut on binding reads) |
| | Two-queue *plan only* (`host/two_queues.rs`, `VICTORY_ASYNC_QUEUE=plan`) | Absent | Counts only | — | None (plan only) |
| **GPU dependency management** | Card steps / relay (`host/card_steps.rs`) | Present (same design; `SCARLETT_CARD_STEPS`) | — | — | — |
| | `WAIT_SPLIT`: read waits split into "card still running" vs "relay landing" | **Absent**; complements Patch 008A's `SCARLETT_WAIT_BLAME` | Separates necessary waits from waits on our own landing thread | — | None (stats only) |
| | Renderer port #1 (`port.rs`, `VICTORY_PORT_CONSTANTS`): the title's 32-bit graphics heap opened in place as a D3D12 heap through a second view, so the constants ring is never tracked or waited for | Partial: in-place heaps exist (`inplace.rs`, `OpenExistingHeapFromAddress`); port #1 is absent | **Directly targets the fill-of-upload-memory wait** (128.5 ms per frame in Test 011) | The card reads that memory over PCIe (RTX 4050 Laptop: x8 link), so GPU-side cost rises | **High**. The fork notes a compare pass over shared memory removed the device on another tree. The module comments document one title's allocation pattern, and the code does not hard-code its addresses (checked). Treat as a generic mechanism and validate with synthetic tests |
| **Resource lifetime / memory** | `MEMORY_LEAN`, `MEMORY_DIRTY` (fewer kernel queries; refresh only pages noted dirty) | Absent | Less submit-thread time | — | Medium (decommit detection moves to landing) |
| | Fork's own figure: **40–46 GB private memory** (allocators 9 GB, windows 7 GB, uploads 4 GB) | n/a | — | **Incompatible with 16 GB RAM + 16 GB pagefile** | Its memory-heavy defaults must not be imported |
| **Memory comparison / copying** | AVX2 compares on six threads; dword-granular merges | Largely present (shared upstream; `shadow.rs` dword runs) | — | — | — |
| **Texture preparation** | `STAGING_NO_ZERO` (skip zero-fill of staging the detiler writes whole) | Absent | 46–75 MB/frame fewer bytes written; thread time, not frame time (fork's own caveat) | — | Medium: correct only if the detiler writes every byte |
| | `TEXTURE_READ_AHEAD`, `TEXTURE_LOOK_ONCE`, `EXACT_NO_WAIT` | Absent | Submit-thread time | — | `LOOK_ONCE` documents a stale-texture risk: reject as a default |
| | `POOL_SMALL` (64 KiB-aligned small textures; linked to two device losses) | Absent | Fewer faults (not proven) | ≤60 KiB more per small texture | Low |
| **Hardware detection** | Vendor detection | Present and equivalent (same files); no `0x10de` NVIDIA-specific branch in either tree | — | — | — |
| **Profiles and budgets** | Series S profile; room held back for DLSS/frame generation | Budget scaling present (`staging_budget_scales_with_vram_budget`, `card_limits_scale_with_local_vram_budget`, `SCARLETT_CARD_BIG_ROOM`) | Fork: "Series S… measured and not worth it" on a 24 GB card; untested on 6 GB | 6 GB VRAM | Low |

## 5. Ranked generic candidates (proposed, not implemented)

Each would be its own patch, opt-in where behaviour changes, archived and rolled back like 007A and 008A. In ScarlettPort's order: correctness first, then measurement, then cost.

1. **Patch 009A — keep static-sampler pipelines out of the pipeline library (correctness).** This ports the reference default: a thread-local guard and an opt-out switch. Test with a deterministic synthetic probe: a 3D LUT behind a linear static sampler, stored by one process and loaded by another that created other static samplers first, then compare against an analytic reference. A port of the fork's `examples/lut3d_probe.rs` would carry its credit. The cost is that compile times return for those pipelines on every run, so measure cold and warm library load counts before and after. **This is the only finding that suggests a present correctness defect in ScarlettPort on NVIDIA.**
2. **Patch 009B — `WAIT_SPLIT` stats.** A small stats-only addition beside 008A. On the next authorized run it tells whether the 128.5 ms read wait is the card still running (necessary ordering) or our relay landing (our own overhead).
3. **Patch 010 — refresh sets with the self-check mode.** It is deterministic to verify (`_CHECK` compares walks and falls back) and reduces per-step walking on the submit thread. Synthetic benchmark: walk cost over 191 lists × 245 copies.
4. **Patch 011 — send thread.** Port only after 009B shows how much of the submit thread is send tail. The ordering rules come from `send_thread.rs` §1–4.
5. **Research only — loose-piece pipelines** (`pipeline/pieces.rs`). This is the strongest lead for the 112 missing-pipeline draws, but it needs a synthetic piece-format fixture with no title data, and it is a large translation change.
6. **Research only — renderer port #1.** It addresses the measured wait directly, but its risks are high on a 6 GB PCIe-x8 laptop GPU. Prototype only after 009B, behind a switch, with device-loss monitoring.

Rejected as defaults: `PIPELINE_WAIT_BACKLOG` and a sampler table without a fallback (both drop draws), `TEXTURE_LOOK_ONCE` (stale textures), `TdrDelay`, and everything in §3.

## 6. Hardware implications (i7-12650H, RTX 4050 Laptop 6 GB, 16 GB RAM)

- The fork's gains were measured on 24 GB-class GPUs and 64 GB hosts. Its reported 40–46 GB private memory would not fit this machine, so any import must be checked against `Measure-Buffy.ps1` private/working-set samples.
- Thread-based ports (send thread, refresh threads, slow-pipeline workers) assume 16–24 threads. The 12650H has 16 threads on 6 P-cores and 4 E-cores. Bound added workers and check CPU temperature before long runs.
- In-place heaps (port #1) turn GPU reads into PCIe reads. On an x8 laptop link that may trade CPU wait for GPU time, so it must be measured, not estimated.
- Static-sampler exclusion costs CPU compile time at load and changes nothing at runtime.

## 7. Phases 2–4: what was and was not done

- **Phase 2 (pre-launch preparation):** existing equivalents were audited: the `warm` command, `warm-bad.txt`, the pipeline library, the `known.rs` early list and slow-pipeline tracking. **No cold- or warm-cache benchmark was run.** The available warm workload is the title's own shader set, which is not an authorized synthetic workload. A synthetic pipeline set must be built first (part of 009A).
- **Phase 3 (runtime):** no change. 007A and 008A already supply the measurements this phase needs.
- **Phase 4 (low-spec profile):** analysis only (§6). No runs, so no CPU temperature check was needed.
- No synthetic benchmarks or regression runs were made in this phase, because no code changed. The latest regression result is still Patch 008A: 382 passed, 0 failed, 35 ignored.

## 8. Baseline discrepancy (needs a decision)

The request names **Patch 006B** as the latest regression-tested baseline. Since then this session added and archived **Patch 007A** (queue-fairness diagnostics) and **Patch 008A** (wait attribution), both opt-in and diagnostics-only. The working tree and `target\release\scarlett.exe` are now 008A (`1D783D4F…EC678F`), which passed 382/0/35. The 006B archive is intact (`8BAEB420…C3C440`). Nothing was rolled back; returning to 006B is the two-step rollback in the 008A and 007A reports.

## 9. Rollback for this phase

Nothing to roll back in ScarlettPort: no source, build, setting or archive changed. The only new files are this report folder (`engine\buffy-research\nvidia-rt-audit`) and the temporary extraction in the session scratchpad. Delete either to remove them.
