#![windows_subsystem = "windows"]
#![allow(dead_code)]
#[path = "../../src/update_swap.rs"]
mod replacement;

use std::{env, fs, time::Duration};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
}
fn main() {
    unsafe {
        SetErrorMode(0x8003);
    }
    let exe = env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    assert_eq!(env::current_dir().unwrap(), dir.join("工作 目录"));
    if cfg!(new_version) {
        fs::write(dir.join("started"), b"v2").unwrap();
        if env::var_os("NO_ACK").as_deref() == Some(std::ffi::OsStr::new("timeout")) {
            std::thread::sleep(Duration::from_secs(45));
            return;
        }
        if env::var_os("NO_ACK").is_some() {
            return;
        }
        replacement::ready();
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(100));
            if !dir
                .join("lantern-below.exe.old-0123456789abcdef0123456789abcdef")
                .exists()
            {
                fs::write(dir.join("confirmed"), b"ok").unwrap();
                return;
            }
        }
        return;
    }
    let result = replacement::replace_verified(&exe, "0123456789abcdef0123456789abcdef");
    fs::write(
        dir.join("result"),
        match result {
            Ok(()) => "ok",
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => "collision",
            Err(_) => "rollback",
        },
    )
    .unwrap();
}
