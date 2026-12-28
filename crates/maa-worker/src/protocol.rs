//! The messages between the two processes.
//!
//! The worker first writes a [`Greeting`] as a line of JSON. After that, every message is framed:
//!
//! ```text
//! [JSON length: u32 LE][data length: u32 LE][JSON][data]
//! ```
//!
//! Only a [`Value::Frame`] has data, which is the PNG. The first message to the worker is a
//! [`Launch`], all others are [`Request`]s. The next one is only sent after the
//! [`Response::Reply`] to the previous one, so replies need no IDs.

use std::{
    io::{self, Read},
    path::PathBuf,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{Connection, CoreSpec, Event, Rejected, ReportRequest, Task};

/// The version of the protocol. It must be increased when a message changes in a way that the other
/// side cannot understand.
pub(crate) const PROTOCOL_VERSION: u32 = 2;

pub(crate) const HEADER_LEN: usize = 8;
const MAX_LEN: usize = 32 * 1024 * 1024;

/// The first message of the worker. Its format must never change, so that different versions
/// recognize each other.
#[derive(Serialize, Deserialize)]
pub(crate) enum Greeting {
    Hello { protocol: u32 },
}

/// The first message to the worker, which is answered with a [`Value::Version`] once everything is
/// loaded.
#[derive(Serialize, Deserialize)]
pub(crate) enum Launch {
    /// Only the library is loaded. The process ends after the reply.
    Version {
        library: PathBuf,
    },
    Worker {
        core: CoreSpec,
        user_dir: PathBuf,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    Connect(Connection),
    Check(Vec<Task>),
    Start(Task),
    Stop,
    SetDeploymentWithPause(bool),
    Screenshot,
    Click {
        x: i32,
        y: i32,
    },
    /// The process ends instead of sending a reply.
    Shutdown,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Response {
    Reply(Result<Value, Rejected>),
    Event(Event),
    Report(ReportRequest),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Value {
    Done,
    Version(String),
    Frame,
}

pub(crate) fn encode(message: &impl Serialize, data: &[u8]) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; HEADER_LEN];
    serde_json::to_writer(&mut bytes, message)?;
    let json = u32::try_from(bytes.len() - HEADER_LEN).map_err(io::Error::other)?;
    let len = u32::try_from(data.len()).map_err(io::Error::other)?;
    bytes[..4].copy_from_slice(&json.to_le_bytes());
    bytes[4..HEADER_LEN].copy_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(data);
    Ok(bytes)
}

/// Returns the lengths of the JSON text and of the data.
pub(crate) fn decode_header(header: [u8; HEADER_LEN]) -> io::Result<(usize, usize)> {
    let [a, b, c, d, e, f, g, h] = header;
    let json = u32::from_le_bytes([a, b, c, d]) as usize;
    let data = u32::from_le_bytes([e, f, g, h]) as usize;
    if json == 0 || json > MAX_LEN || data > MAX_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid message length: {json} + {data}"),
        ));
    }
    Ok((json, data))
}

/// Reads one message together with its data.
pub(crate) fn read<T: DeserializeOwned>(reader: &mut impl Read) -> io::Result<(T, Vec<u8>)> {
    let mut header = [0; HEADER_LEN];
    reader.read_exact(&mut header)?;
    let (json, data) = decode_header(header)?;
    let mut json = vec![0; json];
    reader.read_exact(&mut json)?;
    let mut data = vec![0; data];
    reader.read_exact(&mut data)?;
    Ok((serde_json::from_slice(&json)?, data))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_callback::EventKind;
    use maa_types::TaskType;
    use serde_json::value::RawValue;

    use super::*;

    #[test]
    fn json_text_and_data_are_kept() {
        let text = r#"{ "b": 1.0, "a": "\u7406智", "n": 12345678901234567890123 }"#;
        let task = Task {
            kind: TaskType::Fight,
            params: RawValue::from_string(text.to_owned()).unwrap(),
        };
        let message = Event::Message(maa_callback::Event {
            task_id: Some(7),
            ..maa_callback::Event::new(EventKind::TaskChainStart)
        });
        let png = b"\x89PNG\r\n\x1a\n\0\xff";

        let mut bytes = encode(&Request::Start(task), &[]).unwrap();
        bytes.extend(encode(&Response::Event(message), &[]).unwrap());
        bytes.extend(encode(&Response::Reply(Ok(Value::Frame)), png).unwrap());

        let mut reader = bytes.as_slice();
        let (Request::Start(task), _) = read(&mut reader).unwrap() else {
            panic!("not a start request");
        };
        assert_eq!(task.kind, TaskType::Fight);
        assert_eq!(task.params.get(), text);
        let (response, _) = read(&mut reader).unwrap();
        assert!(matches!(
            response,
            Response::Event(Event::Message(maa_callback::Event {
                task_id: Some(7),
                kind: EventKind::TaskChainStart,
                ..
            }))
        ));
        let (response, data) = read(&mut reader).unwrap();
        assert!(matches!(response, Response::Reply(Ok(Value::Frame))));
        assert_eq!(data, png);
        assert!(reader.is_empty());
    }

    #[test]
    fn invalid_messages() {
        let kind = |bytes: &[u8]| read::<Request>(&mut &*bytes).err().unwrap().kind();
        let message = encode(&Request::Stop, &[]).unwrap();

        for len in 0..message.len() {
            assert_eq!(kind(&message[..len]), io::ErrorKind::UnexpectedEof);
        }
        let too_long = (MAX_LEN as u32 + 1).to_le_bytes();
        for header in [[[0; 4], [0; 4]], [too_long, [0; 4]], [
            1u32.to_le_bytes(),
            too_long,
        ]] {
            assert_eq!(kind(&header.concat()), io::ErrorKind::InvalidData);
        }
        assert_eq!(
            kind(&encode(&"Unknown", &[]).unwrap()),
            io::ErrorKind::InvalidData
        );
    }
}
