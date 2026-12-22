//! the icon of this port's windows (runtime/icon/README.md); the programs' own is a resource the linker puts in (build.rs)
//! put into Zakuro by fix_zakuro.py

use winit::window::Icon;

pub fn window_icon() -> Option<Icon> {
    let picture = image::load_from_memory(include_bytes!("dbfusions_64.png")).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Icon::from_rgba(picture.into_raw(), width, height).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_picture_is_an_icon() {
        assert!(super::window_icon().is_some());
    }
}
