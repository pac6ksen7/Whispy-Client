use std::path::Path;

fn main() {
    // Mod jest wbudowany w launcher, więc musi powstać pierwszy.
    for name in ["1.21", "26.2"] {
        let jar = format!("../mod/{name}/build/libs/whispy-start-{name}.jar");
        println!("cargo::rerun-if-changed={jar}");
        if !Path::new(&jar).exists() {
            println!("cargo::error=Brakuje {jar}. Zbuduj mod poleceniem: npm run mod");
        }
    }
    tauri_build::build();
}
