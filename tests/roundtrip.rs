use std::path::{Path, PathBuf};

fn test_dir() -> Option<PathBuf> {
    std::env::var("DCC_TEST_DIR").ok().map(PathBuf::from)
}

fn collect_files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_recursive(dir, ext, &mut files);
    files.sort();
    files
}

fn collect_recursive(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_recursive(&path, ext, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                out.push(path);
            }
        }
    }
}

#[test]
#[ignore]
fn cof_roundtrip_all() {
    let dir = test_dir().expect("DCC_TEST_DIR not set");
    let files = collect_files(&dir, "cof");
    assert!(!files.is_empty(), "no COF files found");
    println!("Testing {} COF files", files.len());

    let mut failures = Vec::new();
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let cof = match dcc_rs::CofFile::load(&data) {
            Ok(c) => c,
            Err(e) => {
                failures.push(format!("{}: decode error: {e}", path.display()));
                continue;
            }
        };
        let encoded = match cof.save() {
            Ok(e) => e,
            Err(e) => {
                failures.push(format!("{}: encode error: {e}", path.display()));
                continue;
            }
        };
        if data != encoded {
            failures.push(format!(
                "{}: roundtrip mismatch (orig {} bytes, encoded {} bytes)",
                path.display(),
                data.len(),
                encoded.len()
            ));
        }
    }

    if !failures.is_empty() {
        panic!(
            "{}/{} COF files failed:\n{}",
            failures.len(),
            files.len(),
            failures.join("\n")
        );
    }
    println!("All {} COF files round-tripped successfully", files.len());
}

#[test]
#[ignore]
fn dcc_decode_all() {
    let dir = test_dir().expect("DCC_TEST_DIR not set");
    let files = collect_files(&dir, "dcc");
    assert!(!files.is_empty(), "no DCC files found");
    println!("Testing {} DCC files", files.len());

    let mut failures = Vec::new();
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let result = std::panic::catch_unwind(|| dcc_rs::DccFile::load(&data));
        match result {
            Ok(Ok(dcc)) => {
                for (di, dir) in dcc.directions.iter().enumerate() {
                    for (fi, frame) in dir.frames.iter().enumerate() {
                        let expected = (frame.width * frame.height) as usize;
                        if frame.pixels.len() != expected {
                            failures.push(format!(
                                "{}: dir {} frame {} pixel count {} != {}x{}={}",
                                path.display(),
                                di,
                                fi,
                                frame.pixels.len(),
                                frame.width,
                                frame.height,
                                expected
                            ));
                        }
                    }
                }
            }
            Ok(Err(e)) => {
                failures.push(format!("{}: {e}", path.display()));
            }
            Err(panic) => {
                let msg = if let Some(s) = panic.downcast_ref::<String>() {
                    s.clone()
                } else if let Some(s) = panic.downcast_ref::<&str>() {
                    (*s).to_string()
                } else {
                    "unknown panic".to_string()
                };
                failures.push(format!("{}: PANIC: {msg}", path.display()));
            }
        }
    }

    if !failures.is_empty() {
        panic!(
            "{}/{} DCC files failed:\n{}",
            failures.len(),
            files.len(),
            failures.join("\n")
        );
    }
    println!("All {} DCC files decoded successfully", files.len());
}

#[test]
#[ignore]
fn dcc_roundtrip_all() {
    let dir = test_dir().expect("DCC_TEST_DIR not set");
    let files = collect_files(&dir, "dcc");
    assert!(!files.is_empty(), "no DCC files found");
    println!("Testing {} DCC files for pixel-level roundtrip", files.len());

    let mut failures = Vec::new();
    for path in &files {
        let data = std::fs::read(path).unwrap();
        let result = std::panic::catch_unwind(|| {
            let dcc = dcc_rs::DccFile::load(&data).map_err(|e| format!("decode: {e}"))?;
            let encoded = dcc.save().map_err(|e| format!("encode: {e}"))?;
            let dcc2 = dcc_rs::DccFile::load(&encoded).map_err(|e| format!("re-decode: {e}"))?;
            if dcc.directions.len() != dcc2.directions.len() {
                return Err(format!("dir count {} vs {}", dcc.directions.len(), dcc2.directions.len()));
            }
            for (di, (d1, d2)) in dcc.directions.iter().zip(dcc2.directions.iter()).enumerate() {
                for (fi, (f1, f2)) in d1.frames.iter().zip(d2.frames.iter()).enumerate() {
                    if f1.pixels != f2.pixels {
                        return Err(format!("dir {di} frame {fi} pixel mismatch"));
                    }
                }
            }
            Ok(())
        });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(format!("{}: {e}", path.display())),
            Err(panic) => {
                let msg = if let Some(s) = panic.downcast_ref::<String>() { s.clone() }
                else if let Some(s) = panic.downcast_ref::<&str>() { (*s).to_string() }
                else { "unknown panic".to_string() };
                failures.push(format!("{}: PANIC: {msg}", path.display()));
            }
        }
    }

    if !failures.is_empty() {
        panic!(
            "{}/{} DCC files failed roundtrip:\n{}",
            failures.len(),
            files.len(),
            failures.join("\n")
        );
    }
    println!(
        "All {} DCC files round-tripped successfully",
        files.len()
    );
}

#[test]
fn dcc_builder() {
    let frame = dcc_rs::DccFrame::new(4, 4, 0, 3, vec![0; 16]).unwrap();
    let dcc = dcc_rs::DccFile::builder()
        .direction(vec![frame])
        .build()
        .unwrap();
    let encoded = dcc.save().unwrap();
    let decoded = dcc_rs::DccFile::load(&encoded).unwrap();
    assert_eq!(decoded.directions.len(), 1);
    assert_eq!(decoded.directions[0].frames[0].width, 4);
    assert_eq!(decoded.directions[0].frames[0].pixels, vec![0; 16]);
}
