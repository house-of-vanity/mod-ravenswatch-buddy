//! One verified layout. Compatibility notices never authorize collection.
#[cfg(any(windows, target_os = "linux", test))]
use std::{fs, io, path::Path};

#[cfg(any(windows, target_os = "linux", test))]
const GAME_BUILD: &str = "e04db5c457dd301016e2f22d18bd780b368ae9e3a34653fa363457b42dd17a68";

#[cfg(any(windows, target_os = "linux", test))]
fn fingerprint(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut exe = fs::File::open(path)?;
    if !exe.metadata()?.is_file() {
        return Err(io::Error::other("Expected Ravenswatch.exe"));
    }
    let mut hash = Sha256::new();
    io::copy(&mut exe, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(any(windows, target_os = "linux", test))]
fn check(path: &Path, config: Option<&Path>, expected: &str) -> io::Result<()> {
    let result = fingerprint(path);
    let status = match &result {
        Ok(hash) if hash == expected => None,
        Ok(_) => Some("unsupported"),
        Err(_) => Some("unreadable"),
    };
    if let Some(dir) = config {
        let marker = dir.join("bridge-compatibility");
        if let Some(reason) = status {
            if let Err(e) = (|| -> crate::Result<()> {
                fs::create_dir_all(dir)?;
                crate::library::atomic(&marker, reason.as_bytes())
            })() {
                eprintln!("Cannot record compatibility status: {e}");
            }
        } else if let Err(e) = fs::remove_file(marker)
            && e.kind() != io::ErrorKind::NotFound
        {
            eprintln!("Cannot clear compatibility status: {e}");
        }
    }
    let hash = result.map_err(|e| {
        io::Error::other(format!(
            "Cannot verify Ravenswatch.exe. Check the game folder. {e}"
        ))
    })?;
    if hash != expected {
        return Err(io::Error::other(format!(
            "Unsupported Ravenswatch build ({}). Overlay, recording and automatic backups are off. Update Buddy and relaunch the game.",
            &hash[..12]
        )));
    }
    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn verified(path: &Path) -> io::Result<bool> {
    Ok(fingerprint(path)? == GAME_BUILD)
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) fn require_supported(path: &Path) -> io::Result<()> {
    let config = if cfg!(test) {
        None
    } else {
        crate::paths::current().ok().map(|p| p.config.as_path())
    };
    check(path, config, GAME_BUILD)
}

#[test]
fn game_updates_pause_capture_and_a_verified_launch_clears_the_warning() {
    let temp = crate::library::tests::Temp::new();
    let dir = &temp.0;
    let exe = dir.join("Ravenswatch.exe");
    let marker = dir.join("bridge-compatibility");
    fs::write(dir.join("bridge.json"), "preserved").unwrap();
    assert!(check(&exe, Some(dir), GAME_BUILD).is_err());
    assert_eq!(fs::read(&marker).unwrap(), b"unreadable");
    fs::write(&exe, b"fixture").unwrap();
    let known = fingerprint(&exe).unwrap();
    fs::write(&exe, b"updated").unwrap();
    assert!(check(&exe, Some(dir), &known).is_err());
    assert_eq!(fs::read(&marker).unwrap(), b"unsupported");
    fs::write(&exe, b"fixture").unwrap();
    check(&exe, Some(dir), &known).unwrap();
    assert!(!marker.exists());
    assert_eq!(fs::read(dir.join("bridge.json")).unwrap(), b"preserved");
}
