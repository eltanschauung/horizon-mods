// Offline only. Run on a stopped save, into a new sibling directory.
use horizon_core::nbt::{Limits, Tag};
use horizon_world::region::{ChunkRecord, RegionFile};
use std::{fs, io, path::Path};
fn migrate(tag: &mut Tag) -> usize {
    let Some(Tag::List(entries)) = tag.get_mut("block_entities") else {
        return 0;
    };
    let mut changed = 0;
    for entry in entries {
        let Some(Tag::String(id)) = entry.get_mut("id") else {
            continue;
        };
        let new = match id.to_string_lossy().as_ref() {
            "block_variety:frame" => "block_variety_native:frame",
            "block_variety:item_trash_can" => "block_variety_native:item_trash_can",
            "yukari_gap:yukari_gap" => "yukari_gap_native:gap",
            _ => continue,
        };
        *id = new.into();
        changed += 1;
    }
    changed
}
fn visit(dir: &Path, write: bool) -> io::Result<usize> {
    let mut count = 0;
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            count += visit(&path, write)?;
            continue;
        }
        if dir.file_name() != Some("region".as_ref()) || path.extension() != Some("mca".as_ref()) {
            continue;
        }
        let mut region = RegionFile::open_strict(&path)?;
        let chunks: Vec<_> = region.chunks().collect();
        let mut edits = Vec::new();
        for (pos, time) in chunks {
            let old = region
                .read(pos)?
                .ok_or_else(|| io::Error::other("missing indexed chunk"))?;
            let mut root = old.nbt(Limits::saved())?;
            let n = migrate(&mut root.tag);
            count += n;
            if n > 0 && write {
                edits.push((pos, time, root, old.compression))
            }
        }
        drop(region);
        if edits.is_empty() {
            continue;
        }
        let mut writable = RegionFile::open_writable(&path, false)?;
        for (pos, time, root, codec) in &edits {
            writable.write(
                *pos,
                &ChunkRecord::from_nbt(root, *codec, *time, Limits::saved())?,
            )?;
        }
        writable.sync()?;
        drop(writable);
        let mut check = RegionFile::open_strict(&path)?;
        for (pos, time, root, _) in edits {
            if check.read_nbt(pos)?.as_ref() != Some(&root) || check.timestamp(pos) != Some(time) {
                return Err(io::Error::other("region verification failed"));
            }
        }
    }
    Ok(count)
}
fn copy(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir(dst)?;
    for item in fs::read_dir(src)? {
        let item = item?;
        let to = dst.join(item.file_name());
        let kind = item.file_type()?;
        if kind.is_dir() {
            copy(&item.path(), &to)?
        } else if kind.is_file() {
            fs::copy(item.path(), to)?;
        } else {
            return Err(io::Error::other("refusing symlink or special file"));
        }
    }
    Ok(())
}
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(1..=2).contains(&args.len()) {
        return Err(io::Error::other(
            "usage: upgrade-block-entities STOPPED_WORLD [NEW_SIBLING]",
        ));
    }
    let src = fs::canonicalize(&args[0])?;
    if !src.join("level.dat").is_file() {
        return Err(io::Error::other("missing level.dat"));
    }
    let n = if let Some(name) = args.get(1) {
        let out = Path::new(name);
        let parent = src
            .parent()
            .ok_or_else(|| io::Error::other("root directory"))?;
        if out.file_name().is_none()
            || out.symlink_metadata().is_ok()
            || fs::canonicalize(
                out.parent()
                    .filter(|x| !x.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )? != parent
        {
            return Err(io::Error::other("expected new sibling directory"));
        }
        let temp = parent.join(format!(".entity-upgrade-{}", std::process::id()));
        copy(&src, &temp)?;
        let n = visit(&temp, true)?;
        if out.symlink_metadata().is_ok() {
            return Err(io::Error::other("destination appeared"));
        }
        fs::rename(temp, out)?;
        n
    } else {
        visit(&src, false)?
    };
    println!("{n} legacy block entities");
    Ok(())
}
#[test]
fn roundtrip() -> io::Result<()> {
    use horizon_core::{nbt::NamedTag, position::ChunkPos};
    use horizon_world::compression::Compression;
    let dir = std::env::temp_dir().join(format!("test-legacy-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let region = dir.join("region");
    fs::create_dir(&region)?;
    let path = region.join("r.0.0.mca");
    let pos = ChunkPos { x: 0, z: 0 };
    let row = |id: &str| {
        Tag::Compound(
            [
                ("id".into(), Tag::String(id.into())),
                ("payload".into(), Tag::Long(999)),
            ]
            .into(),
        )
    };
    let root = NamedTag {
        name: "".into(),
        tag: Tag::Compound(
            [
                (
                    "block_entities".into(),
                    Tag::List(vec![
                        row("block_variety:frame"),
                        row("block_variety:item_trash_can"),
                        row("yukari_gap:yukari_gap"),
                        row("minecraft:chest"),
                    ]),
                ),
                ("unrelated".into(), row("block_variety:frame")),
            ]
            .into(),
        ),
    };
    let mut file = RegionFile::open_writable(&path, true)?;
    file.write(
        pos,
        &ChunkRecord::from_nbt(&root, Compression::Zlib, 37, Limits::saved())?,
    )?;
    file.sync()?;
    drop(file);
    assert_eq!(visit(&dir, false)?, 3);
    let dst = dir.with_extension("copy");
    copy(&dir, &dst)?;
    assert!(copy(&dir, &dst).is_err());
    assert_eq!(visit(&dst, true)?, 3);
    assert_eq!(visit(&dir, false)?, 3);
    assert_eq!(visit(&dst, false)?, 0);
    assert_eq!(
        RegionFile::open_strict(&path)?.read_nbt(pos)?.as_ref(),
        Some(&root)
    );
    fs::remove_dir_all(dst)?;
    assert_eq!(visit(&dir, true)?, 3);
    assert_eq!(visit(&dir, true)?, 0);
    let actual = RegionFile::open_strict(path)?.read_nbt(pos)?.unwrap();
    assert_eq!(actual.tag.get("unrelated"), root.tag.get("unrelated"));
    fs::remove_dir_all(dir)
}
