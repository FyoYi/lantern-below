use std::{io, path::PathBuf};

// Called synchronously from the game window's UI thread, only after a click.
#[cfg(windows)]
pub(super) fn choose(save_as: Option<&str>) -> io::Result<Option<PathBuf>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow};
    let mut file = vec![0u16; 32768];
    if let Some(name) = save_as {
        for (slot, unit) in file
            .iter_mut()
            .take(200)
            .zip(format!("{name}.json").encode_utf16())
        {
            *slot = unit;
        }
    }
    let filter: Vec<_> = "配置方案 (*.json)\0*.json\0\0".encode_utf16().collect();
    let ext: Vec<_> = "json\0".encode_utf16().collect();
    let title: Vec<_> = if save_as.is_some() {
        "导出配置方案（请选择新文件名）\0"
    } else {
        "导入配置方案\0"
    }
    .encode_utf16()
    .collect();
    // All backing buffers stay alive through the modal call. The save dialog
    // must not probe by creating a file. The writer enforces create_new.
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: unsafe { GetActiveWindow() },
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrTitle: title.as_ptr(),
        lpstrDefExt: ext.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | OFN_HIDEREADONLY
            | OFN_NOTESTFILECREATE
            | if save_as.is_none() {
                OFN_FILEMUSTEXIST
            } else {
                0
            },
        ..Default::default()
    };
    let ok = unsafe {
        if save_as.is_some() {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if ok == 0 {
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            _ => Err(io::Error::other("无法打开文件选择器")),
        };
    }
    let end = file
        .iter()
        .position(|&c| c == 0)
        .ok_or(io::ErrorKind::InvalidInput)?;
    Ok(Some(OsString::from_wide(&file[..end]).into()))
}
