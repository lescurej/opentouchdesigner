# CHOP device I/O operators

MIDI, OSC, DMX, and audio-device CHOPs keep a socket or a thread across cooks. That state lives on `Io` (`crates/otd-chop/src/io/mod.rs`), which the cook context owns. The operator does not.

## What goes where

| Piece | Location |
|-------|----------|
| `TYPE_NAME`, `spec()`, `params`, `cook` | `ops/<slug>/` |
| Protocol and device policy used only by this node | `ops/<slug>/` |
| Sockets, threads, buffers that outlive a cook | `Io` in `io/mod.rs` |

`ops/<slug>/mod.rs` is not a stub that points at `crate::io`. The cook in the operator folder is what opens, reads, and writes the `Io` entry for that node.

Code that several device operators call stays shared (`dmx` packet layout, `wav`, the audio-sink pass-through). Code that only one operator calls stays in that operator's folder.

## Adding a device CHOP

1. Add `ops/<slug>/` with `TYPE_NAME`, `params`, `cook`, and `spec()` (`spec_animated` when it must cook every frame).
2. Keep the long-lived socket or thread in an `Io` field. The cook in the operator folder inserts, updates, and removes it.
3. Run `cargo test -p otd-chop`.
