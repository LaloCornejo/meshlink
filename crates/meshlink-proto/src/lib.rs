//! Wire types for `meshlink/1`.
//!
//! Control traffic is JSON over WebSocket. Pointer motion is a fixed 20-byte
//! binary packet over UDP. This crate owns both encodings and the constants
//! that describe the service.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;
pub const SERVICE_TYPE: &str = "_meshlink._tcp.local.";
pub const CONTROL_PORT: u16 = 47800;
pub const DATA_PORT: u16 = 47801;
pub const MAX_CONTROL_FRAME: usize = 1024 * 1024;
pub const INPUT_MAGIC: u16 = 0x4D4C;
pub const INPUT_HEADER_LEN: usize = 20;
pub const MEDIA_MAGIC: u16 = 0x4D44;
pub const MEDIA_HEADER_LEN: usize = 16;
pub const MAX_MEDIA_FRAGMENT: usize = 1200;
pub const MEDIA_STREAM_VIDEO: u8 = 1;
pub const MEDIA_FLAG_KEYFRAME: u8 = 1;
pub const MEDIA_FLAG_LAST: u8 = 2;

/// Meters that must match before a decoded visual code is trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceTxt {
    pub version: u16,
    pub device_id: String,
    pub name: String,
    pub capabilities: u32,
}

impl ServiceTxt {
    /// Build a TXT record payload.
    #[must_use]
    pub fn pairs(&self) -> Vec<(String, String)> {
        vec![
            ("v".into(), self.version.to_string()),
            ("id".into(), self.device_id.clone()),
            ("n".into(), self.name.clone()),
            ("caps".into(), format!("{:x}", self.capabilities)),
        ]
    }

    /// Parse TXT pairs. Unknown keys are ignored.
    #[must_use]
    pub fn from_pairs<'a, I>(pairs: I) -> Option<Self>
    where
        I: IntoIterator<Item = (&'a str, &'a str)>,
    {
        let mut version = None;
        let mut device_id = None;
        let mut name = None;
        let mut capabilities = 0;
        for (key, value) in pairs {
            match key {
                "v" => version = value.parse().ok(),
                "id" => device_id = Some(value.to_owned()),
                "n" => name = Some(value.to_owned()),
                "caps" => capabilities = u32::from_str_radix(value, 16).unwrap_or(0),
                _ => {}
            }
        }
        Some(Self {
            version: version?,
            device_id: device_id?,
            name: name?,
            capabilities,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ControlMessage {
    Hello(Hello),
    HelloOk(HelloOk),
    PairBegin(PairBegin),
    PairProof(PairProof),
    PairCommit(PairCommit),
    AuthChallenge(AuthChallenge),
    AuthResponse(AuthResponse),
    AuthOk(AuthOk),
    LeaseRequest(LeaseRequest),
    LeaseGrant(LeaseGrant),
    LeaseDenied(LeaseDenied),
    LeaseRevoke(LeaseRevoke),
    LeaseRelease(LeaseRelease),
    DisplayList(DisplayList),
    DisplayListRequest,
    Layout(LayoutState),
    LayoutRequest,
    Key(KeyEvent),
    Button(ButtonEvent),
    Scroll(ScrollEvent),
    Text(TextEvent),
    ClipboardOffer(ClipboardOffer),
    ClipboardRequest(ClipboardRequest),
    ClipboardData(ClipboardData),
    FileOffer(FileOffer),
    FileAccept(FileAccept),
    FileChunk(FileChunk),
    FileDone(FileDone),
    VideoStart(VideoStart),
    VideoStop(VideoStop),
    Ping(Ping),
    Pong(Pong),
    Error(ErrorMsg),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub proto: u16,
    pub device_id: String,
    pub name: String,
    pub capabilities: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloOk {
    pub proto: u16,
    pub device_id: String,
    pub name: String,
    pub capabilities: u32,
    pub identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairBegin {
    pub device_id: String,
    pub identity: String,
    pub ephemeral: String,
    pub nonce: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairProof {
    pub identity: String,
    pub ephemeral: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairCommit {
    pub sas: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthChallenge {
    pub nonce: String,
    pub ephemeral: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthOk {
    pub device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthResponse {
    pub device_id: String,
    pub signature: String,
    pub ephemeral: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRequest {
    pub lease: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseGrant {
    pub lease: u64,
    pub owner: String,
    pub ttl_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseDenied {
    pub lease: u64,
    pub owner: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRevoke {
    pub lease: u64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRelease {
    pub lease: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub displays: Vec<DisplayInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutState {
    pub revision: u64,
    pub mac_width: u32,
    pub mac_height: u32,
    #[serde(default)]
    pub positions: HashMap<String, LayoutPoint>,
    #[serde(default)]
    pub edge_override: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEvent {
    /// HID usage id from the Keyboard/Keypad page.
    pub usage: u16,
    /// Bit 0 shift, 1 control, 2 alt, 3 meta, 4 caps lock.
    pub modifiers: u8,
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonEvent {
    /// 0 left, 1 right, 2 middle.
    pub button: u8,
    pub down: bool,
    pub display: u32,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrollEvent {
    pub display: u32,
    pub dx: i32,
    pub dy: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEvent {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardOffer {
    pub kind: String,
    pub size: u32,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardRequest {
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardData {
    pub kind: String,
    /// Base64 payload. Images are PNG.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOffer {
    pub transfer_id: u64,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileAccept {
    pub transfer_id: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChunk {
    pub transfer_id: u64,
    pub offset: u64,
    /// Base64 payload.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDone {
    pub transfer_id: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoStart {
    pub fps: u8,
    pub quality: u8,
    #[serde(default = "default_video_codec")]
    pub codec: String,
    #[serde(default)]
    pub display: u8,
}

fn default_video_codec() -> String {
    "mjpeg".to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoStop {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ping {
    pub ts_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pong {
    pub ts_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorMsg {
    pub code: String,
    pub message: String,
}

impl ControlMessage {
    /// Serialize to a WebSocket text payload.
    pub fn to_json(&self) -> Result<String, ProtoError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Parse a WebSocket text payload.
    pub fn from_json(input: &str) -> Result<Self, ProtoError> {
        Ok(serde_json::from_str(input)?)
    }
}

/// High-rate pointer packet. Always sealed before it leaves the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputPacket {
    pub kind: InputKind,
    pub sequence: u32,
    pub timestamp_ms: u32,
    pub display: u8,
    pub flags: u8,
    pub x: u16,
    pub y: u16,
    pub aux: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum InputKind {
    #[default]
    Move = 0,
    Scroll = 1,
    /// Reserved for pressure or future axes.
    Axis = 2,
}

impl InputPacket {
    /// Encode the 20-byte plaintext header. The caller appends the AEAD tag.
    pub fn encode(self) -> [u8; INPUT_HEADER_LEN] {
        let mut out = [0_u8; INPUT_HEADER_LEN];
        out[0..2].copy_from_slice(&INPUT_MAGIC.to_le_bytes());
        out[2] = u8::try_from(PROTOCOL_VERSION).expect("version fits in a byte");
        out[3] = self.kind as u8;
        out[4..8].copy_from_slice(&self.sequence.to_le_bytes());
        out[8..12].copy_from_slice(&self.timestamp_ms.to_le_bytes());
        out[12] = self.display;
        out[13] = self.flags;
        out[14..16].copy_from_slice(&self.x.to_le_bytes());
        out[16..18].copy_from_slice(&self.y.to_le_bytes());
        out[18..20].copy_from_slice(&self.aux.to_le_bytes());
        out
    }

    /// Decode a 20-byte plaintext header.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() != INPUT_HEADER_LEN {
            return Err(ProtoError::BadLength {
                expected: INPUT_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        if u16::from_le_bytes([bytes[0], bytes[1]]) != INPUT_MAGIC {
            return Err(ProtoError::BadMagic);
        }
        if u16::from(bytes[2]) != PROTOCOL_VERSION {
            return Err(ProtoError::BadVersion(u16::from(bytes[2])));
        }
        let aux = i16::from_le_bytes([bytes[18], bytes[19]]);
        Ok(Self {
            kind: match bytes[3] {
                0 => InputKind::Move,
                1 => InputKind::Scroll,
                2 => InputKind::Axis,
                other => return Err(ProtoError::BadKind(other)),
            },
            sequence: u32::from_le_bytes(bytes[4..8].try_into().expect("fixed slice")),
            timestamp_ms: u32::from_le_bytes(bytes[8..12].try_into().expect("fixed slice")),
            display: bytes[12],
            flags: bytes[13],
            x: u16::from_le_bytes([bytes[14], bytes[15]]),
            y: u16::from_le_bytes([bytes[16], bytes[17]]),
            aux,
        })
    }
}

/// Smallest payload the pairing cloud and QR code carry.
pub const PAIRING_PAYLOAD_LEN: usize = 20;

/// Header for one media fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MediaHeader {
    pub kind: u8,
    pub flags: u8,
    pub sequence: u32,
    pub timestamp_ms: u32,
    pub length: u16,
}

impl MediaHeader {
    /// Encode the 16-byte header.
    #[must_use]
    pub fn encode(self) -> [u8; MEDIA_HEADER_LEN] {
        let mut out = [0_u8; MEDIA_HEADER_LEN];
        out[0..2].copy_from_slice(&MEDIA_MAGIC.to_le_bytes());
        out[2] = u8::try_from(PROTOCOL_VERSION).expect("version fits in a byte");
        out[3] = self.kind;
        out[4] = MEDIA_STREAM_VIDEO;
        out[5] = self.flags;
        out[6..10].copy_from_slice(&self.sequence.to_le_bytes());
        out[10..14].copy_from_slice(&self.timestamp_ms.to_le_bytes());
        out[14..16].copy_from_slice(&self.length.to_le_bytes());
        out
    }

    /// Decode a 16-byte header.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() != MEDIA_HEADER_LEN {
            return Err(ProtoError::BadLength {
                expected: MEDIA_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        if u16::from_le_bytes([bytes[0], bytes[1]]) != MEDIA_MAGIC {
            return Err(ProtoError::BadMagic);
        }
        if u16::from(bytes[2]) != PROTOCOL_VERSION {
            return Err(ProtoError::BadVersion(u16::from(bytes[2])));
        }
        Ok(Self {
            kind: bytes[3],
            flags: bytes[5],
            sequence: u32::from_le_bytes(bytes[6..10].try_into().expect("fixed slice")),
            timestamp_ms: u32::from_le_bytes(bytes[10..14].try_into().expect("fixed slice")),
            length: u16::from_le_bytes([bytes[14], bytes[15]]),
        })
    }
}

/// The 20 bytes behind the pairing ceremony.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingCode {
    pub fingerprint: [u8; 8],
    pub nonce: [u8; 6],
    pub version: u8,
    pub flags: u8,
}

impl PairingCode {
    /// Build a code for the current protocol version.
    #[must_use]
    pub fn new(fingerprint: [u8; 8], nonce: [u8; 6], flags: u8) -> Self {
        Self {
            fingerprint,
            nonce,
            version: u8::try_from(PROTOCOL_VERSION).expect("version fits in a byte"),
            flags,
        }
    }

    /// Encode with a CRC-32 over the first 16 bytes.
    #[must_use]
    pub fn encode(&self) -> [u8; PAIRING_PAYLOAD_LEN] {
        let mut out = [0_u8; PAIRING_PAYLOAD_LEN];
        out[0..8].copy_from_slice(&self.fingerprint);
        out[8..14].copy_from_slice(&self.nonce);
        out[14] = self.version;
        out[15] = self.flags;
        let crc = crc32fast::hash(&out[..16]);
        out[16..20].copy_from_slice(&crc.to_le_bytes());
        out
    }

    /// Decode and verify.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() != PAIRING_PAYLOAD_LEN {
            return Err(ProtoError::BadLength {
                expected: PAIRING_PAYLOAD_LEN,
                actual: bytes.len(),
            });
        }
        let expected = u32::from_le_bytes(bytes[16..20].try_into().expect("fixed slice"));
        if crc32fast::hash(&bytes[..16]) != expected {
            return Err(ProtoError::BadCrc);
        }
        if u16::from(bytes[14]) != PROTOCOL_VERSION {
            return Err(ProtoError::BadVersion(u16::from(bytes[14])));
        }
        Ok(Self {
            fingerprint: bytes[0..8].try_into().expect("fixed slice"),
            nonce: bytes[8..14].try_into().expect("fixed slice"),
            version: bytes[14],
            flags: bytes[15],
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProtoError {
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("bad magic")]
    BadMagic,
    #[error("bad version {0}")]
    BadVersion(u16),
    #[error("bad length, expected {expected}, got {actual}")]
    BadLength { expected: usize, actual: usize },
    #[error("bad input kind {0}")]
    BadKind(u8),
    #[error("bad crc")]
    BadCrc,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_roundtrip() {
        let msg = ControlMessage::Key(KeyEvent {
            usage: 0x04,
            modifiers: 0b0000_0010,
            down: true,
        });
        let json = msg.to_json().expect("serialize");
        assert!(json.contains("\"t\":\"key\""));
        let back = ControlMessage::from_json(&json).expect("parse");
        assert_eq!(msg, back);
    }

    #[test]
    fn txt_roundtrip() {
        let txt = ServiceTxt {
            version: PROTOCOL_VERSION,
            device_id: "a1b2c3d4".into(),
            name: "Mac Studio".into(),
            capabilities: 0b1011,
        };
        let pairs = txt.pairs();
        let borrowed: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let back = ServiceTxt::from_pairs(borrowed).expect("parse");
        assert_eq!(txt, back);
    }

    #[test]
    fn input_packet_roundtrip() {
        let packet = InputPacket {
            kind: InputKind::Move,
            sequence: 42,
            timestamp_ms: 1234,
            display: 1,
            flags: 0,
            x: 0x1234,
            y: 0x5678,
            aux: -7,
        };
        let bytes = packet.encode();
        assert_eq!(bytes.len(), INPUT_HEADER_LEN);
        let back = InputPacket::decode(&bytes).expect("decode");
        assert_eq!(packet.kind, back.kind);
        assert_eq!(packet.sequence, back.sequence);
        assert_eq!(packet.x, back.x);
        assert_eq!(packet.y, back.y);
        assert_eq!(packet.aux, back.aux);
    }

    #[test]
    fn media_header_roundtrip() {
        let header = MediaHeader {
            kind: 0,
            flags: MEDIA_FLAG_LAST,
            sequence: 7,
            timestamp_ms: 42,
            length: 1200,
        };
        let bytes = header.encode();
        assert_eq!(MediaHeader::decode(&bytes).expect("decode"), header);
    }

    #[test]
    fn pairing_code_roundtrip() {
        let code = PairingCode::new([1, 2, 3, 4, 5, 6, 7, 8], [9, 10, 11, 12, 13, 14], 0b11);
        let bytes = code.encode();
        let back = PairingCode::decode(&bytes).expect("decode");
        assert_eq!(code, back);
    }

    #[test]
    fn pairing_code_matches_swift_vector() {
        let code = PairingCode::new([0, 1, 2, 3, 4, 5, 6, 7], [9, 10, 11, 12, 13, 14], 3);
        assert_eq!(
            code.encode(),
            [
                0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
                0x01, 0x03, 0xe6, 0x7e, 0x24, 0x7e
            ]
        );
    }

    #[test]
    fn pairing_code_rejects_tamper() {
        let code = PairingCode::new([0; 8], [0; 6], 0);
        let mut bytes = code.encode();
        bytes[2] ^= 0x40;
        assert!(matches!(
            PairingCode::decode(&bytes),
            Err(ProtoError::BadCrc)
        ));
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(
            InputPacket::decode(&[0; 20]),
            Err(ProtoError::BadMagic)
        ));
        assert!(matches!(
            InputPacket::decode(&[0; 3]),
            Err(ProtoError::BadLength { .. })
        ));
    }
}
