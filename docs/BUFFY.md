# Project Buffy: runtime patches 001–009A

Project Buffy is a series of small, separately tested changes to the ScarlettPort runtime (`engine/`), aimed at low-spec NVIDIA laptops (tested on an RTX 4050 Laptop 6 GB, i7-12650H, 16 GB RAM). Each patch was built, unit-tested and archived on its own so it can be rolled back alone.

Every new switch is **off by default**. Nothing here changes the runtime's behaviour unless you turn it on, except where a patch fixes a defect (noted below).

## The patches

| Patch | Area (files under `engine/crates/scarlett-gpu/src/`) | What it does |
|---|---|---|
| 001, 002 | `pipeline.rs` | Pipeline creation and GPU command work |
| 003 | `pool.rs` | Texture allocation |
| 004A | `shadow.rs` | Cold-texture handling in the shadow copy of title memory |
| 005A | `host.rs` | Rendering-correctness fixes on the host submission path |
| 006A | `descriptor/host.rs` | Texture queue: when retries already fill a batch, return them without sorting fresh requests. Same selection order; covered by a differential test against the old selector |
| 006B | `indirect.rs` | Test corrections only (submission-reset and batched-budget tests). Upstream fixed the same tests in #425, so this tree keeps upstream's version |
| 007A | `descriptor/host.rs`, `draw.rs`, `host.rs` | Texture-queue fairness diagnostics, `SCARLETT_QUEUE_FAIRNESS=1`. Stats only |
| 008A | `host.rs`, `host/card_steps.rs` | Wait attribution in plain release builds, `SCARLETT_WAIT_BLAME=1` (always on with `--features diagnostics`). Stats only |
| 009A | `pipeline/library.rs`, `pipeline/host.rs` | **Correctness fix on NVIDIA:** pipelines with static samplers are kept out of the D3D12 pipeline library, because a pipeline loaded from it could sample through another pipeline's static samplers. `SCARLETT_LIBRARY_STATIC_SAMPLERS=1` puts them back in. Reproduced with a synthetic probe before the fix |

## Tools

- `engine/crates/scarlett-gpu/examples/static_sampler_probe.rs`: the synthetic probe for 009A. A 2×1 texture holding 0 and 255 sampled at u = 0.5 reads 0.5 through a linear sampler and 1.0 through a point one, so a wrong sampler shows at once. It uses no title data. `SCARLETT_PROBE_FRESH_FIRST` changes the order it creates pipelines in.
- `scripts/Measure-Buffy.ps1`: samples a process's working set, private memory and CPU (and whole-adapter NVIDIA counters when `nvidia-smi` is present) to CSV. It needs an explicit process id and stops if that process exits or is replaced.

  ```powershell
  .\scripts\Measure-Buffy.ps1 -TargetProcessId 1234 -OutputDirectory .\measure -DurationSeconds 120
  ```

## Research

`engine/buffy-research/nvidia-rt-audit/` is a read-only audit of the VIctory-NVIDIA-RT fork: which of its features ScarlettPort already has, which are worth porting, and which are excluded (vendor SDK binaries, network downloads, title-specific patches). Patch 009A is its first candidate. The figures it quotes are that fork's own claims.

## Testing

Last result, Patch 009A: **384 passed, 0 failed, 35 ignored** (382 from 008A plus two new library tests), and the isolated GPU copy-ordering test passed.

```powershell
cargo test --offline --locked --release -p scarlett-gpu -- --test-threads=1
```

Patch reports, build logs, archived binaries and benchmark logs from game runs stay local (`engine/buffy-releases/`, `engine/buffy-benchmarks/`, both in `.gitignore`). They hold builds and output from a title, which this repository does not publish.

## Credits

Project Buffy builds on the work credited in [`CREDITS.md`](../CREDITS.md). Patch 009A and the audit draw on:

- **VIctory-NVIDIA-RT** by Kemerd, from VIctory-NVIDIA by trustno1-coder (GPL-3.0-or-later): the static-sampler finding and its `pipeline/library.rs` approach. The ScarlettPort code was written fresh, in ScarlettPort's own names and switches, following [`engine/UPSTREAM.md`](../engine/UPSTREAM.md).
- **Belobug/VIctory-Belobug-AMD** (romainhedouin) (GPL-3.0): several reference-fork files the audit looked at are ports from it.
- **VIctory** by Marvisak and contributors, the common upstream (https://github.com/Marvisak/VIctory).

Licence: GPL-3.0-or-later, as the rest of `engine/`.
