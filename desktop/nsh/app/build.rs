fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=icon.ico");
        println!("cargo:rerun-if-changed=windows-app-manifest.xml");
        println!("cargo:rerun-if-env-changed=RC");
        let sdk = std::env::var_os("ProgramFiles(x86)")
            .map(std::path::PathBuf::from)
            .map(|base| base.join("Windows Kits/10/bin"));
        let rc = std::env::var_os("RC")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::fs::read_dir(sdk?)
                    .ok()?
                    .flatten()
                    .map(|e| e.path().join("x64/rc.exe"))
                    .filter(|p| p.is_file())
                    .max()
            })
            .unwrap_or_else(|| "rc.exe".into());
        let res = out.join("app.res");
        let script = out.join("app.rc");
        std::fs::write(
            &script,
            "1 ICON \"icon.ico\"\n1 24 \"windows-app-manifest.xml\"\n",
        )
        .unwrap();
        assert!(
            std::process::Command::new(rc)
                .args(["/nologo", "/fo"])
                .arg(&res)
                .arg(script)
                .status()
                .expect("Install Windows SDK")
                .success()
        );
        println!("cargo:rustc-link-arg-bin=LocalVNC={}", res.display());
        println!("cargo:rustc-link-arg-bin=LocalVNC=/MANIFEST:NO");
    }
}
