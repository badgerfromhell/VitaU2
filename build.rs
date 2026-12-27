use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    // The game's data folder on the card: the public build's own
    // (`--features public`), so it installs and keeps its saves beside the
    // development build's. Every path under it is
    // `concat!(env!("NFSU2_DATA_ROOT"), ...)`.
    let public = env::var_os("CARGO_FEATURE_PUBLIC").is_some();
    let root = if public {
        "ux0:data/NFSU2PORT"
    } else {
        "ux0:data/NFSU2VITA"
    };
    println!("cargo:rustc-env=NFSU2_DATA_ROOT={root}");

    // The app's name as players read it: the public build's is its
    // repository's, VitaU2. `NFSU2_APP_RULE` underlines the capitals.
    let (name, caps) = if public {
        ("VitaU2", "VITAU2")
    } else {
        ("NFSU2 Vita", "NFSU2 VITA")
    };
    println!("cargo:rustc-env=NFSU2_APP_NAME={name}");
    println!("cargo:rustc-env=NFSU2_APP_CAPS={caps}");
    println!("cargo:rustc-env=NFSU2_APP_RULE={}", "=".repeat(caps.len()));
    let target = env::var("TARGET").unwrap_or_default();

    // ---------------------------------------------------------
    // Native PC tools such as:
    //
    // cargo run --bin inspect
    //
    // must NOT link against ARM PS Vita libraries.
    // ---------------------------------------------------------

    if target != "armv7-sony-vita-newlibeabihf" {
        return;
    }

    // ---------------------------------------------------------
    // PS VITA BUILD ONLY
    // ---------------------------------------------------------

    let vitasdk = env::var("VITASDK").expect("VITASDK is not set");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is not set"));
    // The bridge, the shader compiler's loader (items 14 and 92,
    // `tools/research-shading/SHADERS.md`), Over Bright (item 57) and the
    // rearview mirror's target (item 108), the rain's drops (N7), the
    // movies' planes and program (item 170) and the car's environment cube
    // (item 14), in one archive.
    let sources = [
        PathBuf::from("src/vita_texture_bridge.c"),
        PathBuf::from("src/vita_shaders.c"),
        PathBuf::from("src/vita_bloom.c"),
        PathBuf::from("src/vita_mirror.c"),
        PathBuf::from("src/vita_drops.c"),
        PathBuf::from("src/vita_movie.c"),
        PathBuf::from("src/vita_envmap.c"),
        // The cooked movies' hardware H.264 decoder (item 170).
        PathBuf::from("src/vita_avc.c"),
        // The C heap's lock, in newlib's place (item 62).
        PathBuf::from("src/vita_heap_lock.c"),
    ];
    let bridge_archive = out_dir.join("libnfsu2_vita_texture_bridge.a");
    let compiler = PathBuf::from(&vitasdk).join("bin/arm-vita-eabi-gcc");
    let archiver = PathBuf::from(&vitasdk).join("bin/arm-vita-eabi-ar");
    let include = PathBuf::from(&vitasdk).join("arm-vita-eabi/include");

    let mut objects = Vec::new();
    for source in &sources {
        let object = out_dir.join(
            source
                .file_stem()
                .expect("a C source's name")
                .to_string_lossy()
                .into_owned()
                + ".o",
        );
        let compile_status = Command::new(&compiler)
            .arg("-O2")
            .arg("-ffunction-sections")
            .arg("-fdata-sections")
            .arg(format!("-I{}", include.display()))
            .arg("-c")
            .arg(source)
            .arg("-o")
            .arg(&object)
            .status()
            .expect("failed to launch Vita C compiler for texture bridge");
        assert!(
            compile_status.success(),
            "Vita C compilation failed: {}",
            source.display()
        );
        println!("cargo:rerun-if-changed={}", source.display());
        objects.push(object);
    }

    let _ = std::fs::remove_file(&bridge_archive);
    let archive_status = Command::new(&archiver)
        .arg("crs")
        .arg(&bridge_archive)
        .args(&objects)
        .status()
        .expect("failed to launch Vita archiver for texture bridge");
    assert!(
        archive_status.success(),
        "Vita texture bridge archive failed"
    );

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=nfsu2_vita_texture_bridge");
    println!("cargo:rustc-link-arg=-Wl,--wrap=sceGxmInitialize");
    // Item 86: what vita2d's scene calls return, which it throws away.
    println!("cargo:rustc-link-arg=-Wl,--wrap=sceGxmBeginScene");
    println!("cargo:rustc-link-arg=-Wl,--wrap=sceGxmEndScene");
    // The run log's census of the game files opened (`file_census`): the C
    // library's `open`, through `__wrap_open` in `main.rs`.
    println!("cargo:rustc-link-arg=-Wl,--wrap=open");
    // The calls on a card handle, through `sleep_wake`'s table in `main.rs`:
    // a handle a sleep took is reopened where it was.
    for call in [
        "sceIoOpen",
        "sceIoClose",
        "sceIoRead",
        "sceIoWrite",
        "sceIoLseek",
        "sceIoLseek32",
        "sceIoPread",
        "sceIoPwrite",
        "sceIoGetstatByFd",
        "sceIoChstatByFd",
        "sceIoSyncByFd",
    ] {
        println!("cargo:rustc-link-arg=-Wl,--wrap={call}");
    }

    println!(
        "cargo:rustc-link-search=native={}/arm-vita-eabi/lib",
        vitasdk
    );

    let libs = [
        "vita2d",
        "SceDisplay_stub",
        "SceGxm_stub",
        "SceSysmodule_stub",
        "SceCtrl_stub",
        "SceTouch_stub",
        "ScePgf_stub",
        "ScePvf_stub",
        "SceCommonDialog_stub",
        "freetype",
        "png",
        "jpeg",
        "z",
        "m",
        "c",
        "SceAppMgr_stub",
        // The system's language (`sceAppUtilSystemParamGetInt`), the
        // game's language's default (`language`).
        "SceAppUtil_stub",
        // The shader compiler, loaded from the card when a user has it.
        "SceShaccCg_stub",
        "SceLibKernel_stub",
        // The hardware H.264 decoder (item 170, `vita_avc.c`).
        "SceVideodec_stub",
        // LAN play (`net_vita`): `std::net`'s sockets and resolver through
        // newlib, and the stack's own init. vitasdk's gcc adds both to its
        // closing group as well; named here so the link never depends on it.
        "SceNet_stub",
        "SceNetCtl_stub",
    ];

    for lib in libs {
        println!("cargo:rustc-link-lib={}", lib);
    }
}
