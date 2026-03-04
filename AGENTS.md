Rust library for decoding and encoding Diablo II DCC (sprite) and COF (composite object) binary file formats. Zero runtime dependencies, edition 2024.

## Build and test

```sh
cargo build --release        # zero warnings policy -- release build must be clean
cargo clippy -- -W clippy::all
cargo test --lib             # unit tests (no external data needed)

# integration tests require real D2 asset files:
DCC_TEST_DIR=/path/to/d2/chars cargo test --test roundtrip -- --ignored
```

## Architecture

| Module | Purpose |
|---|---|
| `src/lib.rs` | Re-exports public API (`DccFile`, `CofFile`, errors) |
| `src/bitstream.rs` | `BitReader` (fallible) / `BitWriter`, LSB-first bit ordering. `pub(crate)` only. |
| `src/error.rs` | `DccError` and `CofError` with typed variants |
| `src/dcc/mod.rs` | `DccFile`, `DccDirection`, `DccFrame`, `DccBuilder` types |
| `src/dcc/decode.rs` | DCC decoder (two-stage: pixel buffer entries, then frame construction) |
| `src/dcc/encode.rs` | DCC encoder (single-pass, merges stages to handle overlapping cells) |
| `src/dcc/cells.rs` | `CellGrid` computation for direction and frame cell grids (4x4 cells) |
| `src/cof/mod.rs` | `CofFile`, `CofLayer`, `Component` types |
| `src/cof/decode.rs` | COF decoder |
| `src/cof/encode.rs` | COF encoder (validates internal consistency) |
| `tests/roundtrip.rs` | Integration tests requiring `DCC_TEST_DIR` env var |

## Key technical details

- BitReader uses LSB-first bit ordering within each byte. `fork()` creates sub-streams at bit-level offsets, not byte-level.
- DCC directions use 5 sub-streams (equal cells, pixel mask, encoding type, raw pixel codes, pixel code displacements) forked from a single bitstream at bit-level boundaries.
- Frame cells can overlap direction cells when frame offsets differ. The encoder detects "equal" cells by checking what the decoder would produce from `dir_pixels` copy, not by comparing actual frame pixel data. Getting this wrong breaks roundtrip fidelity.
- DCC decoding is two-stage: Stage 1 builds pixel buffer entries cell-by-cell, Stage 2 constructs frames. The encoder merges both stages into a single pass.
- `CRAZY_BIT_TABLE` maps 4-bit indices to actual bit widths for variable-width header fields.
- Allocation capped at 256MB, displacement loops capped at 256 iterations, all arithmetic is checked.
- COF `unknown_header` is exactly 21 bytes (`[u8; 21]`). Do not change this size.

## Conventions

- All public decode/encode functions return `Result` with typed errors. No panics in library code.
- `#[must_use]` on `load()` and `save()` methods.
- `bitstream` module is `pub(crate)`, not part of the public API.
- Frame pixel buffers are row-major, top-to-bottom. Each byte is a palette index (0 = transparent).
