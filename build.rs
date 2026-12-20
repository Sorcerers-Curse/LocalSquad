use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=locales");
    let mut files: Vec<_> = std::fs::read_dir("locales")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    let mut table = String::from("&[");
    for file in files {
        let id = file.file_stem().unwrap().to_str().unwrap();
        let path = file.canonicalize().unwrap();
        table.push_str(&format!("({id:?},include_str!({path:?})),\n"));
    }
    table.push(']');
    std::fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("languages.rs"),
        table,
    )
    .unwrap();

    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=ui/svyaz.ico");
    let target = env::var("TARGET").unwrap();
    if !target.contains("windows") {
        return;
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (file, mut cmd) = if target.ends_with("msvc") {
        let file = dir.join("app.res");
        let mut cmd = Command::new("rc.exe");
        cmd.arg("/nologo").arg("/fo").arg(&file).arg("app.rc");
        (file, cmd)
    } else {
        let file = dir.join("app.o");
        let mut cmd = Command::new(if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        });
        cmd.args(["-i", "app.rc", "-O", "coff", "-o"]).arg(&file);
        (file, cmd)
    };
    if cmd.status().is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg={}", file.display());
    } else {
        println!("cargo:warning=Resource compiler unavailable, building without icon")
    }
}
