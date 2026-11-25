//! Save/load of `.sav` and `.dat` data (`EraBinaryDataReader/Writer.cs`, `EraDataStream.cs`,
//! `VariableEvaluator.cs`).
//!
//! Two on-disk formats are supported:
//!
//! * the Emuera binary 1808 format (`EraBinaryDataWriter` / `EraBinaryDataReader`): a PNG-like
//!   header, UTF-16LE length-prefixed strings, byte-packed integers and zero-run compressed
//!   arrays, written when `Config::system_save_in_binary` is set (and always for `.dat` files);
//! * the legacy eramaker/Emuera text format (`EraDataReader` / `EraDataWriter`), line oriented,
//!   with the `__EMUERA_1808_STRAT__` extension section.
//!
//! Reading auto-detects the format from the header. Every path is built from
//! `resolve_sav_dir(base_dir, config)` / `resolve_dat_dir(base_dir)`, never from anything else.

use emuera_core::{Config, EmueraError, ReplaceConfig, decode_era_bytes, encode_era_str};
use emuera_data::var_code::{
    COUNT_SAVE_CHARACTER_INTEGER, COUNT_SAVE_CHARACTER_INTEGER_ARRAY, COUNT_SAVE_CHARACTER_STRING,
    COUNT_SAVE_CHARACTER_STRING_ARRAY, COUNT_SAVE_INTEGER, COUNT_SAVE_INTEGER_ARRAY,
    COUNT_SAVE_STRING, COUNT_SAVE_STRING_ARRAY,
};
use emuera_data::{
    CharacterData, ConstantData, GameBase, UserDefCharaArray, UserDefinedVarDef,
    UserDefinedVarStorage, VariableCode, VariableData, ext_save_codes,
};
use emuera_script::{IdentifierDictionary, ResolvedVariable};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Validity of a save slot (`EraDataState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EraDataState {
    Ok,
    FileNotFound,
    GameCodeMismatch,
    VersionMismatch,
    InvalidFile,
}

/// Probe result for one slot (`EraDataResult`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EraDataResult {
    pub state: EraDataState,
    pub data_message: String,
}

/// File kind in the save stream header (`EraSaveFileType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EraSaveFileType {
    Normal,
    Global,
    Var,
    Chara,
}

impl EraSaveFileType {
    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Normal),
            1 => Some(Self::Global),
            2 => Some(Self::Var),
            3 => Some(Self::Chara),
            _ => None,
        }
    }

    fn to_byte(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Global => 1,
            Self::Var => 2,
            Self::Chara => 3,
        }
    }
}

pub fn resolve_sav_dir(base_dir: &Path, config: &Config) -> PathBuf {
    if config.use_save_folder {
        base_dir.join("sav")
    } else {
        base_dir.to_path_buf()
    }
}

pub fn resolve_dat_dir(base_dir: &Path) -> PathBuf {
    base_dir.join("dat")
}

fn file_err(message: impl Into<String>) -> EmueraError {
    EmueraError::File {
        message: message.into(),
    }
}

fn eof_err() -> EmueraError {
    file_err("予期しないセーブデータの終端です")
}

const MSG_OTHER_GAME: &str = "異なるゲームのセーブデータです";
const MSG_VERSION: &str = "セーブデータのバーションが異なります";
const MSG_BROKEN: &str = "セーブデータが壊れています";
const MSG_READ_ERROR: &str = "読み込み中にエラーが発生しました";

// ---------------------------------------------------------------------------------------------
// paths
// ---------------------------------------------------------------------------------------------

fn slot_file_name(slot: i64) -> Result<String, EmueraError> {
    if !(0..=i64::from(i32::MAX)).contains(&slot) {
        return Err(EmueraError::code(format!(
            "セーブデータ番号({slot})が範囲外です"
        )));
    }
    Ok(format!("save{slot:02}.sav"))
}

fn sav_path(base_dir: &Path, config: &Config, slot: i64) -> Result<PathBuf, EmueraError> {
    Ok(resolve_sav_dir(base_dir, config).join(slot_file_name(slot)?))
}

fn global_path(base_dir: &Path, config: &Config) -> PathBuf {
    resolve_sav_dir(base_dir, config).join("global.sav")
}

fn chara_path(base_dir: &Path, name: &str) -> Result<PathBuf, EmueraError> {
    check_dat_filename(name)?;
    Ok(resolve_dat_dir(base_dir).join(format!("chara_{name}.dat")))
}

fn ensure_dir(dir: &Path) -> Result<(), EmueraError> {
    if !dir.is_dir() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// binary format constants
// ---------------------------------------------------------------------------------------------

const BD_HEADER: u64 = 0x0A1A_0A0D_4152_4589;
const BD_VERSION_1808: u32 = 1808;

const T_INT: u8 = 0x00;
const T_INT_ARRAY: u8 = 0x01;
const T_INT_ARRAY_2D: u8 = 0x02;
const T_INT_ARRAY_3D: u8 = 0x03;
const T_STR: u8 = 0x10;
const T_STR_ARRAY: u8 = 0x11;
const T_STR_ARRAY_2D: u8 = 0x12;
const T_STR_ARRAY_3D: u8 = 0x13;
const T_SEPARATOR: u8 = 0xFD;
const T_EOC: u8 = 0xFE;
const T_EOF: u8 = 0xFF;

const EB_BYTE: u8 = 0xCF;
const EB_INT16: u8 = 0xD0;
const EB_INT32: u8 = 0xD1;
const EB_INT64: u8 = 0xD2;
const EB_STRING: u8 = 0xD8;
const EB_EOA1: u8 = 0xE0;
const EB_EOA2: u8 = 0xE1;
const EB_ZERO: u8 = 0xF0;
const EB_ZEROA1: u8 = 0xF1;
const EB_ZEROA2: u8 = 0xF2;
const EB_EOD: u8 = 0xFF;

/// Upper bound of elements of one array read from a file (guards against hostile sizes).
const MAX_ARRAY_ELEMS: usize = 1 << 20;

// ---------------------------------------------------------------------------------------------
// generic element handling
// ---------------------------------------------------------------------------------------------

trait Elem: Clone + Default {
    fn is_zero(&self) -> bool;
    fn put(&self, w: &mut BinWriter);
    fn get(r: &mut BinReader<'_>, b: u8) -> Result<Self, EmueraError>;
}

impl Elem for i64 {
    fn is_zero(&self) -> bool {
        *self == 0
    }

    fn put(&self, w: &mut BinWriter) {
        w.m_int(*self);
    }

    fn get(r: &mut BinReader<'_>, b: u8) -> Result<Self, EmueraError> {
        r.int_from_first_byte(b)
    }
}

impl Elem for Option<String> {
    fn is_zero(&self) -> bool {
        self.as_deref().is_none_or(str::is_empty)
    }

    fn put(&self, w: &mut BinWriter) {
        w.u8(EB_STRING);
        w.string(self.as_deref().unwrap_or(""));
    }

    fn get(r: &mut BinReader<'_>, b: u8) -> Result<Self, EmueraError> {
        if b == EB_STRING {
            Ok(norm_str(r.string()?))
        } else {
            Err(file_err("バイナリデータの異常"))
        }
    }
}

fn norm_str(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

/// A value to be written with its variable key.
enum SaveVal<'a> {
    Int(i64),
    Str(&'a str),
    I1(&'a [i64]),
    I2(usize, usize, &'a [i64]),
    I3(usize, usize, usize, &'a [i64]),
    S1(&'a [Option<String>]),
    S2(usize, usize, &'a [Option<String>]),
    S3(usize, usize, usize, &'a [Option<String>]),
}

/// A destination of a read value.
enum LoadTarget<'a> {
    Int(&'a mut i64),
    Str(&'a mut Option<String>),
    I1(&'a mut [i64]),
    I2(usize, usize, &'a mut [i64]),
    I3(usize, usize, usize, &'a mut [i64]),
    S1(&'a mut [Option<String>]),
    S2(usize, usize, &'a mut [Option<String>]),
    S3(usize, usize, usize, &'a mut [Option<String>]),
}

fn copy1<T: Clone + Default>(dst: &mut [T], src: &[T]) {
    for (i, d) in dst.iter_mut().enumerate() {
        *d = src.get(i).cloned().unwrap_or_default();
    }
}

fn copy2<T: Clone + Default>(dst: &mut [T], dd: (usize, usize), src: &[T], sd: (usize, usize)) {
    for x in 0..dd.0 {
        for y in 0..dd.1 {
            dst[x * dd.1 + y] = if x < sd.0 && y < sd.1 {
                src[x * sd.1 + y].clone()
            } else {
                T::default()
            };
        }
    }
}

fn copy3<T: Clone + Default>(
    dst: &mut [T],
    dd: (usize, usize, usize),
    src: &[T],
    sd: (usize, usize, usize),
) {
    for x in 0..dd.0 {
        for y in 0..dd.1 {
            for z in 0..dd.2 {
                dst[(x * dd.1 + y) * dd.2 + z] = if x < sd.0 && y < sd.1 && z < sd.2 {
                    src[(x * sd.1 + y) * sd.2 + z].clone()
                } else {
                    T::default()
                };
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// binary writer
// ---------------------------------------------------------------------------------------------

struct BinWriter {
    buf: Vec<u8>,
}

impl BinWriter {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// `BinaryWriter.Write(string)`: 7-bit encoded byte length followed by UTF-16LE data.
    fn string(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut len = units.len() * 2;
        loop {
            let b = (len & 0x7F) as u8;
            len >>= 7;
            if len != 0 {
                self.buf.push(b | 0x80);
            } else {
                self.buf.push(b);
                break;
            }
        }
        for u in units {
            self.buf.extend_from_slice(&u.to_le_bytes());
        }
    }

    fn header(&mut self) {
        self.buf.extend_from_slice(&BD_HEADER.to_le_bytes());
        self.buf.extend_from_slice(&BD_VERSION_1808.to_le_bytes());
        self.buf.extend_from_slice(&0u32.to_le_bytes());
    }

    fn file_type(&mut self, t: EraSaveFileType) {
        self.u8(t.to_byte());
    }

    /// System integer: not compressed.
    fn int64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn m_int(&mut self, v: i64) {
        if (0..=i64::from(EB_BYTE)).contains(&v) {
            self.u8(v as u8);
        } else if let Ok(x) = i16::try_from(v) {
            self.u8(EB_INT16);
            self.buf.extend_from_slice(&x.to_le_bytes());
        } else if let Ok(x) = i32::try_from(v) {
            self.u8(EB_INT32);
            self.buf.extend_from_slice(&x.to_le_bytes());
        } else {
            self.u8(EB_INT64);
            self.buf.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn arr1<T: Elem>(&mut self, a: &[T]) {
        self.i32(a.len() as i32);
        let mut zero = 0i64;
        for v in a {
            if v.is_zero() {
                zero += 1;
            } else {
                if zero > 0 {
                    self.u8(EB_ZERO);
                    self.m_int(zero);
                    zero = 0;
                }
                v.put(self);
            }
        }
        self.u8(EB_EOD);
    }

    fn arr2<T: Elem>(&mut self, d0: usize, d1: usize, a: &[T]) {
        self.i32(d0 as i32);
        self.i32(d1 as i32);
        let mut zero = 0i64;
        let mut all_zero = 0i64;
        for x in 0..d0 {
            for y in 0..d1 {
                let v = &a[x * d1 + y];
                if v.is_zero() {
                    zero += 1;
                } else {
                    if all_zero > 0 {
                        self.u8(EB_ZEROA1);
                        self.m_int(all_zero);
                        all_zero = 0;
                    }
                    if zero > 0 {
                        self.u8(EB_ZERO);
                        self.m_int(zero);
                        zero = 0;
                    }
                    v.put(self);
                }
            }
            if zero == d1 as i64 {
                all_zero += 1;
            } else {
                self.u8(EB_EOA1);
            }
            zero = 0;
        }
        self.u8(EB_EOD);
    }

    fn arr3<T: Elem>(&mut self, d0: usize, d1: usize, d2: usize, a: &[T]) {
        self.i32(d0 as i32);
        self.i32(d1 as i32);
        self.i32(d2 as i32);
        let mut zero = 0i64;
        let mut all_zero = 0i64;
        let mut all_zero_2d = 0i64;
        for x in 0..d0 {
            for y in 0..d1 {
                for z in 0..d2 {
                    let v = &a[(x * d1 + y) * d2 + z];
                    if v.is_zero() {
                        zero += 1;
                    } else {
                        if all_zero_2d > 0 {
                            self.u8(EB_ZEROA2);
                            self.m_int(all_zero_2d);
                            all_zero_2d = 0;
                        }
                        if all_zero > 0 {
                            self.u8(EB_ZEROA1);
                            self.m_int(all_zero);
                            all_zero = 0;
                        }
                        if zero > 0 {
                            self.u8(EB_ZERO);
                            self.m_int(zero);
                            zero = 0;
                        }
                        v.put(self);
                    }
                }
                if zero == d2 as i64 {
                    all_zero += 1;
                } else {
                    self.u8(EB_EOA1);
                }
                zero = 0;
            }
            if all_zero == d1 as i64 {
                all_zero_2d += 1;
            } else {
                self.u8(EB_EOA2);
            }
            all_zero = 0;
        }
        self.u8(EB_EOD);
    }

    fn with_key(&mut self, key: &str, v: &SaveVal<'_>) {
        match v {
            SaveVal::Int(x) => {
                self.u8(T_INT);
                self.string(key);
                self.m_int(*x);
            }
            SaveVal::Str(s) => {
                self.u8(T_STR);
                self.string(key);
                self.string(s);
            }
            SaveVal::I1(a) => {
                self.u8(T_INT_ARRAY);
                self.string(key);
                self.arr1(a);
            }
            SaveVal::I2(d0, d1, a) => {
                self.u8(T_INT_ARRAY_2D);
                self.string(key);
                self.arr2(*d0, *d1, a);
            }
            SaveVal::I3(d0, d1, d2, a) => {
                self.u8(T_INT_ARRAY_3D);
                self.string(key);
                self.arr3(*d0, *d1, *d2, a);
            }
            SaveVal::S1(a) => {
                self.u8(T_STR_ARRAY);
                self.string(key);
                self.arr1(a);
            }
            SaveVal::S2(d0, d1, a) => {
                self.u8(T_STR_ARRAY_2D);
                self.string(key);
                self.arr2(*d0, *d1, a);
            }
            SaveVal::S3(d0, d1, d2, a) => {
                self.u8(T_STR_ARRAY_3D);
                self.string(key);
                self.arr3(*d0, *d1, *d2, a);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// binary reader
// ---------------------------------------------------------------------------------------------

struct BinReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    /// `EraBinaryDataReader.CreateReader`: `None` when the data is not a 1808 binary file.
    fn create(buf: &'a [u8]) -> Option<Self> {
        if buf.len() < 16 {
            return None;
        }
        let mut r = Self { buf, pos: 0 };
        let header = r.u64().ok()?;
        if header != BD_HEADER {
            return None;
        }
        let version = r.u32().ok()?;
        let count = r.u32().ok()? as usize;
        for _ in 0..count {
            r.u32().ok()?;
        }
        (version == BD_VERSION_1808).then_some(r)
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], EmueraError> {
        let end = self.pos.checked_add(n).ok_or_else(eof_err)?;
        let s = self.buf.get(self.pos..end).ok_or_else(eof_err)?;
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, EmueraError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, EmueraError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }

    fn u64(&mut self) -> Result<u64, EmueraError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }

    fn i16(&mut self) -> Result<i16, EmueraError> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().expect("2 bytes")))
    }

    fn i32(&mut self) -> Result<i32, EmueraError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }

    fn i64(&mut self) -> Result<i64, EmueraError> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }

    fn string(&mut self) -> Result<String, EmueraError> {
        let mut len = 0usize;
        let mut shift = 0u32;
        loop {
            let b = self.u8()?;
            len |= usize::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return Err(file_err("バイナリデータの異常"));
            }
        }
        if !len.is_multiple_of(2) {
            return Err(file_err("バイナリデータの異常"));
        }
        let bytes = self.take(len)?;
        #[allow(clippy::chunks_exact_to_as_chunks)]
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }

    fn file_type(&mut self) -> Result<EraSaveFileType, EmueraError> {
        EraSaveFileType::from_byte(self.u8()?).ok_or_else(|| file_err("ファイルデータ型異常"))
    }

    fn int_from_first_byte(&mut self, b: u8) -> Result<i64, EmueraError> {
        match b {
            b if b <= EB_BYTE => Ok(i64::from(b)),
            EB_INT16 => Ok(i64::from(self.i16()?)),
            EB_INT32 => Ok(i64::from(self.i32()?)),
            EB_INT64 => self.i64(),
            _ => Err(file_err("バイナリデータの異常")),
        }
    }

    fn read_int(&mut self) -> Result<i64, EmueraError> {
        let b = self.u8()?;
        self.int_from_first_byte(b)
    }

    fn count(&mut self) -> Result<usize, EmueraError> {
        let n = self.read_int()?;
        usize::try_from(n).map_err(|_| file_err("バイナリデータの異常"))
    }

    fn dim(&mut self) -> Result<usize, EmueraError> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| file_err("バイナリデータの異常"))
    }

    /// `ReadVariableCode`: `(key, type)`; the key is `None` for separators/terminators.
    fn variable_code(&mut self) -> Result<(Option<String>, u8), EmueraError> {
        let t = self.u8()?;
        if matches!(t, T_EOC | T_EOF | T_SEPARATOR) {
            return Ok((None, t));
        }
        Ok((Some(self.string()?), t))
    }

    fn arr1<T: Elem>(&mut self) -> Result<Vec<T>, EmueraError> {
        let n = self.dim()?;
        if n > MAX_ARRAY_ELEMS {
            return Err(file_err("バイナリデータの異常"));
        }
        let mut a = vec![T::default(); n];
        let mut x = 0usize;
        loop {
            let b = self.u8()?;
            if b == EB_EOD {
                break;
            }
            if b == EB_ZERO {
                x = x.saturating_add(self.count()?);
                continue;
            }
            let v = T::get(self, b)?;
            *a.get_mut(x).ok_or_else(|| file_err("バイナリデータの異常"))? = v;
            x += 1;
        }
        Ok(a)
    }

    fn arr2<T: Elem>(&mut self) -> Result<(usize, usize, Vec<T>), EmueraError> {
        let d0 = self.dim()?;
        let d1 = self.dim()?;
        let total = d0
            .checked_mul(d1)
            .filter(|&t| t <= MAX_ARRAY_ELEMS)
            .ok_or_else(|| file_err("バイナリデータの異常"))?;
        let mut a = vec![T::default(); total];
        let (mut x, mut y) = (0usize, 0usize);
        loop {
            let b = self.u8()?;
            match b {
                EB_EOD => break,
                EB_ZEROA1 => {
                    x = x.saturating_add(self.count()?);
                    y = 0;
                }
                EB_EOA1 => {
                    x += 1;
                    y = 0;
                }
                EB_ZERO => y = y.saturating_add(self.count()?),
                _ => {
                    let v = T::get(self, b)?;
                    if x >= d0 || y >= d1 {
                        return Err(file_err("バイナリデータの異常"));
                    }
                    a[x * d1 + y] = v;
                    y += 1;
                }
            }
        }
        Ok((d0, d1, a))
    }

    fn arr3<T: Elem>(&mut self) -> Result<(usize, usize, usize, Vec<T>), EmueraError> {
        let d0 = self.dim()?;
        let d1 = self.dim()?;
        let d2 = self.dim()?;
        let total = d0
            .checked_mul(d1)
            .and_then(|t| t.checked_mul(d2))
            .filter(|&t| t <= MAX_ARRAY_ELEMS)
            .ok_or_else(|| file_err("バイナリデータの異常"))?;
        let mut a = vec![T::default(); total];
        let (mut x, mut y, mut z) = (0usize, 0usize, 0usize);
        loop {
            let b = self.u8()?;
            match b {
                EB_EOD => break,
                EB_ZEROA2 => {
                    x = x.saturating_add(self.count()?);
                    y = 0;
                    z = 0;
                }
                EB_EOA2 => {
                    x += 1;
                    y = 0;
                    z = 0;
                }
                EB_ZEROA1 => {
                    y = y.saturating_add(self.count()?);
                    z = 0;
                }
                EB_EOA1 => {
                    y += 1;
                    z = 0;
                }
                EB_ZERO => z = z.saturating_add(self.count()?),
                _ => {
                    let v = T::get(self, b)?;
                    if x >= d0 || y >= d1 || z >= d2 {
                        return Err(file_err("バイナリデータの異常"));
                    }
                    a[(x * d1 + y) * d2 + z] = v;
                    z += 1;
                }
            }
        }
        Ok((d0, d1, d2, a))
    }

    /// Reads one value of type `ty`; stores it into `target` when the shapes match, otherwise the
    /// value is read and discarded.
    fn read_value(&mut self, ty: u8, target: Option<LoadTarget<'_>>) -> Result<(), EmueraError> {
        match ty {
            T_INT => {
                let v = self.read_int()?;
                if let Some(LoadTarget::Int(t)) = target {
                    *t = v;
                }
            }
            T_STR => {
                let s = self.string()?;
                if let Some(LoadTarget::Str(t)) = target {
                    *t = norm_str(s);
                }
            }
            T_INT_ARRAY => {
                let a = self.arr1::<i64>()?;
                if let Some(LoadTarget::I1(t)) = target {
                    copy1(t, &a);
                }
            }
            T_INT_ARRAY_2D => {
                let (d0, d1, a) = self.arr2::<i64>()?;
                if let Some(LoadTarget::I2(t0, t1, t)) = target {
                    copy2(t, (t0, t1), &a, (d0, d1));
                }
            }
            T_INT_ARRAY_3D => {
                let (d0, d1, d2, a) = self.arr3::<i64>()?;
                if let Some(LoadTarget::I3(t0, t1, t2, t)) = target {
                    copy3(t, (t0, t1, t2), &a, (d0, d1, d2));
                }
            }
            T_STR_ARRAY => {
                let a = self.arr1::<Option<String>>()?;
                if let Some(LoadTarget::S1(t)) = target {
                    copy1(t, &a);
                }
            }
            T_STR_ARRAY_2D => {
                let (d0, d1, a) = self.arr2::<Option<String>>()?;
                if let Some(LoadTarget::S2(t0, t1, t)) = target {
                    copy2(t, (t0, t1), &a, (d0, d1));
                }
            }
            T_STR_ARRAY_3D => {
                let (d0, d1, d2, a) = self.arr3::<Option<String>>()?;
                if let Some(LoadTarget::S3(t0, t1, t2, t)) = target {
                    copy3(t, (t0, t1, t2), &a, (d0, d1, d2));
                }
            }
            _ => return Err(file_err("データ異常")),
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// variable <-> SaveVal / LoadTarget bridges
// ---------------------------------------------------------------------------------------------

fn builtin_save_val(vars: &VariableData, code: VariableCode) -> Option<SaveVal<'_>> {
    let slot = code.slot_index();
    match (code.is_int(), code.dimensions()) {
        (true, 0) => vars.data_integer.get(slot).map(|v| SaveVal::Int(*v)),
        (false, 0) => vars
            .data_string
            .get(slot)?
            .as_deref()
            .map(SaveVal::Str),
        (true, 1) => vars.data_integer_array.get(slot).map(|a| SaveVal::I1(a)),
        (false, 1) => vars.data_string_array.get(slot).map(|a| SaveVal::S1(a)),
        (true, 2) => vars
            .data_integer_array_2d
            .get(slot)
            .map(|a| SaveVal::I2(a.d0, a.d1, &a.data)),
        (false, 2) => vars
            .data_string_array_2d
            .get(slot)
            .map(|a| SaveVal::S2(a.d0, a.d1, &a.data)),
        (true, 3) => vars
            .data_integer_array_3d
            .get(slot)
            .map(|a| SaveVal::I3(a.d0, a.d1, a.d2, &a.data)),
        (false, 3) => vars
            .data_string_array_3d
            .get(slot)
            .map(|a| SaveVal::S3(a.d0, a.d1, a.d2, &a.data)),
        _ => None,
    }
}

fn builtin_target(vars: &mut VariableData, code: VariableCode) -> Option<LoadTarget<'_>> {
    let slot = code.slot_index();
    match (code.is_int(), code.dimensions()) {
        (true, 0) => vars.data_integer.get_mut(slot).map(LoadTarget::Int),
        (false, 0) => vars.data_string.get_mut(slot).map(LoadTarget::Str),
        (true, 1) => vars
            .data_integer_array
            .get_mut(slot)
            .map(|a| LoadTarget::I1(a.as_mut_slice())),
        (false, 1) => vars
            .data_string_array
            .get_mut(slot)
            .map(|a| LoadTarget::S1(a.as_mut_slice())),
        (true, 2) => vars
            .data_integer_array_2d
            .get_mut(slot)
            .map(|a| LoadTarget::I2(a.d0, a.d1, a.data.as_mut_slice())),
        (false, 2) => vars
            .data_string_array_2d
            .get_mut(slot)
            .map(|a| LoadTarget::S2(a.d0, a.d1, a.data.as_mut_slice())),
        (true, 3) => vars
            .data_integer_array_3d
            .get_mut(slot)
            .map(|a| LoadTarget::I3(a.d0, a.d1, a.d2, a.data.as_mut_slice())),
        (false, 3) => vars
            .data_string_array_3d
            .get_mut(slot)
            .map(|a| LoadTarget::S3(a.d0, a.d1, a.d2, a.data.as_mut_slice())),
        _ => None,
    }
}

fn chara_save_val(ch: &CharacterData, code: VariableCode) -> Option<SaveVal<'_>> {
    let slot = code.slot_index();
    match (code.is_int(), code.dimensions()) {
        (true, 0) => ch.data_integer.get(slot).map(|v| SaveVal::Int(*v)),
        (false, 0) => ch.data_string.get(slot)?.as_deref().map(SaveVal::Str),
        (true, 1) => ch.data_integer_array.get(slot).map(|a| SaveVal::I1(a)),
        (false, 1) => ch.data_string_array.get(slot).map(|a| SaveVal::S1(a)),
        (true, 2) => ch
            .data_integer_array_2d
            .get(slot)
            .map(|a| SaveVal::I2(a.d0, a.d1, &a.data)),
        (false, 2) => ch
            .data_string_array_2d
            .get(slot)
            .map(|a| SaveVal::S2(a.d0, a.d1, &a.data)),
        _ => None,
    }
}

fn chara_target(ch: &mut CharacterData, code: VariableCode) -> Option<LoadTarget<'_>> {
    let slot = code.slot_index();
    match (code.is_int(), code.dimensions()) {
        (true, 0) => ch.data_integer.get_mut(slot).map(LoadTarget::Int),
        (false, 0) => ch.data_string.get_mut(slot).map(LoadTarget::Str),
        (true, 1) => ch
            .data_integer_array
            .get_mut(slot)
            .map(|a| LoadTarget::I1(a.as_mut_slice())),
        (false, 1) => ch
            .data_string_array
            .get_mut(slot)
            .map(|a| LoadTarget::S1(a.as_mut_slice())),
        (true, 2) => ch
            .data_integer_array_2d
            .get_mut(slot)
            .map(|a| LoadTarget::I2(a.d0, a.d1, a.data.as_mut_slice())),
        (false, 2) => ch
            .data_string_array_2d
            .get_mut(slot)
            .map(|a| LoadTarget::S2(a.d0, a.d1, a.data.as_mut_slice())),
        _ => None,
    }
}

fn storage_save_val(st: &UserDefinedVarStorage) -> SaveVal<'_> {
    match st {
        UserDefinedVarStorage::Int1D(a) => SaveVal::I1(a),
        UserDefinedVarStorage::Int2D(a) => SaveVal::I2(a.d0, a.d1, &a.data),
        UserDefinedVarStorage::Int3D(a) => SaveVal::I3(a.d0, a.d1, a.d2, &a.data),
        UserDefinedVarStorage::Str1D(a) => SaveVal::S1(a),
        UserDefinedVarStorage::Str2D(a) => SaveVal::S2(a.d0, a.d1, &a.data),
        UserDefinedVarStorage::Str3D(a) => SaveVal::S3(a.d0, a.d1, a.d2, &a.data),
    }
}

fn storage_target(st: &mut UserDefinedVarStorage) -> LoadTarget<'_> {
    match st {
        UserDefinedVarStorage::Int1D(a) => LoadTarget::I1(a.as_mut_slice()),
        UserDefinedVarStorage::Int2D(a) => LoadTarget::I2(a.d0, a.d1, a.data.as_mut_slice()),
        UserDefinedVarStorage::Int3D(a) => {
            LoadTarget::I3(a.d0, a.d1, a.d2, a.data.as_mut_slice())
        }
        UserDefinedVarStorage::Str1D(a) => LoadTarget::S1(a.as_mut_slice()),
        UserDefinedVarStorage::Str2D(a) => LoadTarget::S2(a.d0, a.d1, a.data.as_mut_slice()),
        UserDefinedVarStorage::Str3D(a) => {
            LoadTarget::S3(a.d0, a.d1, a.d2, a.data.as_mut_slice())
        }
    }
}

fn chara_arr_save_val(arr: &UserDefCharaArray) -> SaveVal<'_> {
    match arr {
        UserDefCharaArray::Int1D(a) => SaveVal::I1(a),
        UserDefCharaArray::Int2D(a) => SaveVal::I2(a.d0, a.d1, &a.data),
        UserDefCharaArray::Str1D(a) => SaveVal::S1(a),
        UserDefCharaArray::Str2D(a) => SaveVal::S2(a.d0, a.d1, &a.data),
    }
}

fn chara_arr_target(arr: &mut UserDefCharaArray) -> LoadTarget<'_> {
    match arr {
        UserDefCharaArray::Int1D(a) => LoadTarget::I1(a.as_mut_slice()),
        UserDefCharaArray::Int2D(a) => LoadTarget::I2(a.d0, a.d1, a.data.as_mut_slice()),
        UserDefCharaArray::Str1D(a) => LoadTarget::S1(a.as_mut_slice()),
        UserDefCharaArray::Str2D(a) => LoadTarget::S2(a.d0, a.d1, a.data.as_mut_slice()),
    }
}

fn user_var_saved(def: &UserDefinedVarDef, global: bool) -> bool {
    def.is_savedata && !def.chara_data && def.is_global == global && !def.is_const && !def.is_ref
}

/// Non-character savedata variables in file order (`SaveToStreamBinary` / `SaveGlobalToStreamBinary`).
fn collect_vars(vars: &VariableData, global: bool) -> Vec<(String, SaveVal<'_>)> {
    let mut out = Vec::new();
    for code in VariableCode::all_defined() {
        if !code.is_savedata() || code.is_chara() || code.is_global() != global {
            continue;
        }
        if let Some(v) = builtin_save_val(vars, code) {
            out.push((code.canonical_name().to_string(), v));
        }
    }
    for def in &vars.user_def_defs {
        if !user_var_saved(def, global) {
            continue;
        }
        if let Some(st) = vars.user_def_storage.get(&def.name) {
            out.push((def.name.clone(), storage_save_val(st)));
        }
    }
    out
}

fn write_chara_binary(w: &mut BinWriter, ch: &CharacterData, vars: &VariableData) {
    for code in VariableCode::all_defined() {
        if !code.is_savedata() || !code.is_chara() || code.is_global() {
            continue;
        }
        if let Some(v) = chara_save_val(ch, code) {
            w.with_key(code.canonical_name(), &v);
        }
    }
    if !ch.user_def_vars.is_empty() {
        w.u8(T_SEPARATOR);
        for (slot, def) in vars.user_def_chara_defs.iter().enumerate() {
            if !def.is_savedata || !def.chara_data || def.is_global {
                continue;
            }
            if let Some(arr) = ch.user_def_vars.get(slot) {
                w.with_key(&def.name, &chara_arr_save_val(arr));
            }
        }
    }
    w.u8(T_EOC);
}

fn resolve(idents: &IdentifierDictionary, name: &str) -> Option<ResolvedVariable> {
    idents.resolve_variable(name, None, None).ok().flatten()
}

/// `LoadVariableBinary`: reads one non-character variable; `false` at the file terminator.
fn load_variable_binary(
    r: &mut BinReader<'_>,
    idents: &IdentifierDictionary,
    vars: &mut VariableData,
) -> Result<bool, EmueraError> {
    let (key, ty) = r.variable_code()?;
    if ty == T_EOF {
        return Ok(false);
    }
    if key.is_none() {
        // separator / end-of-character marker inside non-character data
        return Err(file_err("データ異常"));
    }
    let resolved = key.as_deref().and_then(|k| resolve(idents, k));
    match resolved {
        Some(ResolvedVariable::Builtin(code))
            if !code.is_chara()
                && !code.is_const()
                && !code.is_local()
                && !code.is_calc()
                && code.is_savedata() =>
        {
            let target = builtin_target(vars, code);
            r.read_value(ty, target)?;
        }
        Some(ResolvedVariable::UserGlobal(def)) if !def.is_const && def.is_savedata => {
            let target = vars.user_def_storage.get_mut(&def.name).map(storage_target);
            r.read_value(ty, target)?;
        }
        _ => r.read_value(ty, None)?,
    }
    Ok(true)
}

fn load_chara_binary(
    r: &mut BinReader<'_>,
    idents: &IdentifierDictionary,
    ch: &mut CharacterData,
    vars_chara_defs: &[UserDefinedVarDef],
) -> Result<(), EmueraError> {
    let mut user_section = false;
    loop {
        let (key, ty) = r.variable_code()?;
        match ty {
            T_SEPARATOR => {
                user_section = true;
                continue;
            }
            T_EOF | T_EOC => return Ok(()),
            _ => {}
        }
        let resolved = key.as_deref().and_then(|k| resolve(idents, k));
        if user_section {
            let slot = match resolved {
                Some(ResolvedVariable::UserChara { slot, def })
                    if def.is_savedata && !def.is_global =>
                {
                    Some(slot)
                }
                _ => None,
            };
            let _ = vars_chara_defs;
            let target = slot
                .and_then(|s| ch.user_def_vars.get_mut(s))
                .map(chara_arr_target);
            r.read_value(ty, target)?;
        } else {
            let target = match resolved {
                Some(ResolvedVariable::Builtin(code)) if code.is_chara() => {
                    chara_target(ch, code)
                }
                _ => None,
            };
            r.read_value(ty, target)?;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// text format: reader
// ---------------------------------------------------------------------------------------------

const FINISHER: &str = "__FINISHED";
const EMU_SEPARATOR: &str = "__EMU_SEPARATOR__";
const EMU_1808_START: &str = "__EMUERA_1808_STRAT__";

fn emu_start_version(line: &str) -> Option<i32> {
    match line {
        "__EMUERA_STRAT__" => Some(1700),
        "__EMUERA_1708_STRAT__" => Some(1708),
        "__EMUERA_1729_STRAT__" => Some(1729),
        "__EMUERA_1803_STRAT__" => Some(1803),
        EMU_1808_START => Some(1808),
        _ => None,
    }
}

struct TextReader {
    lines: Vec<String>,
    pos: usize,
    emu_version: i32,
}

type IntLists = HashMap<String, Vec<i64>>;
type StrLists = HashMap<String, Vec<String>>;
type Int2D = HashMap<String, Vec<Vec<i64>>>;
type Int3D = HashMap<String, Vec<Vec<Vec<i64>>>>;

impl TextReader {
    fn new(bytes: &[u8], config: &Config) -> Self {
        let has_bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF])
            || bytes.starts_with(&[0xFF, 0xFE])
            || bytes.starts_with(&[0xFE, 0xFF]);
        let text = if !has_bom && config.system_save_in_utf8 {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            decode_era_bytes(bytes, config.use_language)
        };
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut lines: Vec<String> = normalized.split('\n').map(str::to_string).collect();
        if lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Self {
            lines,
            pos: 0,
            emu_version: -1,
        }
    }

    fn next_line(&mut self) -> Option<&str> {
        let l = self.lines.get(self.pos)?;
        self.pos += 1;
        Some(l.as_str())
    }

    fn read_string(&mut self) -> Result<String, EmueraError> {
        self.next_line()
            .map(str::to_string)
            .ok_or_else(|| file_err("読み取るべき文字列がありません"))
    }

    fn read_i64(&mut self) -> Result<i64, EmueraError> {
        let s = self
            .next_line()
            .ok_or_else(|| file_err("読み取るべき数値がありません"))?;
        parse_i64(s).ok_or_else(|| file_err("数値として認識できません"))
    }

    fn read_i64_array(&mut self, array: &mut [i64]) -> Result<(), EmueraError> {
        let mut i = 0usize;
        loop {
            let s = self.next_line().ok_or_else(eof_err)?;
            if s == FINISHER {
                break;
            }
            if i < array.len() {
                array[i] = parse_i64(s).ok_or_else(|| file_err("数値として認識できません"))?;
            }
            i += 1;
        }
        for v in array.iter_mut().skip(i) {
            *v = 0;
        }
        Ok(())
    }

    fn read_str_array(&mut self, array: &mut [Option<String>]) -> Result<(), EmueraError> {
        let mut i = 0usize;
        loop {
            let s = self.next_line().ok_or_else(eof_err)?;
            if s == FINISHER {
                break;
            }
            if i < array.len() {
                array[i] = norm_str(s.to_string());
            }
            i += 1;
        }
        for v in array.iter_mut().skip(i) {
            *v = None;
        }
        Ok(())
    }

    fn seek_emu_start(&mut self) -> bool {
        while let Some(l) = self.next_line() {
            if let Some(v) = emu_start_version(l) {
                self.emu_version = v;
                return true;
            }
        }
        false
    }

    /// `key:value` lines until the separator (`ReadStringExtended` / `ReadInt64Extended`).
    fn read_scalars(&mut self) -> Result<Vec<(String, String)>, EmueraError> {
        let mut out = Vec::new();
        loop {
            let s = self.next_line().ok_or_else(eof_err)?;
            if s == FINISHER {
                return Err(file_err("セーブデータの形式が不正です"));
            }
            if s == EMU_SEPARATOR {
                return Ok(out);
            }
            let Some(idx) = s.find(':') else {
                return Err(file_err("セーブデータの形式が不正です"));
            };
            out.push((s[..idx].to_string(), s[idx + 1..].to_string()));
        }
    }

    fn read_str_scalars(&mut self) -> Result<HashMap<String, String>, EmueraError> {
        let mut m = HashMap::new();
        for (k, v) in self.read_scalars()? {
            m.entry(k).or_insert(v);
        }
        Ok(m)
    }

    fn read_int_scalars(&mut self) -> Result<HashMap<String, i64>, EmueraError> {
        let mut m = HashMap::new();
        for (k, v) in self.read_scalars()? {
            let n = parse_i64(&v).ok_or_else(|| file_err("数値として認識できません"))?;
            m.entry(k).or_insert(n);
        }
        Ok(m)
    }

    /// Generic `key / values.. / __FINISHED` groups until the separator.
    fn read_lists(&mut self, is_int: bool) -> Result<(IntLists, StrLists), EmueraError> {
        let mut ints = IntLists::new();
        let mut strs = StrLists::new();
        loop {
            let key = self.next_line().ok_or_else(eof_err)?.to_string();
            if key == FINISHER {
                return Err(file_err("セーブデータの形式が不正です"));
            }
            if key == EMU_SEPARATOR {
                return Ok((ints, strs));
            }
            let mut iv = Vec::new();
            let mut sv = Vec::new();
            loop {
                let s = self.next_line().ok_or_else(eof_err)?;
                if s == EMU_SEPARATOR {
                    return Err(file_err("セーブデータの形式が不正です"));
                }
                if s == FINISHER {
                    break;
                }
                if is_int {
                    iv.push(parse_i64(s).ok_or_else(|| file_err("数値として認識できません"))?);
                } else {
                    sv.push(s.to_string());
                }
            }
            if is_int {
                ints.entry(key).or_insert(iv);
            } else {
                strs.entry(key).or_insert(sv);
            }
        }
    }

    fn read_int_lists(&mut self) -> Result<IntLists, EmueraError> {
        Ok(self.read_lists(true)?.0)
    }

    fn read_str_lists(&mut self) -> Result<StrLists, EmueraError> {
        Ok(self.read_lists(false)?.1)
    }

    fn parse_row(s: &str) -> Result<Vec<i64>, EmueraError> {
        if s.is_empty() {
            return Ok(Vec::new());
        }
        s.split(',')
            .map(|t| {
                parse_i64(t).ok_or_else(|| file_err(format!("{t}は数値として認識できません")))
            })
            .collect()
    }

    fn read_int_2d(&mut self) -> Result<Int2D, EmueraError> {
        let mut ret = Int2D::new();
        if self.emu_version < 1708 {
            return Ok(ret);
        }
        loop {
            let key = self.next_line().ok_or_else(eof_err)?.to_string();
            if key == FINISHER {
                return Err(file_err("セーブデータの形式が不正です"));
            }
            if key == EMU_SEPARATOR {
                return Ok(ret);
            }
            let mut rows = Vec::new();
            loop {
                let s = self.next_line().ok_or_else(eof_err)?;
                if s == EMU_SEPARATOR {
                    return Err(file_err("セーブデータの形式が不正です"));
                }
                if s == FINISHER {
                    break;
                }
                rows.push(Self::parse_row(s)?);
            }
            ret.entry(key).or_insert(rows);
        }
    }

    fn read_str_2d(&mut self) -> Result<(), EmueraError> {
        if self.emu_version < 1708 {
            return Ok(());
        }
        let s = self.next_line().ok_or_else(eof_err)?;
        if s == FINISHER {
            Err(file_err("セーブデータの形式が不正です"))
        } else if s == EMU_SEPARATOR {
            Ok(())
        } else {
            Err(file_err("StringArray2Dのロードには対応していません"))
        }
    }

    fn read_int_3d(&mut self) -> Result<Int3D, EmueraError> {
        let mut ret = Int3D::new();
        if self.emu_version < 1729 {
            return Ok(ret);
        }
        loop {
            let key = self.next_line().ok_or_else(eof_err)?.to_string();
            if key == FINISHER {
                return Err(file_err("セーブデータの形式が不正です"));
            }
            if key == EMU_SEPARATOR {
                return Ok(ret);
            }
            let mut planes = Vec::new();
            loop {
                let s = self.next_line().ok_or_else(eof_err)?.to_string();
                if s == EMU_SEPARATOR {
                    return Err(file_err("セーブデータの形式が不正です"));
                }
                if s == FINISHER {
                    break;
                }
                if s.contains('{') {
                    let mut rows = Vec::new();
                    loop {
                        let l = self.next_line().ok_or_else(eof_err)?;
                        if l == "}" {
                            break;
                        }
                        rows.push(Self::parse_row(l)?);
                    }
                    planes.push(rows);
                }
            }
            ret.entry(key).or_insert(planes);
        }
    }

    fn read_str_3d(&mut self) -> Result<(), EmueraError> {
        if self.emu_version < 1729 {
            return Ok(());
        }
        let s = self.next_line().ok_or_else(eof_err)?;
        if s == FINISHER {
            Err(file_err("セーブデータの形式が不正です"))
        } else if s == EMU_SEPARATOR {
            Ok(())
        } else {
            Err(file_err("StringArray2Dのロードには対応していません"))
        }
    }
}

/// `Int64.TryParse` (culture-invariant, optional sign, surrounding whitespace allowed).
fn parse_i64(s: &str) -> Option<i64> {
    s.trim().parse::<i64>().ok()
}

// ---------------------------------------------------------------------------------------------
// text format: writer
// ---------------------------------------------------------------------------------------------

struct TextWriter {
    out: String,
}

impl TextWriter {
    fn new() -> Self {
        Self { out: String::new() }
    }

    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push_str("\r\n");
    }

    fn int(&mut self, v: i64) {
        self.line(&v.to_string());
    }

    fn int_array(&mut self, a: &[i64]) {
        let count = a.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1);
        for v in &a[..count] {
            self.line(&v.to_string());
        }
        self.line(FINISHER);
    }

    fn str_array(&mut self, a: &[Option<String>]) {
        let count = a
            .iter()
            .rposition(|v| v.as_deref().is_some_and(|s| !s.is_empty()))
            .map_or(0, |i| i + 1);
        for v in &a[..count] {
            self.line(v.as_deref().unwrap_or(""));
        }
        self.line(FINISHER);
    }

    fn separator(&mut self) {
        self.line(EMU_SEPARATOR);
    }

    fn ext_int(&mut self, key: &str, v: i64) {
        if v != 0 {
            self.line(&format!("{key}:{v}"));
        }
    }

    fn ext_str(&mut self, key: &str, v: Option<&str>) {
        if let Some(s) = v.filter(|s| !s.is_empty()) {
            self.line(&format!("{key}:{s}"));
        }
    }

    fn ext_int_array(&mut self, key: &str, a: &[i64]) {
        let count = a.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1);
        if count == 0 {
            return;
        }
        self.line(key);
        self.int_array(a);
    }

    fn ext_str_array(&mut self, key: &str, a: &[Option<String>]) {
        if !a.iter().any(|v| v.as_deref().is_some_and(|s| !s.is_empty())) {
            return;
        }
        self.line(key);
        self.str_array(a);
    }

    fn ext_int_2d(&mut self, key: &str, d0: usize, d1: usize, a: &[i64]) {
        let mut count_x = 0usize;
        let mut count_y = vec![0usize; d0];
        for x in 0..d0 {
            for y in 0..d1 {
                if a[x * d1 + y] != 0 {
                    count_x = x + 1;
                    count_y[x] = y + 1;
                }
            }
        }
        if count_x == 0 {
            return;
        }
        self.line(key);
        for x in 0..count_x {
            if count_y[x] == 0 {
                self.line("");
                continue;
            }
            let row: Vec<String> = (0..count_y[x]).map(|y| a[x * d1 + y].to_string()).collect();
            self.line(&row.join(","));
        }
        self.line(FINISHER);
    }

    fn ext_int_3d(&mut self, key: &str, d0: usize, d1: usize, d2: usize, a: &[i64]) {
        let mut count_x = 0usize;
        let mut count_y = vec![0usize; d0];
        let mut count_z = vec![0usize; d0 * d1];
        for x in 0..d0 {
            for y in 0..d1 {
                for z in 0..d2 {
                    if a[(x * d1 + y) * d2 + z] != 0 {
                        count_x = x + 1;
                        count_y[x] = y + 1;
                        count_z[x * d1 + y] = z + 1;
                    }
                }
            }
        }
        if count_x == 0 {
            return;
        }
        self.line(key);
        for x in 0..count_x {
            self.line(&format!("{x}{{"));
            if count_y[x] == 0 {
                self.line("}");
                continue;
            }
            for y in 0..count_y[x] {
                let cz = count_z[x * d1 + y];
                if cz == 0 {
                    self.line("");
                    continue;
                }
                let row: Vec<String> = (0..cz)
                    .map(|z| a[(x * d1 + y) * d2 + z].to_string())
                    .collect();
                self.line(&row.join(","));
            }
            self.line("}");
        }
        self.line(FINISHER);
    }
}

// ---------------------------------------------------------------------------------------------
// text format: apply parsed extended values
// ---------------------------------------------------------------------------------------------

fn apply_int_scalar(t: Option<LoadTarget<'_>>, v: i64) {
    if let Some(LoadTarget::Int(d)) = t {
        *d = v;
    }
}

fn apply_str_scalar(t: Option<LoadTarget<'_>>, v: &str) {
    if let Some(LoadTarget::Str(d)) = t {
        *d = norm_str(v.to_string());
    }
}

fn apply_int_list(t: Option<LoadTarget<'_>>, src: &[i64]) {
    if let Some(LoadTarget::I1(d)) = t {
        let n = src.len().min(d.len());
        d[..n].copy_from_slice(&src[..n]);
    }
}

fn apply_str_list(t: Option<LoadTarget<'_>>, src: &[String]) {
    if let Some(LoadTarget::S1(d)) = t {
        for (dst, s) in d.iter_mut().zip(src) {
            *dst = norm_str(s.clone());
        }
    }
}

fn apply_int_2d(t: Option<LoadTarget<'_>>, src: &[Vec<i64>]) {
    if let Some(LoadTarget::I2(d0, d1, d)) = t {
        for (x, row) in src.iter().enumerate().take(d0) {
            for (y, v) in row.iter().enumerate().take(d1) {
                d[x * d1 + y] = *v;
            }
        }
    }
}

fn apply_int_3d(t: Option<LoadTarget<'_>>, src: &[Vec<Vec<i64>>]) {
    if let Some(LoadTarget::I3(d0, d1, d2, d)) = t {
        for (x, plane) in src.iter().enumerate().take(d0) {
            for (y, row) in plane.iter().enumerate().take(d1) {
                for (z, v) in row.iter().enumerate().take(d2) {
                    d[(x * d1 + y) * d2 + z] = *v;
                }
            }
        }
    }
}

/// Index of the user-variable group (`userDefinedSaveVarList[i]`).
fn user_group(def: &UserDefinedVarDef) -> Option<usize> {
    match (def.is_str, def.lengths.len()) {
        (true, 1) => Some(0),
        (false, 1) => Some(1),
        (true, 2) => Some(2),
        (false, 2) => Some(3),
        (true, 3) => Some(4),
        (false, 3) => Some(5),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// text format: character / variable streams
// ---------------------------------------------------------------------------------------------

fn text_write_chara_legacy(w: &mut TextWriter, ch: &CharacterData) {
    for s in ch.data_string.iter().take(COUNT_SAVE_CHARACTER_STRING) {
        w.line(s.as_deref().unwrap_or(""));
    }
    for v in ch.data_integer.iter().take(COUNT_SAVE_CHARACTER_INTEGER) {
        w.int(*v);
    }
    for a in ch.data_integer_array.iter().take(COUNT_SAVE_CHARACTER_INTEGER_ARRAY) {
        w.int_array(a);
    }
    for a in ch.data_string_array.iter().take(COUNT_SAVE_CHARACTER_STRING_ARRAY) {
        w.str_array(a);
    }
}

fn text_read_chara_legacy(r: &mut TextReader, ch: &mut CharacterData) -> Result<(), EmueraError> {
    for s in ch.data_string.iter_mut().take(COUNT_SAVE_CHARACTER_STRING) {
        *s = norm_str(r.read_string()?);
    }
    for v in ch.data_integer.iter_mut().take(COUNT_SAVE_CHARACTER_INTEGER) {
        *v = r.read_i64()?;
    }
    for a in ch
        .data_integer_array
        .iter_mut()
        .take(COUNT_SAVE_CHARACTER_INTEGER_ARRAY)
    {
        r.read_i64_array(a)?;
    }
    for a in ch
        .data_string_array
        .iter_mut()
        .take(COUNT_SAVE_CHARACTER_STRING_ARRAY)
    {
        r.read_str_array(a)?;
    }
    Ok(())
}

fn text_write_chara_ext(w: &mut TextWriter, ch: &CharacterData) {
    for code in ext_save_codes(true, true, 0) {
        let v = ch.data_string.get(code.slot_index()).and_then(|s| s.as_deref());
        w.ext_str(code.canonical_name(), v);
    }
    w.separator();
    for code in ext_save_codes(true, false, 0) {
        let v = ch.data_integer.get(code.slot_index()).copied().unwrap_or(0);
        w.ext_int(code.canonical_name(), v);
    }
    w.separator();
    for code in ext_save_codes(true, true, 1) {
        if let Some(a) = ch.data_string_array.get(code.slot_index()) {
            w.ext_str_array(code.canonical_name(), a);
        }
    }
    w.separator();
    for code in ext_save_codes(true, false, 1) {
        if let Some(a) = ch.data_integer_array.get(code.slot_index()) {
            w.ext_int_array(code.canonical_name(), a);
        }
    }
    w.separator();
    // StringArray2D saving is not implemented by the original either.
    w.separator();
    for code in ext_save_codes(true, false, 2) {
        if let Some(a) = ch.data_integer_array_2d.get(code.slot_index()) {
            w.ext_int_2d(code.canonical_name(), a.d0, a.d1, &a.data);
        }
    }
    w.separator();
}

fn text_read_chara_ext(
    r: &mut TextReader,
    ch: &mut CharacterData,
    old_1802: bool,
) -> Result<(), EmueraError> {
    let strs = r.read_str_scalars()?;
    let ints = r.read_int_scalars()?;
    let str_lists = r.read_str_lists()?;
    let int_lists = r.read_int_lists()?;
    let int_2d = if old_1802 {
        Int2D::new()
    } else {
        r.read_str_2d()?;
        r.read_int_2d()?
    };
    for code in ext_save_codes(true, true, 0) {
        if let Some(v) = strs.get(code.canonical_name()) {
            apply_str_scalar(chara_target(ch, code), v);
        }
    }
    for code in ext_save_codes(true, false, 0) {
        if let Some(v) = ints.get(code.canonical_name()) {
            apply_int_scalar(chara_target(ch, code), *v);
        }
    }
    for code in ext_save_codes(true, true, 1) {
        if let Some(v) = str_lists.get(code.canonical_name()) {
            apply_str_list(chara_target(ch, code), v);
        }
    }
    for code in ext_save_codes(true, false, 1) {
        if let Some(v) = int_lists.get(code.canonical_name()) {
            apply_int_list(chara_target(ch, code), v);
        }
    }
    for code in ext_save_codes(true, false, 2) {
        if let Some(v) = int_2d.get(code.canonical_name()) {
            apply_int_2d(chara_target(ch, code), v);
        }
    }
    Ok(())
}

/// Six sections of user-defined variables (`SaveGlobalToStream1808` / tail of `SaveToStreamExtended`).
fn text_write_user_vars(w: &mut TextWriter, vars: &VariableData, global: bool) {
    for group in 0..6 {
        for def in &vars.user_def_defs {
            if !user_var_saved(def, global) || user_group(def) != Some(group) {
                continue;
            }
            let Some(st) = vars.user_def_storage.get(&def.name) else {
                continue;
            };
            match st {
                UserDefinedVarStorage::Str1D(a) => w.ext_str_array(&def.name, a),
                UserDefinedVarStorage::Int1D(a) => w.ext_int_array(&def.name, a),
                UserDefinedVarStorage::Int2D(a) => w.ext_int_2d(&def.name, a.d0, a.d1, &a.data),
                UserDefinedVarStorage::Int3D(a) => {
                    w.ext_int_3d(&def.name, a.d0, a.d1, a.d2, &a.data);
                }
                // StringArray2D/3D saving is not implemented by the original.
                UserDefinedVarStorage::Str2D(_) | UserDefinedVarStorage::Str3D(_) => {}
            }
        }
        w.separator();
    }
}

fn text_read_user_vars(
    r: &mut TextReader,
    vars: &mut VariableData,
    global: bool,
) -> Result<(), EmueraError> {
    let str_lists = r.read_str_lists()?;
    let int_lists = r.read_int_lists()?;
    r.read_str_2d()?;
    let int_2d = r.read_int_2d()?;
    r.read_str_3d()?;
    let int_3d = r.read_int_3d()?;
    let defs: Vec<UserDefinedVarDef> = vars
        .user_def_defs
        .iter()
        .filter(|d| user_var_saved(d, global))
        .cloned()
        .collect();
    for def in defs {
        let Some(st) = vars.user_def_storage.get_mut(&def.name) else {
            continue;
        };
        match user_group(&def) {
            Some(0) => {
                if let Some(v) = str_lists.get(&def.name) {
                    apply_str_list(Some(storage_target(st)), v);
                }
            }
            Some(1) => {
                if let Some(v) = int_lists.get(&def.name) {
                    apply_int_list(Some(storage_target(st)), v);
                }
            }
            Some(3) => {
                if let Some(v) = int_2d.get(&def.name) {
                    apply_int_2d(Some(storage_target(st)), v);
                }
            }
            Some(5) => {
                if let Some(v) = int_3d.get(&def.name) {
                    apply_int_3d(Some(storage_target(st)), v);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn text_write_vars_legacy(w: &mut TextWriter, vars: &VariableData) {
    for s in vars.data_string.iter().take(COUNT_SAVE_STRING) {
        w.line(s.as_deref().unwrap_or(""));
    }
    for v in vars.data_integer.iter().take(COUNT_SAVE_INTEGER) {
        w.int(*v);
    }
    for a in vars.data_integer_array.iter().take(COUNT_SAVE_INTEGER_ARRAY) {
        w.int_array(a);
    }
    for a in vars.data_string_array.iter().take(COUNT_SAVE_STRING_ARRAY) {
        w.str_array(a);
    }
}

fn text_read_vars_legacy(r: &mut TextReader, vars: &mut VariableData) -> Result<(), EmueraError> {
    for s in vars.data_string.iter_mut().take(COUNT_SAVE_STRING) {
        *s = norm_str(r.read_string()?);
    }
    for v in vars.data_integer.iter_mut().take(COUNT_SAVE_INTEGER) {
        *v = r.read_i64()?;
    }
    for a in vars.data_integer_array.iter_mut().take(COUNT_SAVE_INTEGER_ARRAY) {
        r.read_i64_array(a)?;
    }
    for a in vars.data_string_array.iter_mut().take(COUNT_SAVE_STRING_ARRAY) {
        r.read_str_array(a)?;
    }
    Ok(())
}

fn text_write_vars_ext(w: &mut TextWriter, vars: &VariableData) {
    for code in ext_save_codes(false, true, 0) {
        let v = vars.data_string.get(code.slot_index()).and_then(|s| s.as_deref());
        w.ext_str(code.canonical_name(), v);
    }
    w.separator();
    for code in ext_save_codes(false, false, 0) {
        let v = vars.data_integer.get(code.slot_index()).copied().unwrap_or(0);
        w.ext_int(code.canonical_name(), v);
    }
    w.separator();
    for code in ext_save_codes(false, true, 1) {
        if let Some(a) = vars.data_string_array.get(code.slot_index()) {
            w.ext_str_array(code.canonical_name(), a);
        }
    }
    w.separator();
    for code in ext_save_codes(false, false, 1) {
        if let Some(a) = vars.data_integer_array.get(code.slot_index()) {
            w.ext_int_array(code.canonical_name(), a);
        }
    }
    w.separator();
    // StringArray2D / StringArray3D saving is not implemented by the original.
    w.separator();
    for code in ext_save_codes(false, false, 2) {
        if let Some(a) = vars.data_integer_array_2d.get(code.slot_index()) {
            w.ext_int_2d(code.canonical_name(), a.d0, a.d1, &a.data);
        }
    }
    w.separator();
    w.separator();
    for code in ext_save_codes(false, false, 3) {
        if let Some(a) = vars.data_integer_array_3d.get(code.slot_index()) {
            w.ext_int_3d(code.canonical_name(), a.d0, a.d1, a.d2, &a.data);
        }
    }
    w.separator();
    text_write_user_vars(w, vars, false);
}

fn text_read_vars_ext(r: &mut TextReader, vars: &mut VariableData) -> Result<(), EmueraError> {
    let strs = r.read_str_scalars()?;
    let ints = r.read_int_scalars()?;
    let str_lists = r.read_str_lists()?;
    let int_lists = r.read_int_lists()?;
    r.read_str_2d()?;
    let int_2d = r.read_int_2d()?;
    r.read_str_3d()?;
    let int_3d = r.read_int_3d()?;

    for code in ext_save_codes(false, true, 0) {
        if let Some(v) = strs.get(code.canonical_name()) {
            apply_str_scalar(builtin_target(vars, code), v);
        }
    }
    for code in ext_save_codes(false, false, 0) {
        if let Some(v) = ints.get(code.canonical_name()) {
            apply_int_scalar(builtin_target(vars, code), *v);
        }
    }
    for code in ext_save_codes(false, true, 1) {
        if let Some(v) = str_lists.get(code.canonical_name()) {
            apply_str_list(builtin_target(vars, code), v);
        }
    }
    for code in ext_save_codes(false, false, 1) {
        if let Some(v) = int_lists.get(code.canonical_name()) {
            apply_int_list(builtin_target(vars, code), v);
        }
    }
    for code in ext_save_codes(false, false, 2) {
        if let Some(v) = int_2d.get(code.canonical_name()) {
            apply_int_2d(builtin_target(vars, code), v);
        }
    }
    for code in ext_save_codes(false, false, 3) {
        if let Some(v) = int_3d.get(code.canonical_name()) {
            apply_int_3d(builtin_target(vars, code), v);
        }
    }
    if r.emu_version < 1808 {
        return Ok(());
    }
    text_read_user_vars(r, vars, false)
}

// ---------------------------------------------------------------------------------------------
// whole-file encoders / decoders
// ---------------------------------------------------------------------------------------------

fn encode_normal_binary(vars: &VariableData, text: &str) -> Vec<u8> {
    let gb = &vars.game_base;
    let mut w = BinWriter::new();
    w.header();
    w.file_type(EraSaveFileType::Normal);
    w.int64(gb.unique_code);
    w.int64(gb.version);
    w.string(text);
    w.int64(vars.characters.len() as i64);
    for ch in &vars.characters {
        write_chara_binary(&mut w, ch, vars);
    }
    for (key, v) in collect_vars(vars, false) {
        w.with_key(&key, &v);
    }
    w.u8(T_EOF);
    w.buf
}

fn encode_normal_text(vars: &VariableData, text: &str, config: &Config) -> Vec<u8> {
    let gb = &vars.game_base;
    let mut w = TextWriter::new();
    w.int(gb.unique_code);
    w.int(gb.version);
    w.line(text);
    w.int(vars.characters.len() as i64);
    for ch in &vars.characters {
        text_write_chara_legacy(&mut w, ch);
    }
    text_write_vars_legacy(&mut w, vars);
    w.line(EMU_1808_START);
    for ch in &vars.characters {
        text_write_chara_ext(&mut w, ch);
    }
    text_write_vars_ext(&mut w, vars);
    encode_text_file(&w.out, config)
}

fn encode_text_file(text: &str, config: &Config) -> Vec<u8> {
    if config.system_save_in_utf8 {
        let mut out = vec![0xEF, 0xBB, 0xBF];
        out.extend_from_slice(text.as_bytes());
        out
    } else {
        encode_era_str(text, false, config.use_language)
    }
}

fn check_header_game(gb: &GameBase, unique: i64, version: i64) -> Result<(), EmueraError> {
    if !gb.unique_code_equal_to(unique) {
        return Err(file_err(MSG_OTHER_GAME));
    }
    if !gb.check_version(version) {
        return Err(file_err(MSG_VERSION));
    }
    Ok(())
}

fn reset_for_load(
    vars: &mut VariableData,
    constant: &ConstantData,
    replace: &ReplaceConfig,
    version: i64,
    text: String,
) {
    vars.reset_to_default(constant, replace);
    vars.reset_local();
    vars.last_load_version = version;
    vars.last_load_text = text;
}

fn decode_normal_binary(
    r: &mut BinReader<'_>,
    replace: &ReplaceConfig,
    constant: &ConstantData,
    idents: &IdentifierDictionary,
    vars: &mut VariableData,
) -> Result<(), EmueraError> {
    if r.file_type()? != EraSaveFileType::Normal {
        return Err(file_err(MSG_BROKEN));
    }
    let unique = r.i64()?;
    let version = r.i64()?;
    check_header_game(&vars.game_base, unique, version)?;
    let text = r.string()?;
    reset_for_load(vars, constant, replace, version, text);
    let n = usize::try_from(r.i64()?).map_err(|_| file_err("バイナリデータの異常"))?;
    if n > 100_000 || n > r.remaining() {
        return Err(file_err("バイナリデータの異常"));
    }
    vars.characters.clear();
    for _ in 0..n {
        let mut ch = CharacterData::empty(constant, &vars.user_def_chara_defs);
        load_chara_binary(r, idents, &mut ch, &vars.user_def_chara_defs)?;
        vars.characters.push(ch);
    }
    while load_variable_binary(r, idents, vars)? {}
    Ok(())
}

fn decode_normal_text(
    r: &mut TextReader,
    replace: &ReplaceConfig,
    constant: &ConstantData,
    vars: &mut VariableData,
) -> Result<(), EmueraError> {
    let unique = r.read_i64()?;
    let version = r.read_i64()?;
    check_header_game(&vars.game_base, unique, version)?;
    let text = r.read_string()?;
    reset_for_load(vars, constant, replace, version, text);
    let n = usize::try_from(r.read_i64()?).map_err(|_| file_err("数値として認識できません"))?;
    vars.characters.clear();
    for _ in 0..n {
        let mut ch = CharacterData::empty(constant, &vars.user_def_chara_defs);
        text_read_chara_legacy(r, &mut ch)?;
        vars.characters.push(ch);
    }
    text_read_vars_legacy(r, vars)?;
    if r.seek_emu_start() {
        let old = r.emu_version < 1803;
        for i in 0..n {
            text_read_chara_ext(r, &mut vars.characters[i], old)?;
        }
        text_read_vars_ext(r, vars)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// CheckData
// ---------------------------------------------------------------------------------------------

fn error_message(e: &EmueraError) -> String {
    match e {
        EmueraError::File { message } | EmueraError::Code { message, .. } => message.clone(),
        _ => MSG_READ_ERROR.to_string(),
    }
}

fn check_file(
    path: &Path,
    kind: EraSaveFileType,
    config: &Config,
    gb: &GameBase,
) -> EraDataResult {
    let result = |state, msg: &str| EraDataResult {
        state,
        data_message: msg.to_string(),
    };
    if !path.is_file() {
        return result(EraDataState::FileNotFound, "----");
    }
    let Ok(bytes) = std::fs::read(path) else {
        return result(EraDataState::InvalidFile, MSG_READ_ERROR);
    };
    let outcome: Result<EraDataResult, EmueraError> = (|| {
        if let Some(mut r) = BinReader::create(&bytes) {
            if r.file_type()? != kind {
                return Ok(result(EraDataState::InvalidFile, MSG_BROKEN));
            }
            let unique = r.i64()?;
            if !gb.unique_code_equal_to(unique) {
                return Ok(result(EraDataState::GameCodeMismatch, MSG_OTHER_GAME));
            }
            let version = r.i64()?;
            if !gb.check_version(version) {
                return Ok(result(EraDataState::VersionMismatch, MSG_VERSION));
            }
            Ok(result(EraDataState::Ok, &r.string()?))
        } else {
            let mut r = TextReader::new(&bytes, config);
            let unique = r.read_i64()?;
            if !gb.unique_code_equal_to(unique) {
                return Ok(result(EraDataState::GameCodeMismatch, MSG_OTHER_GAME));
            }
            let version = r.read_i64()?;
            if !gb.check_version(version) {
                return Ok(result(EraDataState::VersionMismatch, MSG_VERSION));
            }
            Ok(result(EraDataState::Ok, &r.read_string()?))
        }
    })();
    outcome.unwrap_or_else(|e| result(EraDataState::InvalidFile, &error_message(&e)))
}

/// `CheckData`: inspects save slot `slot` under `base_dir`.
pub fn check_data(base_dir: &Path, slot: i64, config: &Config, vars: &VariableData) -> EraDataResult {
    match sav_path(base_dir, config, slot) {
        Ok(path) => check_file(&path, EraSaveFileType::Normal, config, &vars.game_base),
        Err(_) => EraDataResult {
            state: EraDataState::FileNotFound,
            data_message: "----".to_string(),
        },
    }
}

/// `CheckData` for character/extended `.dat` file (`CHKCHARADATA`).
pub fn check_chara_data(
    base_dir: &Path,
    name: &str,
    config: &Config,
    vars: &VariableData,
) -> EraDataResult {
    match chara_path(base_dir, name) {
        Ok(path) => check_file(&path, EraSaveFileType::Chara, config, &vars.game_base),
        Err(e) => EraDataResult {
            state: EraDataState::InvalidFile,
            data_message: error_message(&e),
        },
    }
}

// ---------------------------------------------------------------------------------------------
// public save / load API
// ---------------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn save_to(
    base_dir: &Path,
    slot: i64,
    message: &str,
    config: &Config,
    _constant: &ConstantData,
    vars: &VariableData,
) -> Result<(), EmueraError> {
    let path = sav_path(base_dir, config, slot)?;
    let bytes = if config.system_save_in_binary {
        encode_normal_binary(vars, message)
    } else {
        encode_normal_text(vars, message, config)
    };
    ensure_dir(&resolve_sav_dir(base_dir, config))?;
    std::fs::write(path, bytes)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn load_from(
    base_dir: &Path,
    slot: i64,
    config: &Config,
    replace: &ReplaceConfig,
    constant: &ConstantData,
    idents: &IdentifierDictionary,
    vars: &mut VariableData,
) -> Result<(), EmueraError> {
    let path = sav_path(base_dir, config, slot)?;
    if !path.is_file() {
        return Err(EmueraError::exe("存在しないパスを呼び出した"));
    }
    let bytes = std::fs::read(&path)?;
    let mut staging = vars.clone();
    if let Some(mut r) = BinReader::create(&bytes) {
        decode_normal_binary(&mut r, replace, constant, idents, &mut staging)?;
    } else {
        let mut r = TextReader::new(&bytes, config);
        decode_normal_text(&mut r, replace, constant, &mut staging)?;
    }
    *vars = staging;
    vars.last_load_no = slot;
    Ok(())
}

pub fn del_data(base_dir: &Path, slot: i64, config: &Config) -> Result<(), EmueraError> {
    let path = sav_path(base_dir, config, slot)?;
    if !path.is_file() {
        return Ok(());
    }
    let meta = std::fs::metadata(&path)?;
    if meta.permissions().readonly() {
        return Err(EmueraError::code(format!(
            "指定されたファイル\"{}\"は読み込み専用のため削除できません",
            path.display()
        )));
    }
    std::fs::remove_file(path)?;
    Ok(())
}

pub fn save_global(
    base_dir: &Path,
    config: &Config,
    vars: &VariableData,
) -> Result<(), EmueraError> {
    let gb = &vars.game_base;
    let bytes = if config.system_save_in_binary {
        let mut w = BinWriter::new();
        w.header();
        w.file_type(EraSaveFileType::Global);
        w.int64(gb.unique_code);
        w.int64(gb.version);
        w.string("");
        for (key, v) in collect_vars(vars, true) {
            w.with_key(&key, &v);
        }
        w.u8(T_EOF);
        w.buf
    } else {
        let mut w = TextWriter::new();
        w.int(gb.unique_code);
        w.int(gb.version);
        w.int_array(&vars.data_integer_array[VariableCode::GLOBAL.slot_index()]);
        w.str_array(&vars.data_string_array[VariableCode::GLOBALS.slot_index()]);
        w.line(EMU_1808_START);
        text_write_user_vars(&mut w, vars, true);
        encode_text_file(&w.out, config)
    };
    let write = || -> Result<(), EmueraError> {
        ensure_dir(&resolve_sav_dir(base_dir, config))?;
        std::fs::write(global_path(base_dir, config), bytes)?;
        Ok(())
    };
    write().map_err(|_| EmueraError::code("グローバルデータの保存中にエラーが発生しました"))
}

pub fn load_global(
    base_dir: &Path,
    config: &Config,
    idents: &IdentifierDictionary,
    vars: &mut VariableData,
) -> Result<bool, EmueraError> {
    let path = global_path(base_dir, config);
    if !path.is_file() {
        return Ok(false);
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(false);
    };
    let mut staging = vars.clone();
    let outcome: Result<bool, EmueraError> = (|| {
        if let Some(mut r) = BinReader::create(&bytes) {
            if r.file_type()? != EraSaveFileType::Global {
                return Ok(false);
            }
            let unique = r.i64()?;
            if !staging.game_base.unique_code_equal_to(unique) {
                return Ok(false);
            }
            let version = r.i64()?;
            if !staging.game_base.check_version(version) {
                return Ok(false);
            }
            r.string()?;
            while load_variable_binary(&mut r, idents, &mut staging)? {}
        } else {
            let mut r = TextReader::new(&bytes, config);
            let unique = r.read_i64()?;
            if !staging.game_base.unique_code_equal_to(unique) {
                return Ok(false);
            }
            let version = r.read_i64()?;
            if !staging.game_base.check_version(version) {
                return Ok(false);
            }
            r.read_i64_array(&mut staging.data_integer_array[VariableCode::GLOBAL.slot_index()])?;
            r.read_str_array(&mut staging.data_string_array[VariableCode::GLOBALS.slot_index()])?;
            if r.seek_emu_start() {
                text_read_user_vars(&mut r, &mut staging, true)?;
            }
        }
        Ok(true)
    })();
    if matches!(outcome, Ok(true)) {
        *vars = staging;
        return Ok(true);
    }
    Ok(false)
}

pub fn save_chara(
    base_dir: &Path,
    file: &str,
    desc: &str,
    charas: &[usize],
    _config: &Config,
    vars: &VariableData,
) -> Result<(), EmueraError> {
    let path = chara_path(base_dir, file)?;
    let gb = &vars.game_base;
    let mut w = BinWriter::new();
    w.header();
    w.file_type(EraSaveFileType::Chara);
    w.int64(gb.unique_code);
    w.int64(gb.version);
    w.string(desc);
    w.int64(charas.len() as i64);
    for &i in charas {
        let ch = vars
            .characters
            .get(i)
            .ok_or_else(|| EmueraError::code("存在しない登録キャラクタを参照しようとしました"))?;
        write_chara_binary(&mut w, ch, vars);
    }
    w.u8(T_EOF);
    ensure_dir(&resolve_dat_dir(base_dir))
        .map_err(|_| EmueraError::code("datフォルダーの作成に失敗しました"))?;
    std::fs::write(path, w.buf)?;
    Ok(())
}

pub fn load_chara(
    base_dir: &Path,
    file: &str,
    _config: &Config,
    constant: &ConstantData,
    idents: &IdentifierDictionary,
    vars: &mut VariableData,
) -> Result<bool, EmueraError> {
    let path = chara_path(base_dir, file)?;
    if !path.is_file() {
        return Ok(false);
    }
    let bytes = std::fs::read(&path)?;
    let Some(mut r) = BinReader::create(&bytes) else {
        return Ok(false);
    };
    if r.file_type()? != EraSaveFileType::Chara {
        return Ok(false);
    }
    let unique = r.i64()?;
    if !vars.game_base.unique_code_equal_to(unique) {
        return Ok(false);
    }
    let version = r.i64()?;
    if !vars.game_base.check_version(version) {
        return Ok(false);
    }
    r.string()?;
    let n = usize::try_from(r.i64()?).map_err(|_| file_err("バイナリデータの異常"))?;
    let mut added = Vec::new();
    for _ in 0..n {
        let mut ch = CharacterData::empty(constant, &vars.user_def_chara_defs);
        load_chara_binary(&mut r, idents, &mut ch, &vars.user_def_chara_defs)?;
        added.push(ch);
    }
    vars.characters.extend(added);
    Ok(true)
}

/// Case-insensitive `*` / `?` wildcard match.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// `GetDatFiles`: matching `.dat` stems under `dat/`.
pub fn get_dat_files(
    base_dir: &Path,
    is_chara: bool,
    pattern: &str,
) -> Result<Vec<String>, EmueraError> {
    if pattern.contains(['/', '\\', ':']) || pattern.contains("..") {
        return Err(EmueraError::code(format!("不正なファイル名です: {pattern}")));
    }
    let dir = resolve_dat_dir(base_dir);
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    let prefix = if is_chara { "chara_" } else { "var_" };
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(dot) = name.len().checked_sub(4) else {
            continue;
        };
        if !name.is_char_boundary(dot) || !name[dot..].eq_ignore_ascii_case(".dat") {
            continue;
        }
        let stem = &name[..dot];
        if stem.len() < prefix.len()
            || !stem.is_char_boundary(prefix.len())
            || !stem[..prefix.len()].eq_ignore_ascii_case(prefix)
        {
            continue;
        }
        let rest = &stem[prefix.len()..];
        if rest.is_empty() || !wildcard_match(pattern, rest) {
            continue;
        }
        files.push(rest.to_string());
    }
    files.sort();
    Ok(files)
}

/// `CheckDatFilename`: rejects names that would escape the save directory.
pub fn check_dat_filename(name: &str) -> Result<(), EmueraError> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.contains("..") {
        return Err(EmueraError::code(format!("不正なファイル名です: {name}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use emuera_data::{UserDefScope, UserDefinedVarDef};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let p = std::env::temp_dir().join(format!(
                "emuera_rs_save_{tag}_{}_{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct World {
        config: Config,
        replace: ReplaceConfig,
        constant: ConstantData,
        idents: IdentifierDictionary,
        vars: VariableData,
    }

    fn user_def(name: &str, is_str: bool, global: bool, chara: bool, lengths: &[usize]) -> UserDefinedVarDef {
        UserDefinedVarDef {
            name: name.to_string(),
            is_str,
            is_savedata: true,
            is_global: global,
            is_const: false,
            is_ref: false,
            chara_data: chara,
            scope: if global { UserDefScope::Global } else { UserDefScope::Static },
            lengths: lengths.to_vec(),
            default_int: Vec::new(),
            default_str: Vec::new(),
        }
    }

    fn make_world(binary: bool, utf8: bool) -> World {
        let config = Config {
            system_save_in_binary: binary,
            system_save_in_utf8: utf8,
            use_save_folder: true,
            ..Config::default()
        };
        let replace = ReplaceConfig::default();
        let constant = ConstantData::new();
        let gb = GameBase {
            unique_code: 4242,
            version: 1001,
            version_defined: true,
            ..GameBase::default()
        };
        let mut vars = VariableData::new(gb, &constant, &replace);
        let mut idents = IdentifierDictionary::new(&config, &constant);
        idents
            .add_user_var(user_def("UGLOBAL", false, true, false, &[4]), &mut vars)
            .unwrap();
        idents
            .add_user_var(user_def("USTATIC", false, false, false, &[3, 3]), &mut vars)
            .unwrap();
        idents
            .add_user_var(user_def("USTATICS", true, false, false, &[3]), &mut vars)
            .unwrap();
        idents
            .add_user_var(user_def("UCHARA", false, false, true, &[5]), &mut vars)
            .unwrap();
        World {
            config,
            replace,
            constant,
            idents,
            vars,
        }
    }

    fn fill(w: &mut World) {
        let (c, r) = (&w.constant, &w.replace);
        let v = &mut w.vars;
        v.set_money(123_456_789_012);
        v.set_target(-77);
        v.int_1d_mut(VariableCode::FLAG)[0] = 5;
        v.int_1d_mut(VariableCode::FLAG)[3] = 300;
        v.int_1d_mut(VariableCode::FLAG)[40] = -70_000;
        v.int_1d_mut(VariableCode::GLOBAL)[1] = 9;
        v.str_1d_mut(VariableCode::SAVESTR)[2] = Some("セーブ文字列♥".to_string());
        v.str_1d_mut(VariableCode::GLOBALS)[0] = Some("glob".to_string());
        if let Some(x) = v.data_integer_array_2d[VariableCode::DA.slot_index()].get_mut(2, 3) {
            *x = 42;
        }
        if let Some(UserDefinedVarStorage::Int1D(a)) = v.user_def_storage.get_mut("UGLOBAL") {
            a[2] = 77;
        }
        if let Some(UserDefinedVarStorage::Int2D(a)) = v.user_def_storage.get_mut("USTATIC") {
            a.data[4] = -5;
        }
        if let Some(UserDefinedVarStorage::Str1D(a)) = v.user_def_storage.get_mut("USTATICS") {
            a[1] = Some("ユーザー".to_string());
        }
        for i in 0..3 {
            let idx = v.add_pseudo_character(c, r);
            let ch = &mut v.characters[idx];
            ch.data_integer[VariableCode::NO.slot_index()] = 100 + i as i64;
            ch.data_string[VariableCode::NAME.slot_index()] = Some(format!("キャラ{i}"));
            ch.data_string[VariableCode::CALLNAME.slot_index()] = Some(format!("call{i}"));
            ch.data_integer_array[VariableCode::CFLAG.slot_index()][i] = 1000 + i as i64;
            ch.data_integer_array[VariableCode::CFLAG.slot_index()][500] = 31;
            ch.data_integer_array[VariableCode::TALENT.slot_index()][7] = 1;
            if let Some(UserDefCharaArray::Int1D(a)) = ch.user_def_vars.first_mut() {
                a[1] = 2000 + i as i64;
            }
        }
    }

    fn assert_same_core(a: &VariableData, b: &VariableData, binary: bool) {
        assert_eq!(a.money(), b.money());
        assert_eq!(a.target(), b.target());
        assert_eq!(a.int_1d(VariableCode::FLAG), b.int_1d(VariableCode::FLAG));
        assert_eq!(a.str_1d(VariableCode::SAVESTR), b.str_1d(VariableCode::SAVESTR));
        // GLOBAL data lives in global.sav only, so a normal save must not carry it.
        assert_eq!(b.int_1d(VariableCode::GLOBAL)[1], 0);
        assert_eq!(
            a.data_integer_array_2d[VariableCode::DA.slot_index()],
            b.data_integer_array_2d[VariableCode::DA.slot_index()]
        );
        for name in ["USTATIC", "USTATICS"] {
            assert_eq!(a.user_def_storage.get(name), b.user_def_storage.get(name));
        }
        assert_eq!(b.user_def_storage.get("UGLOBAL"), Some(&UserDefinedVarStorage::Int1D(vec![0; 4])));
        assert_eq!(a.characters.len(), b.characters.len());
        for (ca, cb) in a.characters.iter().zip(&b.characters) {
            assert_eq!(ca.data_integer, cb.data_integer);
            assert_eq!(ca.data_string, cb.data_string);
            for (i, (x, y)) in ca.data_integer_array.iter().zip(&cb.data_integer_array).enumerate() {
                assert_eq!(x, y, "chara int array slot {i}");
            }
            for (i, (x, y)) in ca.data_string_array.iter().zip(&cb.data_string_array).enumerate() {
                assert_eq!(x, y, "chara str array slot {i}");
            }
            assert_eq!(ca.data_integer_array_2d, cb.data_integer_array_2d);
            if binary {
                // the legacy text format has no slot for #DIM CHARADATA variables
                assert_eq!(ca.user_def_vars, cb.user_def_vars);
            }
        }
    }

    fn roundtrip(binary: bool, utf8: bool) {
        let dir = TempDir::new(if binary { "bin" } else { "txt" });
        let mut w = make_world(binary, utf8);
        fill(&mut w);

        // slot save / check / load
        save_to(&dir.0, 3, "memo 日本語", &w.config, &w.constant, &w.vars).unwrap();
        assert!(dir.0.join("sav").join("save03.sav").is_file());
        let chk = check_data(&dir.0, 3, &w.config, &w.vars);
        assert_eq!(chk.state, EraDataState::Ok);
        assert_eq!(chk.data_message, "memo 日本語");
        assert_eq!(check_data(&dir.0, 4, &w.config, &w.vars).state, EraDataState::FileNotFound);

        let mut other = make_world(binary, utf8);
        other.vars.set_money(1);
        load_from(
            &dir.0,
            3,
            &other.config,
            &other.replace,
            &other.constant,
            &other.idents,
            &mut other.vars,
        )
        .unwrap();
        assert_same_core(&w.vars, &other.vars, binary);
        assert_eq!(other.vars.last_load_no, 3);
        assert_eq!(other.vars.last_load_text, "memo 日本語");
        assert_eq!(other.vars.last_load_version, 1001);

        // wrong game
        let mut wrong = make_world(binary, utf8);
        wrong.vars.game_base.unique_code = 1;
        assert_eq!(
            check_data(&dir.0, 3, &wrong.config, &wrong.vars).state,
            EraDataState::GameCodeMismatch
        );
        assert!(
            load_from(
                &dir.0, 3, &wrong.config, &wrong.replace, &wrong.constant, &wrong.idents,
                &mut wrong.vars
            )
            .is_err()
        );

        // global
        save_global(&dir.0, &w.config, &w.vars).unwrap();
        assert!(dir.0.join("sav").join("global.sav").is_file());
        let mut g = make_world(binary, utf8);
        assert!(load_global(&dir.0, &g.config, &g.idents, &mut g.vars).unwrap());
        assert_eq!(g.vars.int_1d(VariableCode::GLOBAL), w.vars.int_1d(VariableCode::GLOBAL));
        assert_eq!(g.vars.str_1d(VariableCode::GLOBALS), w.vars.str_1d(VariableCode::GLOBALS));
        assert_eq!(g.vars.user_def_storage.get("UGLOBAL"), w.vars.user_def_storage.get("UGLOBAL"));
        // non-global data untouched
        assert_eq!(g.vars.money(), 0);

        // delete
        del_data(&dir.0, 3, &w.config).unwrap();
        assert_eq!(check_data(&dir.0, 3, &w.config, &w.vars).state, EraDataState::FileNotFound);
        del_data(&dir.0, 3, &w.config).unwrap();
    }

    #[test]
    fn binary_roundtrip() {
        roundtrip(true, false);
    }

    #[test]
    fn text_roundtrip_sjis_and_utf8() {
        roundtrip(false, true);
        // Shift-JIS cannot hold the heart mark, so use a Latin-only fixture for that encoding.
        let dir = TempDir::new("sjis");
        let mut w = make_world(false, false);
        w.vars.set_money(55);
        w.vars.int_1d_mut(VariableCode::FLAG)[2] = 8;
        w.vars.str_1d_mut(VariableCode::SAVESTR)[1] = Some("セーブ".to_string());
        save_to(&dir.0, 0, "日本語", &w.config, &w.constant, &w.vars).unwrap();
        let mut o = make_world(false, false);
        load_from(&dir.0, 0, &o.config, &o.replace, &o.constant, &o.idents, &mut o.vars).unwrap();
        assert_eq!(o.vars.money(), 55);
        assert_eq!(o.vars.int_1d(VariableCode::FLAG)[2], 8);
        assert_eq!(o.vars.str_1d(VariableCode::SAVESTR)[1].as_deref(), Some("セーブ"));
        assert_eq!(o.vars.last_load_text, "日本語");
    }

    #[test]
    fn chara_dat_roundtrip_and_listing() {
        let dir = TempDir::new("chara");
        let mut w = make_world(true, false);
        fill(&mut w);
        save_chara(&dir.0, "party1", "my party", &[0, 2], &w.config, &w.vars).unwrap();
        save_chara(&dir.0, "party2", "x", &[1], &w.config, &w.vars).unwrap();
        assert!(dir.0.join("dat").join("chara_party1.dat").is_file());

        let chk = check_chara_data(&dir.0, "party1", &w.config, &w.vars);
        assert_eq!(chk.state, EraDataState::Ok);
        assert_eq!(chk.data_message, "my party");
        assert_eq!(
            check_chara_data(&dir.0, "nope", &w.config, &w.vars).state,
            EraDataState::FileNotFound
        );
        assert_eq!(
            check_chara_data(&dir.0, "..\\x", &w.config, &w.vars).state,
            EraDataState::InvalidFile
        );

        let mut o = make_world(true, false);
        assert!(load_chara(&dir.0, "party1", &o.config, &o.constant, &o.idents, &mut o.vars).unwrap());
        assert_eq!(o.vars.characters.len(), 2);
        assert_eq!(o.vars.characters[0], w.vars.characters[0]);
        assert_eq!(o.vars.characters[1], w.vars.characters[2]);
        assert!(!load_chara(&dir.0, "missing", &o.config, &o.constant, &o.idents, &mut o.vars).unwrap());

        assert_eq!(get_dat_files(&dir.0, true, "*").unwrap(), vec!["party1", "party2"]);
        assert_eq!(get_dat_files(&dir.0, true, "party?").unwrap(), vec!["party1", "party2"]);
        assert_eq!(get_dat_files(&dir.0, true, "party1").unwrap(), vec!["party1"]);
        assert!(get_dat_files(&dir.0, false, "*").unwrap().is_empty());
        assert!(get_dat_files(&dir.0, true, "../*").is_err());
        assert!(save_chara(&dir.0, "a/b", "x", &[0], &w.config, &w.vars).is_err());
    }

    #[test]
    fn corrupt_files_are_reported() {
        let dir = TempDir::new("corrupt");
        let w = make_world(true, false);
        let sav = dir.0.join("sav");
        std::fs::create_dir_all(&sav).unwrap();
        std::fs::write(sav.join("save01.sav"), b"garbage").unwrap();
        assert_eq!(check_data(&dir.0, 1, &w.config, &w.vars).state, EraDataState::InvalidFile);
        // truncated binary file
        save_to(&dir.0, 2, "t", &w.config, &w.constant, &w.vars).unwrap();
        let p = sav.join("save02.sav");
        let bytes = std::fs::read(&p).unwrap();
        std::fs::write(&p, &bytes[..bytes.len() - 3]).unwrap();
        let mut o = make_world(true, false);
        assert!(load_from(&dir.0, 2, &o.config, &o.replace, &o.constant, &o.idents, &mut o.vars).is_err());
        // negative slots never touch the file system
        assert!(save_to(&dir.0, -1, "t", &w.config, &w.constant, &w.vars).is_err());
    }

    #[test]
    fn binary_array_encoding_roundtrip() {
        let mut w = BinWriter::new();
        let one: Vec<i64> = vec![0, 0, 5, 0, 300, -70_000, 1 << 40, 0, 0];
        w.arr1(&one);
        let two: Vec<i64> = vec![0, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0];
        w.arr2(5, 3, &two);
        let three: Vec<i64> = (0..24).map(|i| if i == 13 || i == 20 { i + 1 } else { 0 }).collect();
        w.arr3(2, 3, 4, &three);
        let strs: Vec<Option<String>> = vec![None, Some("あ".into()), None, None, Some("b".into()), None];
        w.arr1(&strs);
        w.string("終わり");
        let mut r = BinReader { buf: &w.buf, pos: 0 };
        assert_eq!(r.arr1::<i64>().unwrap(), {
            let mut v = one.clone();
            v.truncate(9);
            v
        });
        assert_eq!(r.arr2::<i64>().unwrap(), (5, 3, two));
        assert_eq!(r.arr3::<i64>().unwrap(), (2, 3, 4, three));
        assert_eq!(r.arr1::<Option<String>>().unwrap(), strs);
        assert_eq!(r.string().unwrap(), "終わり");
    }

    #[test]
    fn dat_filename_rules() {
        assert!(check_dat_filename("chara1").is_ok());
        assert!(check_dat_filename("..\\x").is_err());
        assert!(check_dat_filename("a/b").is_err());
        assert!(check_dat_filename("").is_err());
    }
}
