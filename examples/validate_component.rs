fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: validate_component <plugin.wasm>")?;
    let bytes = std::fs::read(path)?;
    if bytes.get(..8) != Some(b"\0asm\x0d\0\x01\0") {
        return Err("expected a WebAssembly component, not a core module".into());
    }
    wasmparser::Validator::new_with_features(wasmparser::WasmFeatures::all())
        .validate_all(&bytes)?;
    println!("PASS: validated WASM component ({} bytes)", bytes.len());
    Ok(())
}
