//! Optional Cargo rustc-wrapper for a native workspace built without the NSH CLI.
//! Scope NSH's internal dispatch variable to the wrapper. Cargo [env] would
//! also turn unrelated nsh commands into compiler invocations.
use std::{env, path::Path, process::Command};

fn main() {
    let mut args = env::args_os().skip(1);
    let compiler = args.next().expect("Cargo must supply a compiler");
    let cli = Path::new(env!("LOCALVNC_NSH_EXE"));
    let cache = Path::new(env!("LOCALVNC_NSH_CACHE"));

    // Cargo can prepend the workspace linker wrapper. Preserve that chain.
    let use_cache = Path::new(&compiler)
        .file_stem()
        .is_some_and(|n| n == "rustc")
        && env::var_os("CARGO_PRIMARY_PACKAGE").is_none()
        && env::var_os("NSH_RUSTC_CACHE").is_none_or(|v| v != "0")
        && cli.is_file()
        && cache.is_dir();
    let mut command = if use_cache {
        let mut cmd = Command::new(cli);
        cmd.env("NSH_RUSTC_CACHE_ACTIVE", cache).arg(compiler);
        cmd
    } else {
        Command::new(compiler)
    };
    let status = command.args(args).status().expect("launch compiler");
    std::process::exit(status.code().unwrap_or(1));
}
