use eframe::egui::*;
use std::{
    path::PathBuf,
    time::{Instant, SystemTime},
};

const CROP: (u32, u32, u32, u32) = (150, 285, 1700, 1450);
const SCREEN: (f32, f32, f32, f32) = (347., 333., 1652., 1075.);

#[derive(Clone)]
struct Wallpaper {
    path: PathBuf,
    modified: Option<SystemTime>,
    texture: TextureHandle,
    checked: Instant,
}

#[cfg(windows)]
fn wallpaper_path() -> Option<PathBuf> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETDESKWALLPAPER,
    };
    let mut path = [0u16; 32768];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            path.as_mut_ptr().cast(),
            0,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = path.iter().position(|v| *v == 0)?;
    Some(PathBuf::from(String::from_utf16(&path[..len]).ok()?))
}
#[cfg(not(windows))]
fn wallpaper_path() -> Option<PathBuf> {
    None
}

pub fn wallpaper(ctx: &Context) -> Option<TextureHandle> {
    background_image(ctx, None)
}
pub fn background_image(ctx: &Context, custom: Option<&str>) -> Option<TextureHandle> {
    let id = Id::new(("current desktop wallpaper", custom.is_some()));
    let cached = ctx.data_mut(|d| d.get_temp::<Wallpaper>(id));
    if let Some(old) = &cached {
        if old.checked.elapsed().as_secs() < 10
            && custom.is_none_or(|path| old.path == std::path::Path::new(path))
        {
            return Some(old.texture.clone());
        }
    }
    let path = if let Some(name) = custom {
        let p = PathBuf::from(name);
        if !p.is_absolute() || !name.as_bytes().get(1).is_some_and(|b| *b == b':') {
            return None;
        }
        p
    } else {
        wallpaper_path()?
    };
    let modified = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok());
    if let Some(mut old) = cached {
        if old.path == path && old.modified == modified {
            old.checked = Instant::now();
            let texture = old.texture.clone();
            ctx.data_mut(|d| d.insert_temp(id, old));
            return Some(texture);
        }
    }
    if std::fs::metadata(&path).ok()?.len() > 24_000_000 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() > 24_000_000 {
        return None;
    }
    let image = image::load_from_memory(&bytes)
        .ok()?
        .resize_to_fill(896, 504, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let texture = ctx.load_texture(
        "Current desktop wallpaper",
        ColorImage::from_rgba_unmultiplied(size, &image),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            Wallpaper {
                path,
                modified,
                texture: texture.clone(),
                checked: Instant::now(),
            },
        )
    });
    Some(texture)
}

pub fn draw(p: &Painter, r: Rect, _accent: Color32, show_wallpaper: bool) {
    let id = Id::new("front-facing LOQ photo");
    let texture = p
        .ctx()
        .data_mut(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let image =
                image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/laptop.png")))
                    .expect("bundled LOQ")
                    .to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let texture = p.ctx().load_texture(
                "LOQ 15IRX9 front",
                ColorImage::from_rgba_unmultiplied(size, &image),
                TextureOptions::LINEAR,
            );
            p.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    let aspect = CROP.2 as f32 / CROP.3 as f32;
    let width = r.width().min(r.height() * aspect);
    let size = vec2(width, width / aspect);
    let photo = Rect::from_center_size(r.center(), size);
    let screen = Rect::from_min_max(
        photo.min
            + vec2(
                (SCREEN.0 - CROP.0 as f32) / CROP.2 as f32,
                (SCREEN.1 - CROP.1 as f32) / CROP.3 as f32,
            ) * size,
        photo.min
            + vec2(
                (SCREEN.2 - CROP.0 as f32) / CROP.2 as f32,
                (SCREEN.3 - CROP.1 as f32) / CROP.3 as f32,
            ) * size,
    );
    p.rect_filled(screen, 0., Color32::BLACK);
    if let Some(wallpaper) = show_wallpaper.then(|| wallpaper(p.ctx())).flatten() {
        p.image(
            wallpaper.id(),
            screen,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    p.image(
        texture.id(),
        photo,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
    let reflection = Rect::from_min_size(photo.left_bottom(), vec2(size.x, r.height() * 0.07));
    let mut mesh = Mesh::with_texture(texture.id());
    for (pos, uv, alpha) in [
        (reflection.left_top(), pos2(0., 1.), 38),
        (reflection.right_top(), pos2(1., 1.), 38),
        (reflection.left_bottom(), pos2(0., 0.9), 0),
        (reflection.right_bottom(), pos2(1., 0.9), 0),
    ] {
        mesh.vertices.push(epaint::Vertex {
            pos,
            uv,
            color: Color32::from_white_alpha(alpha),
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}
