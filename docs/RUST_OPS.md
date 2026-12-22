# Adding operators in Rust

1. Pick the family crate (`otd-gpu`, `otd-chop`, `otd-sop`, `otd-dat`, …).
2. Add a folder `crates/<family>/src/ops/<slug>/` (slug = snake_case without the family suffix, e.g. `lfo`, `movie_in`, `constant`, `dmxout`).
3. That folder owns everything used only by this operator. `mod.rs` exports:
   - `pub const TYPE_NAME: &str` (or the family-specific name constant)
   - `pub(crate) fn params() -> IndexMap<String, Param>` (or `pack` for TOPs)
   - `pub(crate) fn cook(...)` (CHOP/DAT/SOP), or the operator shader for TOPs
   - `pub fn spec() -> <Family>Spec` using helpers from `ops/mod.rs` (`spec`, `spec_animated`, …)
4. `build.rs` scans `src/ops/*/mod.rs` (skips `shared`) and emits `OUT_DIR/registry_generated.rs`. `folder_specs()` is the operator table.
5. Run `cargo test -p <family-crate>` and `cargo test -p otd-engine` (including `registry_consistency` / docs tests).

Path-ref parameters use `Param::as_path_ref()`. Script parameters use `Param::as_script()`.

Generated operator docs: `otd-engine` `docs` tests and `operator_page()`.

Cross-family movie timecode (TOP `timecodeop` from CHOP channels) lives in `otd-core::movie_timecode_frame_index` so `otd-gpu` does not depend on `otd-chop`.

## The folder is the operator

`spec()` registers the node. It is not the node. Parameters, cook, algorithm, shader, protocol encode/decode, and the policy for opening or reading a device all live in `ops/<slug>/` when only that operator calls them.

Leave outside the folder only what several operators call, or what the engine owns for every node: graph dispatch, the shared GPU pass, `shaders/common.wgsl`, and the `Io` maps the cook context holds. `ops/shared` is for code shared inside the family. A function only one operator calls does not belong in `io/`, `engine/`, or the crate root.

CHOP device sockets and threads still sit on `Io`, because that state outlives one cook. The cook that fills them does not. See [CHOP_IO.md](CHOP_IO.md).
