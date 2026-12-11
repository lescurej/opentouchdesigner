# TouchDesigner import (`.toe` / `.tox`)

OpenTouchDesigner stores projects as `.otd`. It can decode a TouchDesigner
`.toe` or `.tox`, report which operator types this build does not implement,
and import the network it does understand into the current component.

Unknown operator types become missing placeholders (`otd-core` `missing`),
so the rest of the network still wires. Adding the operator to the registry
and importing the same file again replaces that placeholder.

## Decode path

Same container idea as [WebToe](https://webtoe.openaudiovisual.com/docs/toe-format/).
OTD contains no Derivative code.

1. **Native decode** — TEA + zlib in `crates/otd-td` (`container.rs`, `tea.rs`).
2. **`toeexpand`** — if native decode fails or fails the sanity check. Needs a
   TouchDesigner install. On macOS:
   `TouchDesigner.app/Contents/MacOS/toeexpand`.
3. **Message** — if both fail, the editor dialog and the CLI print what to do
   next (install TD, or use WebToe).

## What the import writes

`graph_import` builds the tree. For each node it:

- creates the operator under the right parent, or a missing placeholder
- connects wires parsed from the `.n` descriptor
- applies custom COMP parameters from `.cparm`
- applies mapped parameters from `.parm` (`parm_import`): constants, and
  expressions when the TouchDesigner mode is 17 or 49 (`ParamMode::Expression`)
- copies DAT text sidecars into the `text` parameter
- points a `file` parameter at a `.data` sidecar when that parameter exists
- applies a geometry transform from `.gnode` when that file exists

Parameter names are mapped per operator. A TD parameter with no OTD key is
skipped. Expression modes other than 17 and 49 are not stored as expressions.
Python in those expressions is stored and recompiled; it still has to be
something `otd-py` can run.

## CLI

```bash
otd td report path/to/file.tox
```

Prints the decode source, node counts, and TD types that are not in this
build (`FAMILY:typename`, for example `TOP:geotext`).

## Editor

Drop a `.toe` or `.tox` on the window. The dialog lists the parity report.
**Import network** runs the import above into the current component.

Opening a TD file from Finder (`open -a OpenTouchDesigner file.tox`) shows the
same report.

## Status

| Step | Status |
|------|--------|
| Expand the container (native, then toeexpand) | Done |
| Parity report against `OpRegistry` | Done |
| Nodes, parents, and wires | Done |
| Mapped constant parameters | Done |
| Expressions in TD modes 17 and 49 | Done |
| Custom COMP parameters (`.cparm`) | Done |
| DAT text and `.data` file sidecars | Done |
| Geometry transforms (`.gnode`) | Done |
| Unknown operators kept as placeholders | Done |
| Every TD parameter and every expression mode | Not covered |
| Chunk recovery for a huge `.toe` without toeexpand | Not done |

## Tests

`cargo test -p otd-td` covers decode, parameter mapping, and graph import.
An optional check reads `/tmp/protomarquee.tox` when that file is present and
`toeexpand` has been run once, and compares the native file count to the
`toeexpand` output.
