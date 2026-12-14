use super::*;
use crate::{GameEdit, Installation};

#[test]
fn defaults_and_local_overrides() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let data = temp.path();
    let mut settings = Settings::load(data)?;
    assert!(settings.sound && settings.enabled && settings.key == 123);
    assert!(settings.root.ends_with("GameLauncher/Screenshots"));
    settings.enabled = false;
    settings.sound = false;
    settings.root = data.join("custom");
    settings.key = b'K';
    assert!(settings.save(data).is_err());
    settings.ctrl = true;
    settings.save(data)?;
    assert_eq!(Settings::load(data)?, settings);
    assert!(listen(data, 1, 1).is_none());
    settings.root = "relative".into();
    assert!(settings.save(data).is_err());
    Ok(())
}

#[test]
fn one_shot_per_press_with_exact_modifiers() -> Result<()> {
    let data = tempfile::tempdir()?;
    let mut s = Settings::load(data.path())?;
    let mut held = false;
    let events = [true, true, false, true, false].map(|key| pressed(&s, &mut held, key, |_| false));
    assert_eq!(events, [true, false, false, true, false]);
    s.ctrl = true;
    assert!(!pressed(&s, &mut held, true, |_| false));
    assert!(!pressed(&s, &mut held, true, |vk| vk == 17));
    assert!(!pressed(&s, &mut held, false, |_| false));
    assert!(pressed(&s, &mut held, true, |vk| vk == 17));
    assert!(capture::foreground(u32::MAX).is_none());
    Ok(())
}

#[test]
fn stable_folders_and_lossless_collision_handling() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let data = temp.path();
    let mut library = Library::open(data)?;
    let mut add = || {
        library.add(
            "中文: Game/Test".into(),
            Installation {
                executable: std::env::current_exe().unwrap(),
                working_directory: None,
                args: vec![],
                save_directory: None,
            },
            None,
        )
    };
    let first = add()?.id;
    let second = add()?.id;
    let mut settings = Settings::load(data)?;
    settings.root = data.join("pictures");
    settings.save(data)?;
    let original = folder(data, first)?;
    assert_eq!(original.parent(), Some(settings.root.as_path()));
    assert_ne!(original, folder(data, second)?);
    let rename: GameEdit = serde_json::from_str(r#"{"title":"New title"}"#)?;
    library.edit(first, rename)?;
    library.set_archived(first, true)?;
    assert_eq!(original, folder(data, first)?);
    let stamp = timestamp();
    for value in [17, 98] {
        let image = RgbImage::from_pixel(7, 3, image::Rgb([value, 2, 3]));
        save_png(&original, &stamp, &image)?;
    }
    for (suffix, value) in [("", 17), ("-1", 98)] {
        let image = image::open(original.join(format!("{stamp}{suffix}.png")))?.into_rgb8();
        assert_eq!(image.dimensions(), (7, 3));
        assert_eq!(image.get_pixel(3, 1).0, [value, 2, 3]);
    }
    settings.root = data.join("new");
    settings.save(data)?;
    assert_eq!(fs::read_dir(folder(data, first)?)?.count(), 0);
    assert_eq!(fs::read_dir(original)?.count(), 2);
    Ok(())
}
