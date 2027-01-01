//! Diz ao programa onde está a biblioteca do DuckDB (o motor do ladata), que o `bin/instalar`
//! põe no app, no Mac, ou ao lado do programa, no Linux.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let places: &[&str] = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => &["@executable_path/../Frameworks", "@executable_path"],
        _ => &["$ORIGIN"],
    };
    for place in places {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,{place}");
    }
}
