//! Read only the selected, supported Ravenswatch window. No process writes.
use super::game::{Image, Region};
use std::{
    ffi::OsString,
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::HMODULE,
    System::{
        Diagnostics::Debug::ReadProcessMemory,
        Memory::{
            MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQueryEx,
        },
        ProcessStatus::K32EnumProcessModules,
        Threading::{
            OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW,
        },
    },
    UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

pub(super) struct Game {
    process: OwnedHandle,
    base: u64,
}

impl Game {
    pub fn open(exe: &Path) -> io::Result<Option<Self>> {
        let exe = exe.canonicalize()?;
        let Some(window) = crate::hud::windows::find_game(&exe) else {
            return Ok(None);
        };
        let mut pid = 0;
        if unsafe { GetWindowThreadProcessId(window, &mut pid) } == 0 {
            return Ok(None);
        }
        let raw = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // OpenProcess transfers a handle to us. Check the image on this exact
        // handle again so a closing/replaced window cannot change the target.
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut len) } == 0
            || Path::new(&OsString::from_wide(&path[..len as usize])).canonicalize()? != exe
        {
            return Ok(None);
        }
        super::compatibility::require_supported(&exe)?;
        let mut image: HMODULE = null_mut();
        let size = size_of::<HMODULE>() as u32;
        let mut needed = 0;
        if unsafe { K32EnumProcessModules(raw, &mut image, size, &mut needed) } == 0
            || needed < size
            || image.is_null()
        {
            return Ok(None);
        }
        let game = Self {
            process,
            base: image as u64,
        };
        Ok((game.bytes::<2>(game.base) == Some(*b"MZ")).then_some(game))
    }
}
impl Image for Game {
    fn base(&self) -> u64 {
        self.base
    }
    fn copy(&self, address: u64, buf: &mut [u8]) -> bool {
        let mut n = 0;
        // The destination is exclusively borrowed for the synchronous read.
        let ok = unsafe {
            ReadProcessMemory(
                self.process.as_raw_handle(),
                address as *const _,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut n,
            )
        };
        ok != 0 && n == buf.len()
    }
    fn regions(&self) -> Vec<Region> {
        let mut regions = Vec::new();
        let mut addr = 0x10000usize;
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let size = size_of::<MEMORY_BASIC_INFORMATION>();
        while unsafe {
            VirtualQueryEx(
                self.process.as_raw_handle(),
                addr as *const _,
                &mut info,
                size,
            )
        } == size
        {
            let start = info.BaseAddress as usize;
            let Some(end) = start.checked_add(info.RegionSize).filter(|n| *n > addr) else {
                break;
            };
            if info.State == MEM_COMMIT
                && info.Type == MEM_PRIVATE
                && info.Protect == PAGE_READWRITE
                && info.RegionSize >= 0x2000
            {
                regions.push(start as u64..end as u64)
            }
            addr = end;
        }
        regions
    }
}
