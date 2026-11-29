use bitflags::bitflags;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

bitflags! {
    /// Attribute bitflags mirroring `VariableCode.__*__` in `VariableCode.cs`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct VarFlags: u32 {
        const CAN_FORBID     = 0x0001_0000;
        const INTEGER        = 0x0002_0000;
        const STRING         = 0x0004_0000;
        const ARRAY_1D       = 0x0008_0000;
        const CHARACTER_DATA = 0x0010_0000;
        const UNCHANGEABLE   = 0x0040_0000;
        const CALC           = 0x0080_0000;
        const EXTENDED       = 0x0100_0000;
        const LOCAL          = 0x0200_0000;
        const GLOBAL         = 0x0400_0000;
        const ARRAY_2D       = 0x0800_0000;
        const SAVE_EXTENDED  = 0x1000_0000;
        const ARRAY_3D       = 0x2000_0000;
        const CONSTANT       = 0x4000_0000;
    }
}

pub const COUNT_INTEGER: usize = 0x00;
pub const COUNT_SAVE_INTEGER: usize = 0x00;
pub const COUNT_INTEGER_ARRAY: usize = 0x41;
pub const COUNT_SAVE_INTEGER_ARRAY: usize = 0x3C;
pub const COUNT_STRING: usize = 0x01;
pub const COUNT_SAVE_STRING: usize = 0x00;
pub const COUNT_STRING_ARRAY: usize = 0x07;
pub const COUNT_SAVE_STRING_ARRAY: usize = 0x01;
pub const COUNT_INTEGER_ARRAY_2D: usize = 0x06;
pub const COUNT_STRING_ARRAY_2D: usize = 0x00;
pub const COUNT_INTEGER_ARRAY_3D: usize = 0x02;
pub const COUNT_STRING_ARRAY_3D: usize = 0x00;

pub const COUNT_CHARACTER_INTEGER: usize = 0x02;
pub const COUNT_SAVE_CHARACTER_INTEGER: usize = 0x02;
pub const COUNT_CHARACTER_STRING: usize = 0x04;
pub const COUNT_SAVE_CHARACTER_STRING: usize = 0x02;
pub const COUNT_CHARACTER_INTEGER_ARRAY: usize = 0x54;
pub const COUNT_SAVE_CHARACTER_INTEGER_ARRAY: usize = 0x11;
pub const COUNT_CHARACTER_STRING_ARRAY: usize = 0x01;
pub const COUNT_SAVE_CHARACTER_STRING_ARRAY: usize = 0x00;
pub const COUNT_CHARACTER_INTEGER_ARRAY_2D: usize = 0x01;
pub const COUNT_CHARACTER_STRING_ARRAY_2D: usize = 0x00;

pub const COUNT_CSV_STRING_ARRAY_1D: usize = 0x1D;

/// Built-in variable codes mirroring `MinorShift.Emuera.GameData.Variable.VariableCode`.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VariableCode {
    // Integer 1D arrays (eramaker / extended)
    DAY,
    MONEY,
    ITEM,
    FLAG,
    TFLAG,
    UP,
    PALAMLV,
    EXPLV,
    EJAC,
    DOWN,
    RESULT,
    COUNT,
    TARGET,
    ASSI,
    MASTER,
    NOITEM,
    LOSEBASE,
    SELECTCOM,
    ASSIPLAY,
    PREVCOM,
    NOTUSE_14,
    NOTUSE_15,
    TIME,
    ITEMSALES,
    PLAYER,
    NEXTCOM,
    PBAND,
    BOUGHT,
    NOTUSE_1C,
    NOTUSE_1D,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    NOTUSE_38,
    NOTUSE_39,
    NOTUSE_3A,
    NOTUSE_3B,
    ITEMPRICE,
    LOCAL,
    ARG,
    GLOBAL,
    RANDDATA,

    // String 1D arrays
    SAVESTR,
    STR,
    RESULTS,
    LOCALS,
    ARGS,
    GLOBALS,
    TSTR,

    // String 0D
    SAVEDATA_TEXT,

    // Character integer 0D
    ISASSI,
    NO,

    // Character integer 1D arrays
    BASE,
    MAXBASE,
    ABL,
    TALENT,
    EXP,
    MARK,
    PALAM,
    SOURCE,
    EX,
    CFLAG,
    JUEL,
    RELATION,
    EQUIP,
    TEQUIP,
    STAIN,
    GOTJUEL,
    NOWEX,
    DOWNBASE,
    CUP,
    CDOWN,
    TCVAR,

    // Character string 0D
    NAME,
    CALLNAME,
    NICKNAME,
    MASTERNAME,

    // Character string 1D
    CSTR,

    // Character integer 2D
    CDFLAG,

    // Global integer 2D
    DITEMTYPE,
    DA,
    DB,
    DC,
    DD,
    DE,

    // Global integer 3D
    TA,
    TB,

    // Calc variables
    RAND,
    CHARANUM,

    // CSV constant string 1D arrays
    ABLNAME,
    EXPNAME,
    TALENTNAME,
    PALAMNAME,
    TRAINNAME,
    MARKNAME,
    ITEMNAME,
    BASENAME,
    SOURCENAME,
    EXNAME,
    EQUIPNAME,
    TEQUIPNAME,
    FLAGNAME,
    TFLAGNAME,
    CFLAGNAME,
    TCVARNAME,
    CSTRNAME,
    STAINNAME,
    CDFLAGNAME1,
    CDFLAGNAME2,
    STRNAME,
    TSTRNAME,
    SAVESTRNAME,
    GLOBALNAME,
    GLOBALSNAME,
    DAYNAME,
    TIMENAME,
    MONEYNAME,

    // Calc string 0D
    GAMEBASE_AUTHER,
    GAMEBASE_AUTHOR,
    GAMEBASE_INFO,
    GAMEBASE_YEAR,
    GAMEBASE_TITLE,
    GAMEBASE_VERSIONNAME,
    GAMEBASE_URL,
    WINDOW_TITLE,
    __FILE__,
    __FUNCTION__,
    MONEYLABEL,
    DRAWLINESTR,
    EMUERA_VERSION,
    LASTLOAD_TEXT,

    // Calc integer 0D
    GAMEBASE_GAMECODE,
    GAMEBASE_VERSION,
    GAMEBASE_ALLOWVERSION,
    GAMEBASE_DEFAULTCHARA,
    GAMEBASE_NOITEM,
    LASTLOAD_VERSION,
    LASTLOAD_NO,
    __LINE__,
    LINECOUNT,
    ISTIMEOUT,
    __INT_MAX__,
    __INT_MIN__,
}

struct VarMeta {
    code: VariableCode,
    name: &'static str,
    slot: usize,
    flags: VarFlags,
}

const F_I1D: VarFlags = VarFlags::INTEGER.union(VarFlags::ARRAY_1D);
const F_I1D_CF: VarFlags = F_I1D.union(VarFlags::CAN_FORBID);
const F_S1D: VarFlags = VarFlags::STRING.union(VarFlags::ARRAY_1D);
const F_S1D_CF: VarFlags = F_S1D.union(VarFlags::CAN_FORBID);
const F_CI1D_CF: VarFlags = F_I1D_CF.union(VarFlags::CHARACTER_DATA);
const F_CI1D_EXT: VarFlags = F_CI1D_CF
    .union(VarFlags::SAVE_EXTENDED)
    .union(VarFlags::EXTENDED);
const F_I2D_EXT: VarFlags = VarFlags::INTEGER
    .union(VarFlags::ARRAY_2D)
    .union(VarFlags::SAVE_EXTENDED)
    .union(VarFlags::EXTENDED)
    .union(VarFlags::CAN_FORBID);
const F_I3D_EXT: VarFlags = VarFlags::INTEGER
    .union(VarFlags::ARRAY_3D)
    .union(VarFlags::SAVE_EXTENDED)
    .union(VarFlags::EXTENDED)
    .union(VarFlags::CAN_FORBID);
const F_CSV_NAME: VarFlags = F_S1D_CF
    .union(VarFlags::UNCHANGEABLE)
    .union(VarFlags::CONSTANT);
const F_CSV_NAME_EXT: VarFlags = F_CSV_NAME.union(VarFlags::EXTENDED);
const F_CALC_STR: VarFlags = VarFlags::STRING
    .union(VarFlags::CALC)
    .union(VarFlags::UNCHANGEABLE)
    .union(VarFlags::EXTENDED);
const F_CALC_INT: VarFlags = VarFlags::INTEGER
    .union(VarFlags::CALC)
    .union(VarFlags::UNCHANGEABLE)
    .union(VarFlags::EXTENDED);

const META_TABLE: &[VarMeta] = &[
    VarMeta { code: VariableCode::DAY, name: "DAY", slot: 0x00, flags: F_I1D_CF },
    VarMeta { code: VariableCode::MONEY, name: "MONEY", slot: 0x01, flags: F_I1D_CF },
    VarMeta { code: VariableCode::ITEM, name: "ITEM", slot: 0x02, flags: F_I1D_CF },
    VarMeta { code: VariableCode::FLAG, name: "FLAG", slot: 0x03, flags: F_I1D_CF },
    VarMeta { code: VariableCode::TFLAG, name: "TFLAG", slot: 0x04, flags: F_I1D_CF },
    VarMeta { code: VariableCode::UP, name: "UP", slot: 0x05, flags: F_I1D_CF },
    VarMeta { code: VariableCode::PALAMLV, name: "PALAMLV", slot: 0x06, flags: F_I1D },
    VarMeta { code: VariableCode::EXPLV, name: "EXPLV", slot: 0x07, flags: F_I1D },
    VarMeta { code: VariableCode::EJAC, name: "EJAC", slot: 0x08, flags: F_I1D_CF },
    VarMeta { code: VariableCode::DOWN, name: "DOWN", slot: 0x09, flags: F_I1D_CF },
    VarMeta { code: VariableCode::RESULT, name: "RESULT", slot: 0x0A, flags: F_I1D },
    VarMeta { code: VariableCode::COUNT, name: "COUNT", slot: 0x0B, flags: F_I1D_CF },
    VarMeta { code: VariableCode::TARGET, name: "TARGET", slot: 0x0C, flags: F_I1D },
    VarMeta { code: VariableCode::ASSI, name: "ASSI", slot: 0x0D, flags: F_I1D_CF },
    VarMeta { code: VariableCode::MASTER, name: "MASTER", slot: 0x0E, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NOITEM, name: "NOITEM", slot: 0x0F, flags: F_I1D_CF },
    VarMeta { code: VariableCode::LOSEBASE, name: "LOSEBASE", slot: 0x10, flags: F_I1D_CF },
    VarMeta { code: VariableCode::SELECTCOM, name: "SELECTCOM", slot: 0x11, flags: F_I1D },
    VarMeta { code: VariableCode::ASSIPLAY, name: "ASSIPLAY", slot: 0x12, flags: F_I1D_CF },
    VarMeta { code: VariableCode::PREVCOM, name: "PREVCOM", slot: 0x13, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NOTUSE_14, name: "NOTUSE_14", slot: 0x14, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NOTUSE_15, name: "NOTUSE_15", slot: 0x15, flags: F_I1D_CF },
    VarMeta { code: VariableCode::TIME, name: "TIME", slot: 0x16, flags: F_I1D_CF },
    VarMeta { code: VariableCode::ITEMSALES, name: "ITEMSALES", slot: 0x17, flags: F_I1D_CF },
    VarMeta { code: VariableCode::PLAYER, name: "PLAYER", slot: 0x18, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NEXTCOM, name: "NEXTCOM", slot: 0x19, flags: F_I1D_CF },
    VarMeta { code: VariableCode::PBAND, name: "PBAND", slot: 0x1A, flags: F_I1D_CF },
    VarMeta { code: VariableCode::BOUGHT, name: "BOUGHT", slot: 0x1B, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NOTUSE_1C, name: "NOTUSE_1C", slot: 0x1C, flags: F_I1D },
    VarMeta { code: VariableCode::NOTUSE_1D, name: "NOTUSE_1D", slot: 0x1D, flags: F_I1D },
    VarMeta { code: VariableCode::A, name: "A", slot: 0x1E, flags: F_I1D_CF },
    VarMeta { code: VariableCode::B, name: "B", slot: 0x1F, flags: F_I1D_CF },
    VarMeta { code: VariableCode::C, name: "C", slot: 0x20, flags: F_I1D_CF },
    VarMeta { code: VariableCode::D, name: "D", slot: 0x21, flags: F_I1D_CF },
    VarMeta { code: VariableCode::E, name: "E", slot: 0x22, flags: F_I1D_CF },
    VarMeta { code: VariableCode::F, name: "F", slot: 0x23, flags: F_I1D_CF },
    VarMeta { code: VariableCode::G, name: "G", slot: 0x24, flags: F_I1D_CF },
    VarMeta { code: VariableCode::H, name: "H", slot: 0x25, flags: F_I1D_CF },
    VarMeta { code: VariableCode::I, name: "I", slot: 0x26, flags: F_I1D_CF },
    VarMeta { code: VariableCode::J, name: "J", slot: 0x27, flags: F_I1D_CF },
    VarMeta { code: VariableCode::K, name: "K", slot: 0x28, flags: F_I1D_CF },
    VarMeta { code: VariableCode::L, name: "L", slot: 0x29, flags: F_I1D_CF },
    VarMeta { code: VariableCode::M, name: "M", slot: 0x2A, flags: F_I1D_CF },
    VarMeta { code: VariableCode::N, name: "N", slot: 0x2B, flags: F_I1D_CF },
    VarMeta { code: VariableCode::O, name: "O", slot: 0x2C, flags: F_I1D_CF },
    VarMeta { code: VariableCode::P, name: "P", slot: 0x2D, flags: F_I1D_CF },
    VarMeta { code: VariableCode::Q, name: "Q", slot: 0x2E, flags: F_I1D_CF },
    VarMeta { code: VariableCode::R, name: "R", slot: 0x2F, flags: F_I1D_CF },
    VarMeta { code: VariableCode::S, name: "S", slot: 0x30, flags: F_I1D_CF },
    VarMeta { code: VariableCode::T, name: "T", slot: 0x31, flags: F_I1D_CF },
    VarMeta { code: VariableCode::U, name: "U", slot: 0x32, flags: F_I1D_CF },
    VarMeta { code: VariableCode::V, name: "V", slot: 0x33, flags: F_I1D_CF },
    VarMeta { code: VariableCode::W, name: "W", slot: 0x34, flags: F_I1D_CF },
    VarMeta { code: VariableCode::X, name: "X", slot: 0x35, flags: F_I1D_CF },
    VarMeta { code: VariableCode::Y, name: "Y", slot: 0x36, flags: F_I1D_CF },
    VarMeta { code: VariableCode::Z, name: "Z", slot: 0x37, flags: F_I1D_CF },
    VarMeta { code: VariableCode::NOTUSE_38, name: "NOTUSE_38", slot: 0x38, flags: F_I1D },
    VarMeta { code: VariableCode::NOTUSE_39, name: "NOTUSE_39", slot: 0x39, flags: F_I1D },
    VarMeta { code: VariableCode::NOTUSE_3A, name: "NOTUSE_3A", slot: 0x3A, flags: F_I1D },
    VarMeta { code: VariableCode::NOTUSE_3B, name: "NOTUSE_3B", slot: 0x3B, flags: F_I1D },
    VarMeta {
        code: VariableCode::ITEMPRICE,
        name: "ITEMPRICE",
        slot: 0x3C,
        flags: F_I1D_CF.union(VarFlags::UNCHANGEABLE).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::LOCAL,
        name: "LOCAL",
        slot: 0x3D,
        flags: F_I1D_CF.union(VarFlags::LOCAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::ARG,
        name: "ARG",
        slot: 0x3E,
        flags: F_I1D_CF.union(VarFlags::LOCAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::GLOBAL,
        name: "GLOBAL",
        slot: 0x3F,
        flags: F_I1D_CF.union(VarFlags::GLOBAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::RANDDATA,
        name: "RANDDATA",
        slot: 0x40,
        flags: F_I1D.union(VarFlags::SAVE_EXTENDED).union(VarFlags::EXTENDED),
    },
    VarMeta { code: VariableCode::SAVESTR, name: "SAVESTR", slot: 0x00, flags: F_S1D_CF },
    VarMeta { code: VariableCode::STR, name: "STR", slot: 0x01, flags: F_S1D_CF },
    VarMeta { code: VariableCode::RESULTS, name: "RESULTS", slot: 0x02, flags: F_S1D },
    VarMeta {
        code: VariableCode::LOCALS,
        name: "LOCALS",
        slot: 0x03,
        flags: F_S1D_CF.union(VarFlags::LOCAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::ARGS,
        name: "ARGS",
        slot: 0x04,
        flags: F_S1D_CF.union(VarFlags::LOCAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::GLOBALS,
        name: "GLOBALS",
        slot: 0x05,
        flags: F_S1D_CF.union(VarFlags::GLOBAL).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::TSTR,
        name: "TSTR",
        slot: 0x06,
        flags: F_S1D_CF.union(VarFlags::SAVE_EXTENDED).union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::SAVEDATA_TEXT,
        name: "SAVEDATA_TEXT",
        slot: 0x00,
        flags: VarFlags::STRING.union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::ISASSI,
        name: "ISASSI",
        slot: 0x00,
        flags: VarFlags::INTEGER.union(VarFlags::CHARACTER_DATA),
    },
    VarMeta {
        code: VariableCode::NO,
        name: "NO",
        slot: 0x01,
        flags: VarFlags::INTEGER.union(VarFlags::CHARACTER_DATA),
    },
    VarMeta { code: VariableCode::BASE, name: "BASE", slot: 0x00, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::MAXBASE, name: "MAXBASE", slot: 0x01, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::ABL, name: "ABL", slot: 0x02, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::TALENT, name: "TALENT", slot: 0x03, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::EXP, name: "EXP", slot: 0x04, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::MARK, name: "MARK", slot: 0x05, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::PALAM, name: "PALAM", slot: 0x06, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::SOURCE, name: "SOURCE", slot: 0x07, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::EX, name: "EX", slot: 0x08, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::CFLAG, name: "CFLAG", slot: 0x09, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::JUEL, name: "JUEL", slot: 0x0A, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::RELATION, name: "RELATION", slot: 0x0B, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::EQUIP, name: "EQUIP", slot: 0x0C, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::TEQUIP, name: "TEQUIP", slot: 0x0D, flags: F_CI1D_CF },
    VarMeta {
        code: VariableCode::STAIN,
        name: "STAIN",
        slot: 0x0E,
        flags: VarFlags::INTEGER.union(VarFlags::CHARACTER_DATA).union(VarFlags::ARRAY_1D),
    },
    VarMeta { code: VariableCode::GOTJUEL, name: "GOTJUEL", slot: 0x0F, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::NOWEX, name: "NOWEX", slot: 0x10, flags: F_CI1D_CF },
    VarMeta { code: VariableCode::DOWNBASE, name: "DOWNBASE", slot: 0x11, flags: F_CI1D_EXT },
    VarMeta { code: VariableCode::CUP, name: "CUP", slot: 0x12, flags: F_CI1D_EXT },
    VarMeta { code: VariableCode::CDOWN, name: "CDOWN", slot: 0x13, flags: F_CI1D_EXT },
    VarMeta { code: VariableCode::TCVAR, name: "TCVAR", slot: 0x14, flags: F_CI1D_EXT },
    VarMeta {
        code: VariableCode::NAME,
        name: "NAME",
        slot: 0x00,
        flags: VarFlags::STRING.union(VarFlags::CHARACTER_DATA),
    },
    VarMeta {
        code: VariableCode::CALLNAME,
        name: "CALLNAME",
        slot: 0x01,
        flags: VarFlags::STRING.union(VarFlags::CHARACTER_DATA),
    },
    VarMeta {
        code: VariableCode::NICKNAME,
        name: "NICKNAME",
        slot: 0x02,
        flags: VarFlags::STRING
            .union(VarFlags::CHARACTER_DATA)
            .union(VarFlags::SAVE_EXTENDED)
            .union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::MASTERNAME,
        name: "MASTERNAME",
        slot: 0x03,
        flags: VarFlags::STRING
            .union(VarFlags::CHARACTER_DATA)
            .union(VarFlags::SAVE_EXTENDED)
            .union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::CSTR,
        name: "CSTR",
        slot: 0x00,
        flags: F_S1D_CF
            .union(VarFlags::CHARACTER_DATA)
            .union(VarFlags::SAVE_EXTENDED)
            .union(VarFlags::EXTENDED),
    },
    VarMeta {
        code: VariableCode::CDFLAG,
        name: "CDFLAG",
        slot: 0x00,
        flags: F_I2D_EXT.union(VarFlags::CHARACTER_DATA),
    },
    VarMeta { code: VariableCode::DITEMTYPE, name: "DITEMTYPE", slot: 0x00, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::DA, name: "DA", slot: 0x01, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::DB, name: "DB", slot: 0x02, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::DC, name: "DC", slot: 0x03, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::DD, name: "DD", slot: 0x04, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::DE, name: "DE", slot: 0x05, flags: F_I2D_EXT },
    VarMeta { code: VariableCode::TA, name: "TA", slot: 0x00, flags: F_I3D_EXT },
    VarMeta { code: VariableCode::TB, name: "TB", slot: 0x01, flags: F_I3D_EXT },
    VarMeta {
        code: VariableCode::RAND,
        name: "RAND",
        slot: 0x00,
        flags: F_I1D.union(VarFlags::CALC).union(VarFlags::UNCHANGEABLE),
    },
    VarMeta {
        code: VariableCode::CHARANUM,
        name: "CHARANUM",
        slot: 0x01,
        flags: VarFlags::INTEGER.union(VarFlags::CALC).union(VarFlags::UNCHANGEABLE),
    },
    VarMeta { code: VariableCode::ABLNAME, name: "ABLNAME", slot: 0x00, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::EXPNAME, name: "EXPNAME", slot: 0x01, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::TALENTNAME, name: "TALENTNAME", slot: 0x02, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::PALAMNAME, name: "PALAMNAME", slot: 0x03, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::TRAINNAME, name: "TRAINNAME", slot: 0x04, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::MARKNAME, name: "MARKNAME", slot: 0x05, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::ITEMNAME, name: "ITEMNAME", slot: 0x06, flags: F_CSV_NAME },
    VarMeta { code: VariableCode::BASENAME, name: "BASENAME", slot: 0x07, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::SOURCENAME, name: "SOURCENAME", slot: 0x08, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::EXNAME, name: "EXNAME", slot: 0x09, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::EQUIPNAME, name: "EQUIPNAME", slot: 0x0B, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::TEQUIPNAME, name: "TEQUIPNAME", slot: 0x0C, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::FLAGNAME, name: "FLAGNAME", slot: 0x0D, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::TFLAGNAME, name: "TFLAGNAME", slot: 0x0E, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::CFLAGNAME, name: "CFLAGNAME", slot: 0x0F, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::TCVARNAME, name: "TCVARNAME", slot: 0x10, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::CSTRNAME, name: "CSTRNAME", slot: 0x11, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::STAINNAME, name: "STAINNAME", slot: 0x12, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::CDFLAGNAME1, name: "CDFLAGNAME1", slot: 0x13, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::CDFLAGNAME2, name: "CDFLAGNAME2", slot: 0x14, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::STRNAME, name: "STRNAME", slot: 0x15, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::TSTRNAME, name: "TSTRNAME", slot: 0x16, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::SAVESTRNAME, name: "SAVESTRNAME", slot: 0x17, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::GLOBALNAME, name: "GLOBALNAME", slot: 0x18, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::GLOBALSNAME, name: "GLOBALSNAME", slot: 0x19, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::DAYNAME, name: "DAYNAME", slot: 0x1A, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::TIMENAME, name: "TIMENAME", slot: 0x1B, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::MONEYNAME, name: "MONEYNAME", slot: 0x1C, flags: F_CSV_NAME_EXT },
    VarMeta { code: VariableCode::GAMEBASE_AUTHER, name: "GAMEBASE_AUTHER", slot: 0x04, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_AUTHOR, name: "GAMEBASE_AUTHOR", slot: 0x00, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_INFO, name: "GAMEBASE_INFO", slot: 0x01, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_YEAR, name: "GAMEBASE_YEAR", slot: 0x02, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_TITLE, name: "GAMEBASE_TITLE", slot: 0x03, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_VERSIONNAME, name: "GAMEBASE_VERSIONNAME", slot: 0x0B, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_URL, name: "GAMEBASE_URL", slot: 0x0C, flags: F_CALC_STR },
    VarMeta {
        code: VariableCode::WINDOW_TITLE,
        name: "WINDOW_TITLE",
        slot: 0x05,
        flags: VarFlags::STRING.union(VarFlags::CALC).union(VarFlags::EXTENDED),
    },
    VarMeta { code: VariableCode::__FILE__, name: "__FILE__", slot: 0x06, flags: F_CALC_STR },
    VarMeta { code: VariableCode::__FUNCTION__, name: "__FUNCTION__", slot: 0x07, flags: F_CALC_STR },
    VarMeta { code: VariableCode::MONEYLABEL, name: "MONEYLABEL", slot: 0x08, flags: F_CALC_STR },
    VarMeta { code: VariableCode::DRAWLINESTR, name: "DRAWLINESTR", slot: 0x09, flags: F_CALC_STR },
    VarMeta { code: VariableCode::EMUERA_VERSION, name: "EMUERA_VERSION", slot: 0x0A, flags: F_CALC_STR },
    VarMeta { code: VariableCode::LASTLOAD_TEXT, name: "LASTLOAD_TEXT", slot: 0x05, flags: F_CALC_STR },
    VarMeta { code: VariableCode::GAMEBASE_GAMECODE, name: "GAMEBASE_GAMECODE", slot: 0x00, flags: F_CALC_INT },
    VarMeta { code: VariableCode::GAMEBASE_VERSION, name: "GAMEBASE_VERSION", slot: 0x01, flags: F_CALC_INT },
    VarMeta { code: VariableCode::GAMEBASE_ALLOWVERSION, name: "GAMEBASE_ALLOWVERSION", slot: 0x02, flags: F_CALC_INT },
    VarMeta { code: VariableCode::GAMEBASE_DEFAULTCHARA, name: "GAMEBASE_DEFAULTCHARA", slot: 0x03, flags: F_CALC_INT },
    VarMeta { code: VariableCode::GAMEBASE_NOITEM, name: "GAMEBASE_NOITEM", slot: 0x04, flags: F_CALC_INT },
    VarMeta { code: VariableCode::LASTLOAD_VERSION, name: "LASTLOAD_VERSION", slot: 0x05, flags: F_CALC_INT },
    VarMeta { code: VariableCode::LASTLOAD_NO, name: "LASTLOAD_NO", slot: 0x06, flags: F_CALC_INT },
    VarMeta { code: VariableCode::__LINE__, name: "__LINE__", slot: 0x07, flags: F_CALC_INT },
    VarMeta { code: VariableCode::LINECOUNT, name: "LINECOUNT", slot: 0x08, flags: F_CALC_INT },
    VarMeta { code: VariableCode::ISTIMEOUT, name: "ISTIMEOUT", slot: 0x0B, flags: F_CALC_INT },
    VarMeta { code: VariableCode::__INT_MAX__, name: "__INT_MAX__", slot: 0x09, flags: F_CALC_INT },
    VarMeta { code: VariableCode::__INT_MIN__, name: "__INT_MIN__", slot: 0x0A, flags: F_CALC_INT },
];

fn lookup_map() -> &'static HashMap<&'static str, VariableCode> {
    static MAP: OnceLock<HashMap<&'static str, VariableCode>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::with_capacity(META_TABLE.len());
        for entry in META_TABLE {
            if !entry.name.starts_with("NOTUSE_") {
                map.insert(entry.name, entry.code);
            }
        }
        map
    })
}

impl VariableCode {
    fn meta(self) -> &'static VarMeta {
        &META_TABLE[self as usize]
    }

    pub fn from_name(name: &str, ignore_case: bool) -> Option<Self> {
        let map = lookup_map();
        if ignore_case {
            let up = name.to_ascii_uppercase();
            map.get(up.as_str()).copied()
        } else {
            map.get(name).copied()
        }
    }

    pub fn canonical_name(self) -> &'static str {
        self.meta().name
    }

    pub fn slot_index(self) -> usize {
        self.meta().slot
    }

    pub fn flags(self) -> VarFlags {
        self.meta().flags
    }

    pub fn can_forbid(self) -> bool {
        self.flags().contains(VarFlags::CAN_FORBID)
    }

    pub fn is_int(self) -> bool {
        self.flags().contains(VarFlags::INTEGER)
    }

    pub fn is_str(self) -> bool {
        self.flags().contains(VarFlags::STRING)
    }

    pub fn is_chara(self) -> bool {
        self.flags().contains(VarFlags::CHARACTER_DATA)
    }

    pub fn is_local(self) -> bool {
        self.flags().contains(VarFlags::LOCAL)
    }

    pub fn is_calc(self) -> bool {
        self.flags().contains(VarFlags::CALC)
    }

    pub fn is_array_1d(self) -> bool {
        self.flags().contains(VarFlags::ARRAY_1D)
    }

    pub fn is_array_2d(self) -> bool {
        self.flags().contains(VarFlags::ARRAY_2D)
    }

    pub fn is_array_3d(self) -> bool {
        self.flags().contains(VarFlags::ARRAY_3D)
    }

    /// `VariableToken.IsGlobal`: only `GLOBAL` / `GLOBALS`.
    pub fn is_global(self) -> bool {
        matches!(self, Self::GLOBAL | Self::GLOBALS)
    }

    /// `__SAVE_EXTENDED__`: saved by the extended-save mechanism.
    pub fn is_save_extended(self) -> bool {
        self.flags().contains(VarFlags::SAVE_EXTENDED)
    }

    /// `__UNCHANGEABLE__`.
    pub fn is_unchangeable(self) -> bool {
        self.flags().contains(VarFlags::UNCHANGEABLE)
    }

    /// `__CONSTANT__`: fully constant CSV-derived `*NAME` tables.
    pub fn is_const(self) -> bool {
        self.flags().contains(VarFlags::CONSTANT)
    }

    /// Mirrors the `IsSavedata` initialisation in `VariableToken.cs` for built-in variables.
    pub fn is_savedata(self) -> bool {
        if self.is_global() || self.is_save_extended() {
            return true;
        }
        let f = self.flags();
        if f.intersects(
            VarFlags::EXTENDED | VarFlags::CALC | VarFlags::UNCHANGEABLE | VarFlags::LOCAL,
        ) || self.canonical_name().starts_with("NOTUSE_")
        {
            return false;
        }
        if f.intersects(VarFlags::ARRAY_2D | VarFlags::ARRAY_3D) {
            return false;
        }
        let slot = self.slot_index();
        let limit = match (self.is_chara(), self.is_int(), self.is_array_1d()) {
            (true, true, false) => COUNT_SAVE_CHARACTER_INTEGER,
            (true, false, false) => COUNT_SAVE_CHARACTER_STRING,
            (true, true, true) => COUNT_SAVE_CHARACTER_INTEGER_ARRAY,
            (true, false, true) => COUNT_SAVE_CHARACTER_STRING_ARRAY,
            (false, true, false) => COUNT_SAVE_INTEGER,
            (false, false, false) => COUNT_SAVE_STRING,
            (false, true, true) => COUNT_SAVE_INTEGER_ARRAY,
            (false, false, true) => COUNT_SAVE_STRING_ARRAY,
        };
        slot < limit
    }

    /// Array dimensionality (0 for scalars).
    pub fn dimensions(self) -> u8 {
        if self.is_array_3d() {
            3
        } else if self.is_array_2d() {
            2
        } else if self.is_array_1d() {
            1
        } else {
            0
        }
    }

    pub fn all_defined() -> impl Iterator<Item = VariableCode> {
        META_TABLE
            .iter()
            .filter(|m| !m.name.starts_with("NOTUSE_"))
            .map(|m| m.code)
    }
}

/// `VariableIdentifier.GetExtSaveList`: `SAVE_EXTENDED` variables matching the given shape,
/// in declaration order. `dims` is 0 (scalar) or 1..=3.
pub fn ext_save_codes(chara: bool, is_str: bool, dims: u8) -> Vec<VariableCode> {
    VariableCode::all_defined()
        .filter(|c| {
            c.is_save_extended()
                && c.is_chara() == chara
                && c.is_str() == is_str
                && c.dimensions() == dims
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ext_save_codes_and_flags() {
        let codes = ext_save_codes(false, false, 1);
        assert!(codes.contains(&VariableCode::RANDDATA));
        assert!(ext_save_codes(true, true, 0).contains(&VariableCode::NICKNAME));
        assert!(ext_save_codes(false, true, 1).contains(&VariableCode::TSTR));
        assert!(VariableCode::GLOBAL.is_global());
        assert!(VariableCode::GLOBAL.is_savedata());
        assert!(VariableCode::MONEY.is_savedata());
        assert!(!VariableCode::ITEMNAME.is_savedata());
        assert!(VariableCode::ITEMPRICE.is_unchangeable());
        assert!(VariableCode::ITEMNAME.is_const());
    }

    #[test]
    fn meta_table_indices_match_enum_discriminants() {
        for (idx, meta) in META_TABLE.iter().enumerate() {
            assert_eq!(meta.code as usize, idx, "mismatch at {}", meta.name);
        }
    }

    #[test]
    fn from_name_respects_ignore_case() {
        assert_eq!(
            VariableCode::from_name("cflag", true),
            Some(VariableCode::CFLAG)
        );
        assert_eq!(VariableCode::from_name("cflag", false), None);
        assert_eq!(
            VariableCode::from_name("__FILE__", false),
            Some(VariableCode::__FILE__)
        );
        assert_eq!(VariableCode::from_name("NOTUSE_14", true), None);
    }
}
