use gizmo_nfs::{AssetHash, Tpk};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const TARGET: u32 = 0xF91D258C;

fn write_tga(path: &Path, width: u32, height: u32, rgba: &[u8]) -> io::Result<()> {
    assert!(width <= u16::MAX as u32);
    assert!(height <= u16::MAX as u32);
    assert_eq!(rgba.len(), width as usize * height as usize * 4);

    let mut out = fs::File::create(path)?;

    let w = width as u16;
    let h = height as u16;

    let mut header = [0u8; 18];

    header[2] = 2; // uncompressed true-colour

    header[12..14].copy_from_slice(&w.to_le_bytes());

    header[14..16].copy_from_slice(&h.to_le_bytes());

    header[16] = 32; // BGRA32
    header[17] = 0x28; // top-left origin + 8 alpha bits

    out.write_all(&header)?;

    // TGA stores B,G,R,A.
    // gizmo-nfs gives us R,G,B,A.
    for px in rgba.chunks_exact(4) {
        out.write_all(&[px[2], px[1], px[0], px[3]])?;
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        eprintln!("Usage: worldtex <STREAML4RA.BUN> <output.tga>");

        std::process::exit(1);
    }

    let stream_path = &args[1];
    let out_path = Path::new(&args[2]);

    println!("NFSU2 WORLD TEXTURE TEST");
    println!("========================");
    println!("Stream : {}", stream_path);
    println!("Target : {:08X}", TARGET);
    println!();

    let data = fs::read(stream_path)?;

    println!("STREAM bytes: {}", data.len());

    println!("Reading first TPK directory...");

    let entries = Tpk::directory(&data)?;

    println!("Directory entries: {}", entries.len());

    let entry = entries
        .iter()
        .find(|e| e.hash == AssetHash(TARGET))
        .ok_or_else(|| format!("Texture {:08X} not found in first TPK directory", TARGET))?;

    println!();
    println!("=== DESCRIPTOR ===");
    println!("hash            : {:08X}", entry.hash.0);
    println!("abs offset      : 0x{:08X}", entry.abs_offset);
    println!("compressed size : {}", entry.size);
    println!("output size     : {}", entry.out_size);
    println!("header from end : 0x{:X}", entry.header_from_end);

    println!();
    println!("Reading texture name...");

    match Tpk::name_of(&data, entry) {
        Ok(name) => {
            println!("name            : {:?}", name);
        }
        Err(e) => {
            println!("name            : <error: {}>", e);
        }
    }

    println!();
    println!("Decoding...");

    let tex = Tpk::decode_one(&data, entry)?;

    println!();
    println!("=== DECODED ===");
    println!("name   : {:?}", tex.name);
    println!("hash   : {:08X}", tex.hash.0);
    println!("size   : {}x{}", tex.width, tex.height);
    println!("format : {:?}", tex.source_format);
    println!("RGBA   : {} bytes", tex.rgba.len());
    println!(
        "alpha  : {}",
        if tex.has_transparency() {
            "has transparency"
        } else {
            "opaque"
        }
    );

    write_tga(out_path, tex.width, tex.height, &tex.rgba)?;

    println!();
    println!("Wrote: {}", out_path.display());

    Ok(())
}
