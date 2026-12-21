// De webapp (crates/skirmtak-ui) wordt apart naar wasm gebouwd (scripts/build.sh) en hier ingebakken.
// Bestaat dist/ nog niet, dan een tijdelijke pagina, zodat de server altijd compileert.
fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../skirmtak-ui/dist");
    let index = dist.join("index.html");
    if !index.exists() {
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(
            &index,
            "<!doctype html><meta charset=utf-8><title>SkirmTAK</title><p>The web app has not been built yet: run <code>scripts/build.sh</code>. The API works (<a href=/api/status>/api/status</a>).",
        )
        .unwrap();
    }
    println!("cargo:rerun-if-changed=../skirmtak-ui/dist");
}
