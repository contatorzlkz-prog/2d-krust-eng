//! Versioned, transport-independent message contract for the local editor bridge.
//!
//! This crate deliberately keeps transport implementations separate from the
//! message contract. Transport implementations must enforce local-user
//! permissions independently.

use krust_core::{EntityId, Transform2};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
pub mod transport;
#[cfg(windows)]
#[path = "transport_windows.rs"]
pub mod transport;

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RequestEnvelope {
    pub protocol_version: u16,
    pub request_id: u64,
    pub request: EditorRequest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditorRequest {
    GetStatus,
    SaveScene,
    ApplyMutation { mutation: SceneMutation },
    Undo,
    Redo,
    Play,
    Stop,
    CreateCheckpoint,
    RestoreCheckpoint { checkpoint_id: String },
    CaptureViewport { max_width: u32, max_height: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SceneMutation {
    CreateEntity { name: String },
    DeleteEntity { id: EntityId },
    SetName { id: EntityId, name: String },
    SetTransform { id: EntityId, transform: Transform2 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResponseEnvelope {
    pub protocol_version: u16,
    pub request_id: u64,
    pub response: EditorResponse,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EditorResponse {
    Status {
        is_running: bool,
        entity_count: usize,
        can_undo: bool,
        can_redo: bool,
        is_dirty: bool,
        scene_path: Option<String>,
    },
    Applied,
    HistoryChanged {
        changed: bool,
    },
    CheckpointCreated {
        checkpoint_id: String,
    },
    CheckpointRestored,
    ViewportCaptured {
        width: u32,
        height: u32,
        rgba8: Vec<u8>,
    },
    Error {
        code: String,
        message: String,
    },
}

/// Encodes one newline-delimited JSON frame, rejecting oversized payloads.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let mut frame = serde_json::to_vec(value).map_err(FrameError::InvalidJson)?;
    if frame.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    frame.push(b'\n');
    Ok(frame)
}

/// Decodes one complete frame. The caller is responsible for assembling bytes
/// through the terminating newline and rejecting trailing frames.
pub fn decode_frame<T: for<'de> Deserialize<'de>>(frame: &[u8]) -> Result<T, FrameError> {
    let payload = frame.strip_suffix(b"\n").unwrap_or(frame);
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    serde_json::from_slice(payload).map_err(FrameError::InvalidJson)
}

pub fn validate_request(envelope: &RequestEnvelope) -> Result<(), FrameError> {
    if envelope.protocol_version != PROTOCOL_VERSION {
        return Err(FrameError::UnsupportedVersion(envelope.protocol_version));
    }
    match &envelope.request {
        EditorRequest::CaptureViewport {
            max_width,
            max_height,
        } if *max_width == 0 || *max_height == 0 => Err(FrameError::InvalidDimensions),
        EditorRequest::CaptureViewport {
            max_width,
            max_height,
        } if *max_width > 4096 || *max_height > 4096 => Err(FrameError::InvalidDimensions),
        EditorRequest::RestoreCheckpoint { checkpoint_id }
            if checkpoint_id.is_empty() || checkpoint_id.len() > 64 =>
        {
            Err(FrameError::InvalidCheckpointId)
        }
        _ => Ok(()),
    }
}

#[derive(Debug)]
pub enum FrameError {
    InvalidJson(serde_json::Error),
    TooLarge,
    UnsupportedVersion(u16),
    InvalidDimensions,
    InvalidCheckpointId,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(error) => write!(formatter, "invalid IPC JSON frame: {error}"),
            Self::TooLarge => write!(formatter, "IPC frame exceeds the size limit"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "unsupported IPC protocol version: {version}")
            }
            Self::InvalidDimensions => {
                write!(formatter, "viewport dimensions must be between 1 and 4096")
            }
            Self::InvalidCheckpointId => {
                write!(formatter, "checkpoint ID must contain 1 to 64 bytes")
            }
        }
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidJson(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> RequestEnvelope {
        RequestEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id: 42,
            request: EditorRequest::ApplyMutation {
                mutation: SceneMutation::CreateEntity {
                    name: "Player".to_owned(),
                },
            },
        }
    }

    #[test]
    fn restore_checkpoint_rejects_empty_or_oversized_ids() {
        let mut envelope = RequestEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id: 7,
            request: EditorRequest::RestoreCheckpoint {
                checkpoint_id: String::new(),
            },
        };
        assert!(matches!(
            validate_request(&envelope),
            Err(FrameError::InvalidCheckpointId)
        ));
        envelope.request = EditorRequest::RestoreCheckpoint {
            checkpoint_id: "x".repeat(65),
        };
        assert!(matches!(
            validate_request(&envelope),
            Err(FrameError::InvalidCheckpointId)
        ));
    }

    #[test]
    fn request_round_trips_through_a_bounded_frame() {
        let original = request();
        let frame = encode_frame(&original).expect("encode request");
        let decoded: RequestEnvelope = decode_frame(&frame).expect("decode request");
        assert_eq!(decoded, original);
        validate_request(&decoded).expect("valid request");
    }

    #[test]
    fn rejects_unsupported_protocol_versions() {
        let mut envelope = request();
        envelope.protocol_version = PROTOCOL_VERSION + 1;
        assert!(matches!(
            validate_request(&envelope),
            Err(FrameError::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn rejects_zero_and_excessive_capture_dimensions() {
        let mut envelope = request();
        envelope.request = EditorRequest::CaptureViewport {
            max_width: 0,
            max_height: 720,
        };
        assert!(matches!(
            validate_request(&envelope),
            Err(FrameError::InvalidDimensions)
        ));
        envelope.request = EditorRequest::CaptureViewport {
            max_width: 4097,
            max_height: 720,
        };
        assert!(matches!(
            validate_request(&envelope),
            Err(FrameError::InvalidDimensions)
        ));
    }

    #[test]
    fn rejects_oversized_frames_before_json_parsing() {
        let frame = vec![b' '; MAX_FRAME_BYTES + 1];
        assert!(matches!(
            decode_frame::<RequestEnvelope>(&frame),
            Err(FrameError::TooLarge)
        ));
    }

    #[test]
    fn response_envelope_keeps_request_correlation_id() {
        let response = ResponseEnvelope {
            protocol_version: PROTOCOL_VERSION,
            request_id: 42,
            response: EditorResponse::Applied,
        };
        let frame = encode_frame(&response).expect("encode response");
        let decoded: ResponseEnvelope = decode_frame(&frame).expect("decode response");
        assert_eq!(decoded.request_id, 42);
    }
}
