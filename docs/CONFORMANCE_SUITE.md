# ORPHEUS Behavioral Conformance Suite

A pure-Rust, black-box, wire-level behavioral conformance suite (`[[test]] name = "conformance"`) organized into **two tiers** so contributors without a game client and GitHub Actions CI can enforce real gameplay regressions while local engineers run full `104319` live-client checks.

## Two-Tier Architecture

| Tier | Execution | Dependencies | What It Covers |
| --- | --- | --- | --- |
| **Tier 1: Headless CI** | Default (`cargo test --locked --test conformance`) | None (pure Rust + JSON fixtures) | L1/L2 wire & physics roundtrips, V2 32-hero slot coverage & pairwise covering arrays, offline replay of pure-data Golden Traces (`golden_trace_offline_client_prediction_regression`). |
| **Tier 2: Local Live L3** | Opt-in (`-- --ignored --nocapture`) | Local `runtime-104319`, `target/playtest/orpheus.exe`, retail `Overwatch.exe` (`104319`) | Real client prediction alignment, dual-player victim displacement, UI/camera usability, barriers/absorbs, CC/cleanse/sustain, and optional Golden Trace export. |

GitHub Actions CI always runs `cargo test --locked --workspace --all-targets --no-run` on both default and `inspector,lua-mods` lanes so `#[ignore]` live tests never bitrot.

## 4-Channel Wire Observability

Every live probe connects exclusively via the encrypted retail `104319` Lobby TCP + Game UDP wire protocols and records four channels:

1. **Combat & Physics**: `25000` (`DamageReceived`), `25001` (`Hit` with `critical`/`killed`), `25002`/`25003` (`HealConfirm`/`HealEvent`), `25004` (`Death`), `25005` (`Elimination`), movement pose & `IN_AIR`/ground flags, and component `51` HP/armor/shield pools.
2. **Entities & Lifecycle**: `OP_CREATE`, `OP_UPDATE`, `OP_DESTROY`, definition GUIDs, transforms, component `44` possessed body swaps, and projectile launch/release events.
3. **Animations & StateScript**: Per-entity StateScript chunks (weapon fire, reload, emotes, sprays, ability states).
4. **Voices**: `27500` (`Voice`) cues with speaker/listener/anchor, stimulus, and line GUIDs.

## Directory Layout & Public Harness

Legacy `batch1`/`batch2`/`batch3` naming and the deprecated 3-way (`PythonZxym`/`MemcpyRust`) runners have been removed. Suites are grouped by hero/mechanic:

- `rust/tests/conformance/live_harness.rs` — Reusable public API for live tests: `LiveSoloSession`, `LiveDuelSession`, `LiveProbeResult`, case filtering (`case_enabled`, `has_case_filter`), and Golden Trace helpers (`GoldenClientTrace`, `export_golden_trace`, `load_golden_trace`, `load_all_golden_traces`, `replay_golden_trace`).
- `rust/tests/conformance/suites/ui_and_mobility.rs` — Hero select UI, Practice Range target swap/bot audio, Doomfist Slam/Punch, Reinhardt Charge/Pin/Steer, Junkrat Frag/Mine/Trap/Tire (`run_live_ui_and_mobility_suite`).
- `rust/tests/conformance/suites/barriers_and_absorbs.rs` — Barriers (Reinhardt, Orisa, Sigma, Winston, Brigitte, Symmetra), Mei Ice Wall, Defense Matrix, Deflect, Kinetic Grasp, Zarya bubbles (`run_live_barriers_and_absorbs_suite`).
- `rust/tests/conformance/suites/cc_cleanse_and_sustain.rs` — Hook, Shield Bash, Flashbang, Sleep Dart, Mei Cryo-Freeze/Blizzard, Sombra Translocator/Hack, Moira Fade, Reaper Wraith, Tracer Recall (`run_live_cc_cleanse_and_sustain_suite`).
- `fixtures/conformance/golden_traces/` — Pure-data Golden Trace JSON fixtures (input timelines + client prediction samples, zero copyrighted assets). See [GOLDEN_TRACE.md](GOLDEN_TRACE.md).
- `fixtures/conformance/v2/` — Declarative V2 hero/slot cases and generated catalog.

## Skill-Fix Acceptance Criteria

1. Do **not** loosen any existing assertion or error threshold (`mean`, `max`, `matched >= N`, `srv_xz`).
2. Add or update unit/protocol tests (L1/L2) plus a live probe in the matching module under `rust/tests/conformance/suites/`.
3. Export a pure-data Golden Trace from the passing live run when client prediction is involved, and wire it into `fixtures/conformance/golden_traces/`.
4. Keep every non-test `.rs` file strictly under `1,500` lines and keep zero `.py` files in the repo (`cargo test --locked --test code_quality_gates`).
5. Separate headless CI results from local live-client L3 acceptance in the PR description.

## Running

Headless CI suite (runs as part of `cargo test --locked --workspace`):

```powershell
cargo test --locked --test conformance
```

Compile-check all tests including `#[ignore]` live suites:

```powershell
cargo test --locked --workspace --all-targets --no-run
```

Targeted live-client run (filters by case ID substring):

```powershell
$env:ORPHEUS_CONFORMANCE_ONLY = "B1-DF-SLAM-GND-01"
cargo test --locked --test conformance live_suite_ui_and_mobility -- --ignored --nocapture
```

Exporting a pure-data Golden Trace during a live run:

```powershell
$env:ORPHEUS_EXPORT_GOLDEN_TRACE_DIR = "fixtures/conformance/golden_traces"
cargo test --locked --test conformance live_suite_ui_and_mobility -- --ignored --nocapture
```
