//! 最小 NBT 读写：用于解析 `level.dat` / `servers.dat`，并保留未知字段写回。

use std::io::Read;

use serde_json::{Map, Number, Value};

const MAX_COLLECTION: usize = 2_000_000;
const MAX_STRING: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum NbtTag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List {
        elem_type: u8,
        items: Vec<NbtTag>,
    },
    Compound(Vec<(String, NbtTag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtTag {
    pub fn type_id(&self) -> u8 {
        match self {
            NbtTag::End => 0,
            NbtTag::Byte(_) => 1,
            NbtTag::Short(_) => 2,
            NbtTag::Int(_) => 3,
            NbtTag::Long(_) => 4,
            NbtTag::Float(_) => 5,
            NbtTag::Double(_) => 6,
            NbtTag::ByteArray(_) => 7,
            NbtTag::String(_) => 8,
            NbtTag::List { .. } => 9,
            NbtTag::Compound(_) => 10,
            NbtTag::IntArray(_) => 11,
            NbtTag::LongArray(_) => 12,
        }
    }

    pub fn get(&self, key: &str) -> Option<&NbtTag> {
        match self {
            NbtTag::Compound(entries) => entries
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut NbtTag> {
        match self {
            NbtTag::Compound(entries) => entries
                .iter_mut()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: NbtTag) {
        if let NbtTag::Compound(entries) = self {
            if let Some((_, slot)) = entries.iter_mut().find(|(k, _)| k == key) {
                *slot = value;
            } else {
                entries.push((key.to_string(), value));
            }
        }
    }

    pub fn list_items(&self) -> Option<&[NbtTag]> {
        match self {
            NbtTag::List { items, .. } => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn list_items_mut(&mut self) -> Option<&mut Vec<NbtTag>> {
        match self {
            NbtTag::List { items, .. } => Some(items),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            NbtTag::String(v) => Some(v.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            NbtTag::Byte(v) => Some(*v as i64),
            NbtTag::Short(v) => Some(*v as i64),
            NbtTag::Int(v) => Some(*v as i64),
            NbtTag::Long(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            NbtTag::Byte(v) => Some(*v != 0),
            _ => None,
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "NBT 数据越界".to_string())?;
        if end > self.data.len() {
            return Err("NBT 数据不完整".to_string());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn i8(&mut self) -> Result<i8, String> {
        Ok(self.u8()? as i8)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn i16(&mut self) -> Result<i16, String> {
        Ok(self.u16()? as i16)
    }

    fn i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Result<i64, String> {
        let b = self.take(8)?;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        let b = self.take(4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f64(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.u16()? as usize;
        if len > MAX_STRING {
            return Err("NBT 字符串过长".to_string());
        }
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).to_string())
    }

    fn len(&mut self, elem_size: usize) -> Result<usize, String> {
        let raw = self.i32()?;
        if raw < 0 {
            return Err("NBT 长度无效".to_string());
        }
        let len = raw as usize;
        if len > MAX_COLLECTION || len.saturating_mul(elem_size.max(1)) > MAX_STRING {
            return Err("NBT 集合过大".to_string());
        }
        Ok(len)
    }

    fn payload(&mut self, tag_type: u8, depth: usize) -> Result<NbtTag, String> {
        if depth > MAX_DEPTH {
            return Err("NBT 嵌套过深".to_string());
        }
        match tag_type {
            0 => Ok(NbtTag::End),
            1 => Ok(NbtTag::Byte(self.i8()?)),
            2 => Ok(NbtTag::Short(self.i16()?)),
            3 => Ok(NbtTag::Int(self.i32()?)),
            4 => Ok(NbtTag::Long(self.i64()?)),
            5 => Ok(NbtTag::Float(self.f32()?)),
            6 => Ok(NbtTag::Double(self.f64()?)),
            7 => {
                let len = self.len(1)?;
                Ok(NbtTag::ByteArray(self.take(len)?.to_vec()))
            }
            8 => Ok(NbtTag::String(self.string()?)),
            9 => {
                let elem_type = self.u8()?;
                let len = self.len(1)?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.payload(elem_type, depth + 1)?);
                }
                Ok(NbtTag::List { elem_type, items })
            }
            10 => {
                let mut entries = Vec::new();
                loop {
                    let child_type = self.u8()?;
                    if child_type == 0 {
                        break;
                    }
                    let name = self.string()?;
                    let value = self.payload(child_type, depth + 1)?;
                    entries.push((name, value));
                    if entries.len() > MAX_COLLECTION {
                        return Err("NBT Compound 字段过多".to_string());
                    }
                }
                Ok(NbtTag::Compound(entries))
            }
            11 => {
                let len = self.len(4)?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.i32()?);
                }
                Ok(NbtTag::IntArray(items))
            }
            12 => {
                let len = self.len(8)?;
                let mut items = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    items.push(self.i64()?);
                }
                Ok(NbtTag::LongArray(items))
            }
            _ => Err(format!("未知 NBT 标签类型: {tag_type}")),
        }
    }
}

pub fn parse_nbt(data: &[u8]) -> Result<NbtTag, String> {
    let mut decoded = Vec::new();
    let bytes: &[u8] = if data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b {
        let mut decoder = flate2::read::GzDecoder::new(data);
        decoder
            .read_to_end(&mut decoded)
            .map_err(|e| format!("解压 NBT 失败: {e}"))?;
        &decoded
    } else {
        data
    };
    let mut reader = Reader {
        data: bytes,
        pos: 0,
    };
    let root_type = reader.u8()?;
    if root_type != 10 {
        return Err("NBT 根节点不是 Compound".to_string());
    }
    let _root_name = reader.string()?;
    reader.payload(10, 0)
}

fn write_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
}

fn write_payload(out: &mut Vec<u8>, tag: &NbtTag) {
    match tag {
        NbtTag::End => {}
        NbtTag::Byte(v) => out.push(*v as u8),
        NbtTag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtTag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtTag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtTag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtTag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtTag::ByteArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.extend_from_slice(v);
        }
        NbtTag::String(v) => write_string(out, v),
        NbtTag::List { elem_type, items } => {
            let et = if *elem_type == 0 && !items.is_empty() {
                items[0].type_id()
            } else {
                *elem_type
            };
            out.push(et);
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                write_payload(out, item);
            }
        }
        NbtTag::Compound(entries) => {
            for (key, value) in entries {
                let t = value.type_id();
                if t == 0 {
                    continue;
                }
                out.push(t);
                write_string(out, key);
                write_payload(out, value);
            }
            out.push(0);
        }
        NbtTag::IntArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for item in v {
                out.extend_from_slice(&item.to_be_bytes());
            }
        }
        NbtTag::LongArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for item in v {
                out.extend_from_slice(&item.to_be_bytes());
            }
        }
    }
}

pub fn write_nbt_root(tag: &NbtTag) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(10);
    write_string(&mut out, "");
    write_payload(&mut out, tag);
    out
}

fn number_value(v: i64) -> Value {
    Value::Number(Number::from(v))
}

fn float_value(v: f64) -> Value {
    Number::from_f64(v)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

pub fn to_json(tag: &NbtTag) -> Value {
    match tag {
        NbtTag::End => Value::Null,
        NbtTag::Byte(v) => number_value(*v as i64),
        NbtTag::Short(v) => number_value(*v as i64),
        NbtTag::Int(v) => number_value(*v as i64),
        NbtTag::Long(v) => number_value(*v),
        NbtTag::Float(v) => float_value(*v as f64),
        NbtTag::Double(v) => float_value(*v),
        NbtTag::ByteArray(v) => Value::Array(
            v.iter()
                .map(|b| number_value(*b as i64))
                .collect::<Vec<_>>(),
        ),
        NbtTag::String(v) => Value::String(v.clone()),
        NbtTag::List { items, .. } => Value::Array(items.iter().map(to_json).collect()),
        NbtTag::Compound(entries) => {
            let mut map = Map::new();
            for (key, value) in entries {
                map.insert(key.clone(), to_json(value));
            }
            Value::Object(map)
        }
        NbtTag::IntArray(v) => Value::Array(
            v.iter()
                .map(|n| number_value(*n as i64))
                .collect::<Vec<_>>(),
        ),
        NbtTag::LongArray(v) => Value::Array(
            v.iter()
                .map(|n| number_value(*n))
                .collect::<Vec<_>>(),
        ),
    }
}
