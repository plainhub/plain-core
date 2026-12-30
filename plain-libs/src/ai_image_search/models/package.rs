use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

#[derive(Clone, Copy)]
enum Message {
    Model,
    Graph,
    Node,
    Attribute,
    Tensor,
    Sparse,
    Training,
    Function,
}
struct Reader {
    file: BufReader<File>,
    pos: u64,
}

impl Reader {
    fn varint(&mut self, end: u64) -> Result<u64, String> {
        read_varint(
            || {
                if self.pos >= end {
                    return Err("Truncated ONNX protobuf".into());
                }
                let mut byte = [0];
                self.file.read_exact(&mut byte).map_err(|e| e.to_string())?;
                self.pos += 1;
                Ok(byte[0])
            },
            "ONNX varint overflow",
        )
    }
}

#[inline]
pub(crate) fn read_varint(
    mut next: impl FnMut() -> Result<u8, String>,
    overflow: &str,
) -> Result<u64, String> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = next()?;
        if shift == 63 && byte > 1 {
            return Err(overflow.into());
        }
        value |= ((byte & 127) as u64) << shift;
        if byte < 128 {
            return Ok(value);
        }
    }
    Err(overflow.into())
}
fn child(message: Message, field: u64) -> Option<Message> {
    use Message::*;
    match (message, field) {
        (Model, 7) | (Training, 1 | 2) | (Attribute, 6 | 11) => Some(Graph),
        (Model, 20) => Some(Training),
        (Model, 25) => Some(Function),
        (Graph, 1) | (Function, 7) => Some(Node),
        (Node, 5) | (Function, 11) => Some(Attribute),
        (Graph, 5) | (Attribute, 5 | 10) | (Sparse, 1 | 2) => Some(Tensor),
        (Graph, 15) | (Attribute, 22 | 23) => Some(Sparse),
        _ => None,
    }
}
fn scan(file: &mut Reader, message: Message, end: u64, depth: usize) -> Result<(), String> {
    if depth > 32 {
        return Err("ONNX nesting exceeds limit".into());
    }
    while file.pos < end {
        let key = file.varint(end)?;
        let field = key >> 3;
        if field == 0 {
            return Err("Invalid ONNX protobuf field".into());
        }
        if matches!(message, Message::Tensor) && field == 13 {
            return Err("External ONNX weights are unsupported; export embedded weights".into());
        }
        let count = match key & 7 {
            0 => {
                let value = file.varint(end)?;
                if matches!(message, Message::Tensor) && field == 14 && value != 0 {
                    return Err("External ONNX weights are unsupported".into());
                }
                continue;
            }
            1 => 8,
            2 => file.varint(end)?,
            5 => 4,
            _ => return Err("Unsupported ONNX protobuf wire type".into()),
        };
        let next = file
            .pos
            .checked_add(count)
            .filter(|value| *value <= end)
            .ok_or("Truncated ONNX protobuf payload")?;
        if key & 7 == 2 {
            if let Some(kind) = child(message, field) {
                scan(file, kind, next, depth + 1)?;
                continue;
            }
        }
        let skip = i64::try_from(count).map_err(|_| "Truncated ONNX protobuf payload")?;
        file.file.seek_relative(skip).map_err(|e| e.to_string())?;
        file.pos = next;
    }
    Ok(())
}
pub fn validate(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let end = file.metadata().map_err(|e| e.to_string())?.len();
    let mut reader = Reader {
        file: BufReader::new(file),
        pos: 0,
    };
    scan(&mut reader, Message::Model, end, 0)
}
