// Shared by the updater and the network-free Windows regression fixture.
use std::{fs, io, path::Path, process::Command, time::Duration};

fn swap(exe: &Path, old: &Path, launch: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let new = exe.with_extension("exe.new");
    if old.try_exists()? || exe.with_extension("exe.old").try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(exe, old)?;
    if let Err(e) = fs::rename(&new, exe) {
        fs::rename(old, exe)?;
        return Err(e);
    }
    if let Err(e) = launch() {
        fs::rename(exe, &new)?;
        fs::rename(old, exe)?;
        return Err(e);
    }
    Ok(())
}

pub(super) fn replace_verified(exe: &Path, token: &str) -> io::Result<()> {
    let old = exe.with_extension(format!("exe.old-{token}"));
    let ready = exe.with_extension(format!("ready-{token}"));
    let clean = exe.with_extension(format!("clean-{token}"));
    if ready.try_exists()? || clean.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    swap(exe, &old, || {
        let mut command = Command::new(exe);
        command.env("LANTERN_ACK", token);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = command.spawn()?;
        for _ in 0..300 {
            std::thread::sleep(Duration::from_millis(100));
            if !matches!(child.try_wait(), Ok(None)) {
                break;
            }
            if ready.is_file() {
                let _ = fs::remove_file(&ready);
                if fs::File::create_new(&clean).is_ok() {
                    return Ok(());
                }
                break;
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(ready);
        Err(io::Error::other("新版启动失败"))
    })
}

pub fn ready() {
    if let Ok(token) = std::env::var("LANTERN_ACK")
        && token.len() == 32
        && token.bytes().all(|c| c.is_ascii_hexdigit())
        && let Ok(exe) = std::env::current_exe()
        && fs::File::create_new(exe.with_extension(format!("ready-{token}"))).is_ok()
    {
        std::thread::spawn(move || {
            let clean = exe.with_extension(format!("clean-{token}"));
            let old = exe.with_extension(format!("exe.old-{token}"));
            for _ in 0..100 {
                std::thread::sleep(Duration::from_millis(150));
                if clean.is_file() && fs::remove_file(&old).is_ok() {
                    let _ = fs::remove_file(clean);
                    break;
                }
            }
        });
    }
}

#[cfg(test)]
pub(super) fn mock_swap(exe: &Path, launch: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    swap(exe, &exe.with_extension("exe.old-test"), launch)
}
