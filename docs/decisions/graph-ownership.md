# Graph ownership

The editor and the cook do not share one `Graph` value. The UI thread owns the
graph it edits. `ProjectRuntime` owns the graph it cooks. A frame copies one
into the other.

A `Graph` holds its nodes behind `Arc`. A copy shares every node. A write
copies the one node it touches (`Arc::make_mut` in
`otd-core/src/graph/model.rs`). A copy of a graph nobody edited allocates no
node.

## What runs

`UiEngine` (`otd-app/src/engine_ui.rs`) holds `ProjectRuntime` behind a mutex.

**Window visible.** The UI thread cooks every frame, playing or paused.
`OtdApp::cook_frame` calls `UiEngine::cook_frame`, which copies the editor
graph into the runtime, ticks one frame, and copies the runtime graph and time
back. Undo and selection stay on the editor copy. Parameter edits made by
scripts during the tick come back with that copy.

**Window minimized while playing.** The UI thread stops cooking.
`BackgroundEngine` (`otd-app/src/app/minimized_cook.rs`) starts the `otd-cook`
thread the first time this happens and hands it the cook. The thread runs
`background_cook_loop` (`otd-engine/src/background_cook.rs`) on the same
`ProjectRuntime` and keeps the runtime graph between ticks. On each of its own
frames the UI thread publishes a `CookHint` (time, roots, playback, input)
and runs `GraphSync::sync`. If the editor graph changed since the last sync,
it replaces the runtime graph. Otherwise, if the cook changed the runtime
graph, that replaces the editor graph. When the window comes back the two are
synced once more, the thread sleeps, and the UI thread cooks again.

**Audio worker.** Operators that feed an audio sink run on the `otd-audio`
worker thread, not in the frame cook. The worker reads its own `Arc<Graph>`,
published by `FrameShare::sync_graph` (`otd-chop/src/rt/frame_share.rs`) from
the runtime graph when `Graph::content_signature()` changes. The frame cook
skips those operators and reads their output from the worker's taps, so each
has one state.

**Headless.** `otd-cli` has no second copy. It cooks the `ProjectRuntime`
graph directly.

Thumbnails are not part of these copies. The UI thread blits them in
`otd-app/src/app/cook/thumbs.rs` after it locks the runtime.

## Content signature

`Graph::content_signature()` hashes every node id with its revision and its
name. It changes when a node is created, removed, renamed, wired, or mutated
through anything that bumps a revision (`set_param`, `set_expression`,
`node_mut`). It does not change for other `node_mut_quiet` writes, such as
canvas position and size. The revision is the same signal the cook engine uses
to decide a node is dirty. A rename does not bump it, so the name is hashed
separately.

A patch that only plays, with animated expressions, keeps the same signature
from frame to frame.

## What was rejected

A persistent immutable graph (structural sharing on every edit) was compared
with an engine-owned graph and a command inbox. The immutable graph would
rewrite `otd-core::Graph`. The command inbox would move every editor edit onto
the engine copy.

Neither is what ships whole. Edits stay on the editor graph and the cook sees
a copy. Sharing stops at the node: an edit copies one node, not a path through
a persistent structure.

An `EngineClient` that owned the only cook thread and a `SharedGraph` wrapper
were started and then removed. Nothing read either one.

## Cost that remains

A graph copy still walks the node map: one reference-count increment per
node. Measured on 1001 nodes in the dev profile, the editor-to-runtime round
trip went from 6993 µs to 5.7 µs.

A node that is written is copied whole, parameters included, the first time
it is written after a copy. A script that writes one parameter every frame
costs one node copy per frame for each graph that holds the old version: the
editor's, and the audio worker's while a sink is live.

While the window is minimized the editor wins. If the editor graph and the
runtime graph both changed between two syncs, what the cook wrote in that
interval is dropped.
