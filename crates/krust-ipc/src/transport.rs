//! Unix-domain-socket transport for the local editor bridge.
//!
//! The socket is restricted to the current user (mode 0600). Each connection
//! carries exactly one bounded JSON frame and then closes. Windows named-pipe
//! transport is intentionally implemented separately; this module is Unix-only.

use crate::{
    decode_frame, encode_frame, validate_request, EditorResponse, FrameError, RequestEnvelope,
    ResponseEnvelope, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

/// Binds a user-private Unix socket and serves one request per connection.
///
/// Existing paths are never removed automatically: callers must not unlink a
/// path they have not verified they own. The socket remains at `path` when
/// this function returns due to an I/O error.
pub fn serve_unix<F>(path: &Path, mut handler: F) -> io::Result<()>
where
    F: FnMut(RequestEnvelope) -> EditorResponse,
{
    prepare_socket_path(path)?;

    let listener = UnixListener::bind(path)?;
    if let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(path);
        return Err(error);
    }

    for incoming in listener.incoming() {
        match incoming {
            Ok(mut stream) => {
                let response = match read_request(&mut stream) {
                    Ok(request) => {
                        let request_id = request.request_id;
                        match validate_request(&request) {
                            Ok(()) => handler(request),
                            Err(error) => EditorResponse::Error {
                                code: "invalid_request".to_owned(),
                                message: error.to_string(),
                            },
                        }
                        .pipe_envelope(request_id)
                    }
                    Err(_) => continue,
                };
                let frame = encode_frame(&response)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                stream.write_all(&frame)?;
                stream.flush()?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }

    Ok(())
}

/// Removes only a verified stale socket left by a previous editor process.
/// The parent directory must be private to the current user.
fn prepare_socket_path(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !metadata.file_type().is_socket() {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "IPC path exists and is not a Unix socket; refusing to replace it",
        ));
    }

    match UnixStream::connect(path) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "an editor is already listening on the IPC socket",
            ));
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) => {}
        Err(error) => return Err(error),
    }

    let current = match fs::symlink_metadata(path) {
        Ok(current) => current,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !current.file_type().is_socket()
        || current.dev() != metadata.dev()
        || current.ino() != metadata.ino()
    {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "IPC socket path changed during stale-socket verification",
        ));
    }
    fs::remove_file(path)
}

/// Sends one request and reads its correlated response.
pub fn exchange_unix(path: &Path, request: &RequestEnvelope) -> io::Result<ResponseEnvelope> {
    validate_request(request).map_err(frame_io_error)?;
    let mut stream = UnixStream::connect(path)?;
    let frame = encode_frame(request).map_err(frame_io_error)?;
    stream.write_all(&frame)?;
    stream.shutdown(std::net::Shutdown::Write)?;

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

fn read_request(stream: &mut UnixStream) -> io::Result<RequestEnvelope> {
    let frame = read_bounded_frame(stream)?;
    decode_frame(&frame).map_err(frame_io_error)
}

fn read_bounded_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_FRAME_BYTES + 2) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FRAME_BYTES + 1
        || !bytes.ends_with(b"\n")
        || bytes[..bytes.len().saturating_sub(1)].contains(&b'\n')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC connection must contain exactly one bounded newline-delimited frame",
        ));
    }
    Ok(bytes)
}

fn frame_io_error(error: FrameError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

trait IntoEnvelope {
    fn pipe_envelope(self, request_id: u64) -> ResponseEnvelope;
}

impl IntoEnvelope for EditorResponse {
    fn pipe_envelope(self, request_id: u64) -> ResponseEnvelope {
        ResponseEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id,
            response: self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EditorRequest, SceneMutation};
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_SOCKET: AtomicU64 = AtomicU64::new(0);

    fn socket_path() -> std::path::PathBuf {
        let id = NEXT_SOCKET.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("krust-ipc-{}-{id}.sock", std::process::id()))
    }

    fn request() -> RequestEnvelope {
        RequestEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            request: EditorRequest::ApplyMutation {
                mutation: SceneMutation::CreateEntity {
                    name: "Player".to_owned(),
                },
            },
        }
    }

    #[test]
    fn socket_permissions_are_private_to_the_current_user() {
        let path = socket_path();
        let listener = UnixListener::bind(&path).expect("bind test socket");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .expect("restrict socket permissions");
        let metadata = fs::symlink_metadata(&path).expect("socket metadata");
        assert!(metadata.file_type().is_socket());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        drop(listener);
        fs::remove_file(path).expect("remove test socket");
    }

    #[test]
    fn stale_socket_is_removed_before_rebinding() {
        let path = socket_path();
        let listener = UnixListener::bind(&path).expect("bind stale socket");
        drop(listener);
        assert!(path.exists());
        prepare_socket_path(&path).expect("remove stale socket");
        assert!(!path.exists());
    }

    #[test]
    fn existing_non_socket_path_is_never_removed() {
        let path = socket_path();
        fs::write(&path, b"keep").expect("create regular file");
        assert_eq!(
            prepare_socket_path(&path)
                .expect_err("reject regular file")
                .kind(),
            io::ErrorKind::AddrInUse
        );
        assert_eq!(fs::read(&path).expect("read preserved file"), b"keep");
        fs::remove_file(path).expect("remove fixture");
    }

    #[test]
    fn stream_handler_rejects_extra_frames() {
        let (mut writer, mut reader) = UnixStream::pair().expect("socket pair");
        let mut frame = encode_frame(&request()).expect("encode request");
        frame.extend_from_slice(&encode_frame(&request()).expect("encode second request"));
        writer.write_all(&frame).expect("write frames");
        writer
            .shutdown(std::net::Shutdown::Write)
            .expect("shutdown");
        assert!(read_request(&mut reader).is_err());
    }

    #[test]
    fn bounded_frame_requires_terminating_newline() {
        let mut stream = &b"{\"protocol_version\":1}"[..];
        assert!(read_bounded_frame(&mut stream).is_err());
    }
}
