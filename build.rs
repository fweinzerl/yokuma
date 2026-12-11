// Links the program with what CMake wrote into the file MHP3RD_LINK_ARGS names, one linker argument per line.
fn main() {
    println!("cargo:rerun-if-env-changed=MHP3RD_LINK_ARGS");
    let path = std::env::var("MHP3RD_LINK_ARGS").expect("ERROR: build: MHP3RD_LINK_ARGS is not set (run through make)");
    println!("cargo:rerun-if-changed={path}");
    let args = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("ERROR: build: cannot read {path}: {e}"));
    for arg in args.lines().filter(|line| !line.is_empty()) {
        println!("cargo:rustc-link-arg-bin=yokuma={arg}");
    }
}
