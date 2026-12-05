use std::io;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

use crate::config::AppPaths;
use crate::history::History;

/// Marks a file sealed with DPAPI. Anything else is read as plain bytes, which is how v1 files look.
const MAGIC: &[u8] = b"PASTE-DPAPI-1\n";
/// Extra secret mixed into DPAPI, so other programs of the same user need more than one call.
const ENTROPY: &[u8] = b"aea.paste";

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as _) };
    bytes
}

/// Encrypts with the current Windows account. Only this user on this machine can decrypt it.
pub fn seal(data: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(data);
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut sealed = MAGIC.to_vec();
    sealed.extend(take(out));
    Ok(sealed)
}

/// Decrypts sealed bytes; plain bytes pass through unchanged.
pub fn open(bytes: &[u8]) -> io::Result<Vec<u8>> {
    let Some(sealed) = bytes.strip_prefix(MAGIC) else {
        return Ok(bytes.to_vec());
    };
    let input = blob(sealed);
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(take(out))
}

pub fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Write then rename, so a crash mid-write never leaves a truncated file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn history_files(paths: &AppPaths, encrypt: bool) -> (&Path, &Path) {
    if encrypt {
        (&paths.history_encrypted_file, &paths.history_file)
    } else {
        (&paths.history_file, &paths.history_encrypted_file)
    }
}

pub struct Loaded {
    pub history: History,
    /// The history came from the other format and must be saved in the current one.
    pub migrate: bool,
    pub error: Option<String>,
}

/// Reads `history.dat` (encrypted) or `history.json` (plain), preferring the one `encrypt` asks for.
/// A file that cannot be read is renamed aside, never overwritten.
pub fn load_history(paths: &AppPaths, encrypt: bool) -> Loaded {
    let (primary, other) = history_files(paths, encrypt);
    let (path, migrate) = if primary.exists() {
        (primary, false)
    } else if other.exists() {
        (other, true)
    } else {
        return Loaded {
            history: History::default(),
            migrate: false,
            error: None,
        };
    };
    let result = std::fs::read(path)
        .and_then(|bytes| open(&bytes))
        .and_then(|plain| String::from_utf8(plain).map_err(io::Error::other))
        .and_then(|json| History::from_json(&json).map_err(io::Error::other));
    match result {
        Ok(history) => Loaded {
            history,
            migrate,
            error: None,
        },
        Err(err) => {
            let mut aside = path.as_os_str().to_owned();
            aside.push(".unreadable");
            let _ = std::fs::rename(path, &aside);
            Loaded {
                history: History::default(),
                migrate: false,
                error: Some(format!(
                    "{} could not be read ({err}); moved to {}",
                    path.display(),
                    PathBuf::from(aside).display()
                )),
            }
        }
    }
}

pub fn save_history(
    paths: &AppPaths,
    history: &History,
    encrypt: bool,
    save_sensitive: bool,
) -> io::Result<()> {
    let (primary, other) = history_files(paths, encrypt);
    let json = history.to_json(save_sensitive);
    let bytes = if encrypt {
        seal(json.as_bytes())?
    } else {
        json.into_bytes()
    };
    write_atomic(primary, &bytes)?;
    if other.exists() {
        std::fs::remove_file(other)?;
    }
    Ok(())
}

fn image_path(paths: &AppPaths, hash: u64, encrypt: bool) -> PathBuf {
    let ext = if encrypt { "bin" } else { "png" };
    paths.images_dir.join(format!("{hash:016x}.{ext}"))
}

pub fn save_image(
    paths: &AppPaths,
    hash: u64,
    width: u32,
    height: u32,
    rgba: &[u8],
    encrypt: bool,
) -> io::Result<()> {
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| io::Error::other("image size does not match its pixels"))?;
    let mut png = Vec::new();
    image
        .write_to(&mut io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    let bytes = if encrypt { seal(&png)? } else { png };
    write_atomic(&image_path(paths, hash, encrypt), &bytes)
}

/// RGBA pixels of a stored image, from either format.
pub fn load_image(paths: &AppPaths, hash: u64) -> Option<Vec<u8>> {
    [true, false].iter().find_map(|&encrypt| {
        let bytes = std::fs::read(image_path(paths, hash, encrypt)).ok()?;
        let png = open(&bytes).ok()?;
        Some(image::load_from_memory(&png).ok()?.to_rgba8().into_raw())
    })
}

pub fn remove_image(paths: &AppPaths, hash: u64) {
    for encrypt in [true, false] {
        let _ = std::fs::remove_file(image_path(paths, hash, encrypt));
    }
}

/// Re-saves every image in the format `encrypt` asks for. Returns how many were converted.
pub fn migrate_images(paths: &AppPaths, encrypt: bool) -> io::Result<usize> {
    let from = if encrypt { "png" } else { "bin" };
    let Ok(entries) = std::fs::read_dir(&paths.images_dir) else {
        return Ok(0);
    };
    let mut count = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(from) {
            continue;
        }
        let Some(hash) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| u64::from_str_radix(s, 16).ok())
        else {
            continue;
        };
        let png = open(&std::fs::read(&path)?)?;
        let bytes = if encrypt { seal(&png)? } else { png };
        write_atomic(&image_path(paths, hash, encrypt), &bytes)?;
        std::fs::remove_file(&path)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Clip, Content};
    use std::sync::Arc;

    #[test]
    fn seal_round_trip() {
        let sealed = seal(b"secret").unwrap();
        assert!(is_sealed(&sealed));
        assert!(!sealed.windows(6).any(|w| w == b"secret"));
        assert_eq!(open(&sealed).unwrap(), b"secret");
        assert_eq!(open(b"plain").unwrap(), b"plain");
        let mut broken = sealed.clone();
        let last = broken.len() - 1;
        broken[last] ^= 0xFF;
        assert!(open(&broken).is_err());
    }

    #[test]
    fn history_migrates_between_formats() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path().to_path_buf());
        let mut h = History::default();
        h.add(Clip::text("findme"), 1);
        save_history(&paths, &h, false, false).unwrap();
        assert!(paths.history_file.exists());

        let loaded = load_history(&paths, true);
        assert!(loaded.migrate && loaded.error.is_none());
        save_history(&paths, &loaded.history, true, false).unwrap();
        assert!(!paths.history_file.exists());
        let raw = std::fs::read(&paths.history_encrypted_file).unwrap();
        assert!(is_sealed(&raw) && !raw.windows(6).any(|w| w == b"findme"));
        let back = load_history(&paths, true);
        assert!(!back.migrate);
        assert_eq!(back.history.items[0].content, Content::plain("findme"));
    }

    #[test]
    fn unreadable_history_is_moved_aside() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path().to_path_buf());
        std::fs::write(&paths.history_encrypted_file, b"PASTE-DPAPI-1\ngarbage").unwrap();
        let loaded = load_history(&paths, true);
        assert!(loaded.error.is_some());
        assert!(loaded.history.items.is_empty());
        assert!(!paths.history_encrypted_file.exists());
        assert!(dir.path().join("history.dat.unreadable").exists());
    }

    #[test]
    fn images_round_trip_and_migrate() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path().to_path_buf());
        let px = Arc::new(vec![1, 2, 3, 255, 4, 5, 6, 255]);
        save_image(&paths, 0xAB, 2, 1, &px, false).unwrap();
        assert_eq!(migrate_images(&paths, true).unwrap(), 1);
        assert!(paths.images_dir.join("00000000000000ab.bin").exists());
        assert!(!paths.images_dir.join("00000000000000ab.png").exists());
        assert_eq!(load_image(&paths, 0xAB).as_deref(), Some(px.as_slice()));
        assert_eq!(migrate_images(&paths, false).unwrap(), 1);
        assert_eq!(load_image(&paths, 0xAB).as_deref(), Some(px.as_slice()));
        remove_image(&paths, 0xAB);
        assert_eq!(load_image(&paths, 0xAB), None);
    }
}
