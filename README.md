# dcc-rs

A Rust library for decoding and encoding Diablo II DCC (sprite animation) and COF (composite object) binary file formats. No runtime dependencies.

## Building

```sh
cargo build --release
```

## Usage

```rust
use dcc_rs::{DccFile, CofFile};

// Decode a DCC file
let data = std::fs::read("sprite.dcc").unwrap();
let dcc = DccFile::load(&data).unwrap();

for dir in &dcc.directions {
    for frame in &dir.frames {
        // frame.pixels: row-major palette indices, 0 = transparent
        println!("{}x{} at ({}, {})", frame.width, frame.height, frame.x_offset, frame.y_offset);
    }
}

// Re-encode
let encoded = dcc.save().unwrap();

// Decode a COF file
let cof_data = std::fs::read("composite.cof").unwrap();
let cof = CofFile::load(&cof_data).unwrap();
let cof_encoded = cof.save().unwrap();
```

## License

MIT
