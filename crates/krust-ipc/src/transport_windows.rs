//! Windows named-pipe transport with an explicit owner-scoped DACL.
//!
//! The pipe accepts only local clients. Its DACL grants access to the object
//! owner, LocalSystem, and local Administrators; remote clients are rejected
//! by the named-pipe subsystem before the DACL check.

use crate::{
    decode_frame, encode_frame, validate_request, EditorResponse, FrameError, RequestEnvelope,
    ResponseEnvelope, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{FromRawHandle, RawHandle};
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};

// Win32 PIPE_ACCESS_DUPLEX: open the pipe for both read and write access.
const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
const PIPE_BUFFER_BYTES: u32 = 64 * 1024;

/// Serves one bounded request per connection until the server encounters an I/O
/// error. The name must be a single component below `\\\\.\\pipe\\`.
///
/// The first instance uses FILE_FLAG_FIRST_PIPE_INSTANCE to refuse a pipe name
/// already created by another process. Each instance has a protected DACL and
/// rejects remote clients.
pub fn serve_named_pipe<F>(name: &str, mut handler: F) -> io::Result<()>
where
    F: FnMut(RequestEnvelope) -> EditorResponse,
{
    let pipe_name = normalize_pipe_name(name)?;
    let wide_name = to_wide(&pipe_name);
    let security = LocalSecurityDescriptor::owner_scoped()?;

    loop {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: security.0,
            bInheritHandle: 0,
        };

        // SAFETY: the pipe name is NUL-terminated; attributes and its security
        // descriptor remain alive through CreateNamedPipeW. The call creates
        // one synchronous duplex instance with remote clients rejected.
        let raw_pipe = unsafe {
            CreateNamedPipeW(
                wide_name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUFFER_BYTES,
                PIPE_BUFFER_BYTES,
                0,
                &attributes,
            )
        };
        if raw_pipe == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }

        // SAFETY: CreateNamedPipeW returned a fresh valid handle, transferred
        // exactly once to File for RAII closure.
        let mut stream = unsafe { File::from_raw_handle(raw_pipe as RawHandle) };

        // SAFETY: stream owns a live synchronous server pipe instance; null
        // OVERLAPPED selects the documented blocking connection mode.
        let connected = unsafe { ConnectNamedPipe(raw_pipe, std::ptr::null_mut()) };
        if connected == 0 {
            let error = unsafe { GetLastError() };
            if error != ERROR_PIPE_CONNECTED {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
        }

        let request = match read_request(&mut stream) {
            Ok(request) => request,
            Err(_) => continue,
        };
        let request_id = request.request_id;
        let response = match validate_request(&request) {
            Ok(()) => handler(request),
            Err(error) => EditorResponse::Error {
                code: "invalid_request".to_owned(),
                message: error.to_string(),
            },
        };
        let envelope = ResponseEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            response,
        };
        let frame = encode_frame(&envelope).map_err(frame_io_error)?;
        stream.write_all(&frame)?;
        stream.flush()?;
    }
}

/// Sends one request and reads its versioned, correlated response.
pub fn exchange_named_pipe(name: &str, request: &RequestEnvelope) -> io::Result<ResponseEnvelope> {
    validate_request(request).map_err(frame_io_error)?;
    let pipe_name = normalize_pipe_name(name)?;
    let wide_name = to_wide(&pipe_name);

    // SAFETY: wide_name is NUL-terminated. The client opens an existing pipe
    // for duplex I/O without inheriting the returned handle.
    let raw_pipe = unsafe {
        CreateFileW(
            wide_name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if raw_pipe == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: CreateFileW returned a fresh valid handle, transferred exactly
    // once to File for RAII closure.
    let mut stream = unsafe { File::from_raw_handle(raw_pipe as RawHandle) };
    let frame = encode_frame(request).map_err(frame_io_error)?;
    stream.write_all(&frame)?;
    stream.flush()?;

    let response = read_bounded_frame(&mut stream)?;
    let decoded: ResponseEnvelope = decode_frame(&response).map_err(frame_io_error)?;
    if decoded.protocol_version != PROTOCOL_VERSION || decoded.request_id != request.request_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC response version or request ID does not match",
        ));
    }
    Ok(decoded)
}

fn normalize_pipe_name(name: &str) -> io::Result<String> {
    let suffix = name.strip_prefix(r"\\.\pipe\").unwrap_or(name);
    if suffix.is_empty()
        || suffix.len() > 180
        || suffix
            .chars()
            .any(|character| matches!(character, '\\' | '/' | ':'))
        || suffix == "."
        || suffix == ".."
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "named-pipe name must be one non-empty component",
        ));
    }
    Ok(format!(r"\\.\pipe\{suffix}"))
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_request(stream: &mut File) -> io::Result<RequestEnvelope> {
    let frame = read_bounded_frame(stream)?;
    decode_frame(&frame).map_err(frame_io_error)
}

fn read_bounded_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];

    loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "IPC connection closed before the frame terminator",
            ));
        }

        if let Some(newline) = chunk[..count].iter().position(|byte| *byte == b'\n') {
            if newline + 1 != count {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC connection contains trailing data after its frame",
                ));
            }
            if bytes.len() + newline > MAX_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC frame exceeds the size limit",
                ));
            }
            bytes.extend_from_slice(&chunk[..=newline]);
            return Ok(bytes);
        }

        if bytes.len() + count > MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IPC frame exceeds the size limit",
            ));
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
}

fn frame_io_error(error: FrameError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

struct LocalSecurityDescriptor(*mut c_void);

impl LocalSecurityDescriptor {
    fn owner_scoped() -> io::Result<Self> {
        // OW is the Windows Owner Rights SID. The system and local
        // Administrators retain access for normal OS administration.
        let sddl = to_wide("D:P(A;;GA;;;OW)(A;;GA;;;SY)(A;;GA;;;BA)");
        let mut descriptor = std::ptr::null_mut();

        // SAFETY: sddl is NUL-terminated and descriptor is a valid out-pointer.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if converted == 0 || descriptor.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for LocalSecurityDescriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the descriptor was allocated by
            // ConvertStringSecurityDescriptorToSecurityDescriptorW and is
            // released exactly once with LocalFree.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_single_component_pipe_names() {
        assert_eq!(
            normalize_pipe_name("krust-editor").expect("valid name"),
            r"\\.\pipe\krust-editor"
        );
        assert_eq!(
            normalize_pipe_name(r"\\.\pipe\krust-editor").expect("qualified name"),
            r"\\.\pipe\krust-editor"
        );
    }

    #[test]
    fn rejects_pipe_names_with_path_components() {
        assert!(normalize_pipe_name("").is_err());
        assert!(normalize_pipe_name("../other").is_err());
        assert!(normalize_pipe_name(r"folder\pipe").is_err());
        assert!(normalize_pipe_name("C:pipe").is_err());
    }

    #[test]
    fn bounded_frame_requires_one_terminated_line() {
        let mut input = &b"{\"request_id\":1}"[..];
        assert!(read_bounded_frame(&mut input).is_err());

        let mut input = &b"{}\n{}\n"[..];
        assert!(read_bounded_frame(&mut input).is_err());
    }
}
