// Embed the same mark as the window in Explorer at common DPI settings.
#[cfg(windows)]
#[path = "../../assets/logo.rs"]
mod logo;

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::{env, fs, path::PathBuf};
    println!("cargo:rerun-if-changed=../../assets/logo.rs");
    let sizes = [16u32, 24, 32, 48, 64, 128];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for size in sizes {
        let bytes = size * size * 4;
        let mask = size.div_ceil(32) * 4 * size;
        let offset = 6 + 16 * sizes.len() as u32 + images.len() as u32;
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((40 + bytes + mask).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        for field in [40, size, 2 * size, 0x00200001, 0, bytes, 0, 0, 0, 0] {
            images.extend(field.to_le_bytes());
        }
        for row in logo::rgba(size).chunks_exact(size as usize * 4).rev() {
            for pixel in row.as_chunks::<4>().0 {
                images.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        images.resize(images.len() + mask as usize, 0);
    }
    ico.extend(images);
    let file = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("NoteStackX.ico");
    fs::write(&file, ico)?;
    winresource::WindowsResource::new()
        .set("ProductName", "NoteStackX")
        .set("FileDescription", "NoteStackX text editor")
        .set_icon(file.to_str().unwrap())
        .compile()
}
#[cfg(not(windows))]
fn main() {}
