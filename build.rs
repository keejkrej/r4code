use std::{env, fs, path::PathBuf};

use resvg::tiny_skia::{Pixmap, Transform};

fn main() {
    println!("cargo:rerun-if-changed=assets/r4-mark.svg");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Use the same vector mark as the sidebar, on a rounded black tile for the OS.
    let mark = include_str!("assets/r4-mark.svg");
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
            <rect x="4" y="4" width="120" height="120" rx="23" fill="#111"/>
            <svg x="19" y="37" width="90" height="54" color="white">{mark}</svg>
        </svg>"##
    );
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).unwrap();
    let render = |px: u32| {
        let mut pixmap = Pixmap::new(px, px).unwrap();
        let scale = px as f32 / 128.0;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        pixmap
    };

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        fs::write(out.join("r4code.png"), render(256).encode_png().unwrap()).unwrap();
        return;
    }

    let mut icon = ico::IconDir::new(ico::ResourceType::Icon);
    for px in [16, 24, 32, 48, 64, 128, 256] {
        let rgba = render(px)
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect();
        let image = ico::IconImage::from_rgba_data(px, px, rgba);
        // Windows loads bitmap sizes into title bars and the taskbar; Explorer uses the 256px PNG.
        icon.add_entry(if px == 256 {
            ico::IconDirEntry::encode_as_png(&image).unwrap()
        } else {
            ico::IconDirEntry::encode_as_bmp(&image).unwrap()
        });
    }
    let icon_path = out.join("r4code.ico");
    icon.write(fs::File::create(&icon_path).unwrap()).unwrap();
    let rc = out.join("r4code.rc");
    fs::write(&rc, format!("1 ICON {:?}\n", icon_path)).unwrap();
    embed_resource::compile_for(rc, ["r4code"], embed_resource::NONE)
        .manifest_required()
        .expect("embed the R4 Code icon in r4code.exe");
}
