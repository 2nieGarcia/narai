//! The named pipe. Every unsafe block of the bridge is here.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows_sys::Win32::System::IO::CancelIoEx;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{Handler, Listener, MAX_CONNECTIONS, Shared};

pub type Stream = File;

fn done(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The string SID of the user a process runs as.
fn user_of(process: RawHandle) -> io::Result<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `process` is an open process handle and `token` is a valid place for the result.
    done(unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) })?;
    // SAFETY: the call succeeded, so `token` is a handle that is ours to close.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // u64 for alignment; a TOKEN_USER and the longest SID take under 100 bytes.
    let mut buffer = [0u64; 32];
    let mut used = 0;
    // SAFETY: the buffer is writable for the length passed.
    done(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut used,
        )
    })?;
    let mut text: *mut u16 = null_mut();
    // SAFETY: the buffer now holds a TOKEN_USER whose SID points into it.
    done(unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)
    })?;
    // SAFETY: `text` is a NUL-terminated string allocated by the call above, freed once here.
    unsafe { Ok(take_wide(text)) }
}

/// SAFETY: `text` must be a NUL-terminated string from LocalAlloc; it is freed.
unsafe fn take_wide(text: *mut u16) -> String {
    // SAFETY: the caller's promise.
    unsafe {
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        let owned = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        owned
    }
}

pub(super) fn current_user() -> io::Result<String> {
    // SAFETY: GetCurrentProcess takes nothing and returns a handle that needs no closing.
    user_of(unsafe { GetCurrentProcess() })
}

/// A security descriptor owned by this user whose protected DACL has one entry: all access for
/// this user.
struct OnlyMe(PSECURITY_DESCRIPTOR);

impl OnlyMe {
    fn new() -> io::Result<Self> {
        let sddl = wide(format!("O:{0}D:P(A;;GA;;;{0})", current_user()?).as_ref());
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: the string is NUL-terminated and `descriptor` is a valid place for the result.
        done(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        })?;
        Ok(OnlyMe(descriptor))
    }

    fn text(&self, part: u32) -> io::Result<String> {
        let mut text: *mut u16 = null_mut();
        // SAFETY: a valid descriptor; `text` is freed by take_wide.
        unsafe {
            done(ConvertSecurityDescriptorToStringSecurityDescriptorW(
                self.0,
                SDDL_REVISION_1,
                part,
                &mut text,
                null_mut(),
            ))?;
            Ok(take_wide(text))
        }
    }
}

impl Drop for OnlyMe {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion in `new` and freed only here.
        unsafe { LocalFree(self.0) };
    }
}

/// One end of the pipe, ready for a client. `first` fails if anybody already holds the name.
fn instance(name: &Path, first: bool) -> io::Result<File> {
    let security = OnlyMe::new()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0,
        bInheritHandle: 0,
    };
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    let name = wide(name.as_os_str());
    // SAFETY: `name` is NUL-terminated; `attributes` and its descriptor outlive the call.
    let pipe = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            // The connections being served and the one waiting for the next client.
            MAX_CONNECTIONS as u32 + 1,
            64 * 1024,
            64 * 1024,
            0,
            &attributes,
        )
    };
    if pipe == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that is ours; File closes it.
    Ok(unsafe { OwnedHandle::from_raw_handle(pipe) }.into())
}

pub fn addresses(identifier: &str, _config_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let sid = current_user()?;
    Ok(vec![format!(r"\\.\pipe\{identifier}-{sid}").into()])
}

pub fn start(name: &Path, handler: Handler) -> io::Result<Listener> {
    let mut waiting = instance(name, true)?;
    let shared = Arc::new(Shared::default());
    let (state, name) = (shared.clone(), name.to_path_buf());
    let address = name.clone();
    let accept = std::thread::spawn(move || {
        loop {
            // A failure means the client is already there or already gone; serving it sorts out
            // which.
            // SAFETY: `waiting` is an open pipe handle and no OVERLAPPED is used.
            unsafe { ConnectNamedPipe(waiting.as_raw_handle(), null_mut()) };
            if !state.wait_for_room() {
                return;
            }
            // The next instance comes before this one is handed off, so the name is never free.
            let next = loop {
                match instance(&name, false) {
                    Ok(next) => break next,
                    Err(_) if state.stopped() => return,
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            state.serve(std::mem::replace(&mut waiting, next), handler.clone());
        }
    });
    Ok(Listener {
        shared,
        accept,
        address,
    })
}

fn open(name: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        // The server may ask who we are, but cannot act as us.
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(name)
}

/// Open the pipe, and refuse one served by another user.
pub fn connect(name: &Path) -> io::Result<File> {
    let mut tries = 0;
    let pipe = loop {
        match open(name) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            result => break result?,
        }
    };
    // Nobody else can make this user the owner, so another user's pipe by this name is found out.
    if sddl(&pipe, OWNER_SECURITY_INFORMATION)? != my_sddl(OWNER_SECURITY_INFORMATION)? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(pipe)
}

/// Get the accept thread out of ConnectNamedPipe.
pub(super) fn wake(name: &Path) {
    let _ = open(name);
}

/// End a read or write that another thread is blocked in.
pub(super) fn cancel(pipe: &File) {
    // SAFETY: the handle stays open while `pipe` is borrowed.
    unsafe { CancelIoEx(pipe.as_raw_handle(), null_mut()) };
}

/// One part of the pipe's security descriptor (its owner or its DACL) as SDDL.
pub(super) fn sddl(pipe: &File, part: u32) -> io::Result<String> {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: an open handle; only the descriptor is asked for, and it is freed below.
    let code = unsafe {
        GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            part,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    OnlyMe(descriptor).text(part)
}

/// The same part of a pipe this user would make. Compare with this, not with the SID: Windows
/// writes some users in short, such as LA for the built-in Administrator.
pub(super) fn my_sddl(part: u32) -> io::Result<String> {
    OnlyMe::new()?.text(part)
}
