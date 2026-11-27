use serde::{Deserialize, Serialize};

/// Type tag for an Emuera expression or variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValueType {
    Int,
    Str,
}

impl ValueType {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Int => "整数",
            Self::Str => "文字列",
        }
    }
}

/// Signature metadata for every built-in expression method (`Creator.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinMethodMeta {
    pub id: BuiltinMethodId,
    pub name: &'static str,
    pub return_type: ValueType,
    pub can_restructure: bool,
    pub has_unique_restructure: bool,
}

macro_rules! define_builtin_methods {
    ($(($variant:ident, $name:literal, $ret:expr, $restruct:expr, $uniq:expr)),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum BuiltinMethodId {
            $($variant,)*
        }

        pub const BUILTIN_METHODS: &[BuiltinMethodMeta] = &[
            $(
                BuiltinMethodMeta {
                    id: BuiltinMethodId::$variant,
                    name: $name,
                    return_type: $ret,
                    can_restructure: $restruct,
                    has_unique_restructure: $uniq,
                },
            )*
        ];

        impl BuiltinMethodId {
            pub fn meta(self) -> &'static BuiltinMethodMeta {
                &BUILTIN_METHODS[self as usize]
            }

            pub fn canonical_name(self) -> &'static str {
                self.meta().name
            }

            pub fn return_type(self) -> ValueType {
                self.meta().return_type
            }

            pub fn can_restructure(self) -> bool {
                self.meta().can_restructure
            }

            pub fn has_unique_restructure(self) -> bool {
                self.meta().has_unique_restructure
            }
        }
    };
}

use ValueType::{Int, Str};

impl BuiltinMethodId {
    pub fn is_llm_opt_in(self) -> bool {
        matches!(
            self,
            Self::LlmReady
                | Self::LlmLastError
                | Self::LlmCharaBrief
                | Self::LlmJsonInt
                | Self::LlmJsonStr
                | Self::LlmJsonBool
                | Self::LlmEscapeHtml
        )
    }
}

define_builtin_methods! {
    // Character data & CSV queries
    (GetChara, "GETCHARA", Int, false, false),
    (GetSpChara, "GETSPCHARA", Int, false, false),
    (CsvName, "CSVNAME", Str, true, false),
    (CsvCallName, "CSVCALLNAME", Str, true, false),
    (CsvNickName, "CSVNICKNAME", Str, true, false),
    (CsvMasterName, "CSVMASTERNAME", Str, true, false),
    (CsvCStr, "CSVCSTR", Str, true, false),
    (CsvBase, "CSVBASE", Int, true, false),
    (CsvAbl, "CSVABL", Int, true, false),
    (CsvMark, "CSVMARK", Int, true, false),
    (CsvExp, "CSVEXP", Int, true, false),
    (CsvRelation, "CSVRELATION", Int, true, false),
    (CsvTalent, "CSVTALENT", Int, true, false),
    (CsvCFlag, "CSVCFLAG", Int, true, false),
    (CsvEquip, "CSVEQUIP", Int, true, false),
    (CsvJuel, "CSVJUEL", Int, true, false),
    (FindChara, "FINDCHARA", Int, false, false),
    (FindLastChara, "FINDLASTCHARA", Int, false, false),
    (ExistCsv, "EXISTCSV", Int, true, false),

    // General / console / save queries
    (VarSize, "VARSIZE", Int, true, true),
    (ChkFont, "CHKFONT", Int, true, false),
    (ChkData, "CHKDATA", Int, false, false),
    (IsSkip, "ISSKIP", Int, false, false),
    (MouseSkip, "MOUSESKIP", Int, false, false),
    (MesSkip, "MESSKIP", Int, false, false),
    (GetColor, "GETCOLOR", Int, false, false),
    (GetDefColor, "GETDEFCOLOR", Int, true, false),
    (GetFocusColor, "GETFOCUSCOLOR", Int, true, false),
    (GetBgColor, "GETBGCOLOR", Int, false, false),
    (GetDefBgColor, "GETDEFBGCOLOR", Int, true, false),
    (GetStyle, "GETSTYLE", Int, false, false),
    (GetFont, "GETFONT", Str, false, false),
    (BarStr, "BARSTR", Str, true, false),
    (CurrentAlign, "CURRENTALIGN", Str, false, false),
    (CurrentRedraw, "CURRENTREDRAW", Int, false, false),
    (ColorFromName, "COLOR_FROMNAME", Int, true, false),
    (ColorFromRgb, "COLOR_FROMRGB", Int, true, false),
    (ChkCharaData, "CHKCHARADATA", Int, false, false),
    (FindCharaData, "FIND_CHARADATA", Int, false, false),

    // Constants & time
    (MoneyStr, "MONEYSTR", Str, true, false),
    (PrintCPerLine, "PRINTCPERLINE", Int, true, false),
    (PrintCLength, "PRINTCLENGTH", Int, true, false),
    (SaveNos, "SAVENOS", Int, true, false),
    (GetTime, "GETTIME", Int, false, false),
    (GetTimes, "GETTIMES", Str, false, false),
    (GetMillisecond, "GETMILLISECOND", Int, false, false),
    (GetSecond, "GETSECOND", Int, false, false),

    // Math
    (Rand, "RAND", Int, false, false),
    (Min, "MIN", Int, true, false),
    (Max, "MAX", Int, true, false),
    (Abs, "ABS", Int, true, false),
    (Power, "POWER", Int, true, false),
    (Sqrt, "SQRT", Int, true, false),
    (Cbrt, "CBRT", Int, true, false),
    (Log, "LOG", Int, true, false),
    (Log10, "LOG10", Int, true, false),
    (Exponent, "EXPONENT", Int, true, false),
    (Sign, "SIGN", Int, true, false),
    (Limit, "LIMIT", Int, true, false),

    // Variable & array operations
    (SumArray, "SUMARRAY", Int, false, false),
    (SumCArray, "SUMCARRAY", Int, false, false),
    (Match, "MATCH", Int, false, true),
    (CMatch, "CMATCH", Int, false, true),
    (GroupMatch, "GROUPMATCH", Int, false, false),
    (NoSames, "NOSAMES", Int, false, false),
    (AllSames, "ALLSAMES", Int, false, false),
    (MaxArray, "MAXARRAY", Int, false, false),
    (MaxCArray, "MAXCARRAY", Int, false, false),
    (MinArray, "MINARRAY", Int, false, false),
    (MinCArray, "MINCARRAY", Int, false, false),
    (GetBit, "GETBIT", Int, true, false),
    (GetNum, "GETNUM", Int, true, true),
    (ErdName, "ERDNAME", Str, true, true),
    (GetPalamLv, "GETPALAMLV", Int, false, false),
    (GetExpLv, "GETEXPLV", Int, false, false),
    (FindElement, "FINDELEMENT", Int, true, true),
    (FindLastElement, "FINDLASTELEMENT", Int, true, true),
    (InRange, "INRANGE", Int, true, false),
    (InRangeArray, "INRANGEARRAY", Int, false, false),
    (InRangeCArray, "INRANGECARRAY", Int, false, false),
    (GetNumB, "GETNUMB", Int, true, true),
    (ArrayMSort, "ARRAYMSORT", Int, false, true),

    // Strings & config
    (StrLenS, "STRLENS", Int, true, false),
    (StrLenSU, "STRLENSU", Int, true, false),
    (SubString, "SUBSTRING", Str, true, false),
    (SubStringU, "SUBSTRINGU", Str, true, false),
    (StrFind, "STRFIND", Int, true, false),
    (StrFindU, "STRFINDU", Int, true, false),
    (StrCount, "STRCOUNT", Int, true, false),
    (ToStr, "TOSTR", Str, true, false),
    (ToInt, "TOINT", Int, true, false),
    (ToUpper, "TOUPPER", Str, true, false),
    (ToLower, "TOLOWER", Str, true, false),
    (ToHalf, "TOHALF", Str, true, false),
    (ToFull, "TOFULL", Str, true, false),
    (LineIsEmpty, "LINEISEMPTY", Int, false, false),
    (Replace, "REPLACE", Str, true, false),
    (Unicode, "UNICODE", Str, true, false),
    (UnicodeByte, "UNICODEBYTE", Int, true, false),
    (Convert, "CONVERT", Str, true, false),
    (IsNumeric, "ISNUMERIC", Int, true, false),
    (Escape, "ESCAPE", Str, true, false),
    (EncodeToUni, "ENCODETOUNI", Int, true, false),
    (CharAtU, "CHARATU", Str, true, false),
    (GetLineStr, "GETLINESTR", Str, true, false),
    (StrForm, "STRFORM", Str, true, true),
    (StrJoin, "STRJOIN", Str, true, true),
    (GetConfig, "GETCONFIG", Int, true, false),
    (GetConfigS, "GETCONFIGS", Str, true, false),

    // HTML
    (HtmlGetPrintedStr, "HTML_GETPRINTEDSTR", Str, false, false),
    (HtmlPopPrintingStr, "HTML_POPPRINTINGSTR", Str, false, false),
    (HtmlToPlainText, "HTML_TOPLAINTEXT", Str, false, false),
    (HtmlEscape, "HTML_ESCAPE", Str, false, false),

    // Sprites, graphics, window input & text files
    (SpriteCreated, "SPRITECREATED", Int, false, false),
    (SpriteWidth, "SPRITEWIDTH", Int, false, false),
    (SpriteHeight, "SPRITEHEIGHT", Int, false, false),
    (SpriteMove, "SPRITEMOVE", Int, false, false),
    (SpriteSetPos, "SPRITESETPOS", Int, false, false),
    (SpritePosX, "SPRITEPOSX", Int, false, false),
    (SpritePosY, "SPRITEPOSY", Int, false, false),
    (ClientWidth, "CLIENTWIDTH", Int, false, false),
    (ClientHeight, "CLIENTHEIGHT", Int, false, false),
    (GetKey, "GETKEY", Int, false, false),
    (GetKeyTriggered, "GETKEYTRIGGERED", Int, false, false),
    (MouseX, "MOUSEX", Int, false, false),
    (MouseY, "MOUSEY", Int, false, false),
    (IsActive, "ISACTIVE", Int, false, false),
    (SaveText, "SAVETEXT", Int, false, false),
    (LoadText, "LOADTEXT", Str, false, false),
    // EM+EE Phase 2 (methods/reflect.rs)
    (ExistFunction, "EXISTFUNCTION", Int, false, false),
    (ExistMeth, "EXISTMETH", Int, false, false),
    (GetMeth, "GETMETH", Int, false, false),
    (GetMethS, "GETMETHS", Str, false, false),
    (ExistVar, "EXISTVAR", Int, false, false),
    (EnumFuncBeginsWith, "ENUMFUNCBEGINSWITH", Int, false, false),
    (EnumFuncEndsWith, "ENUMFUNCENDSWITH", Int, false, false),
    (EnumFuncWith, "ENUMFUNCWITH", Int, false, false),
    (EnumVarBeginsWith, "ENUMVARBEGINSWITH", Int, false, false),
    (EnumVarEndsWith, "ENUMVARENDSWITH", Int, false, false),
    (EnumVarWith, "ENUMVARWITH", Int, false, false),
    (EnumMacroBeginsWith, "ENUMMACROBEGINSWITH", Int, false, false),
    (EnumMacroEndsWith, "ENUMMACROENDSWITH", Int, false, false),
    (EnumMacroWith, "ENUMMACROWITH", Int, false, false),
    (IsDefined, "ISDEFINED", Int, false, false),
    (GetVar, "GETVAR", Int, false, false),
    (GetVarS, "GETVARS", Str, false, false),
    (SetVar, "SETVAR", Int, false, false),
    (VarSetEx, "VARSETEX", Int, false, false),
    (RegExpMatch, "REGEXPMATCH", Int, false, false),
    (EnumFiles, "ENUMFILES", Int, false, false),
    (ExistFile, "EXISTFILE", Int, false, false),
    (GetMemoryUsage, "GETMEMORYUSAGE", Int, false, false),
    (ClearMemory, "CLEARMEMORY", Int, false, false),
    (GetDoingFunction, "GETDOINGFUNCTION", Str, false, false),
    (GetDisplayLine, "GETDISPLAYLINE", Str, false, false),
    (HtmlStringLen, "HTML_STRINGLEN", Int, false, false),
    (HtmlStringLines, "HTML_STRINGLINES", Int, false, false),
    (HtmlSubString, "HTML_SUBSTRING", Str, false, false),
    (GCreated, "GCREATED", Int, false, false),
    (GWidth, "GWIDTH", Int, false, false),
    (GHeight, "GHEIGHT", Int, false, false),
    (GGetColor, "GGETCOLOR", Int, false, false),
    (SpriteGetColor, "SPRITEGETCOLOR", Int, false, false),
    (GCreate, "GCREATE", Int, false, false),
    (GCreateFromFile, "GCREATEFROMFILE", Int, false, false),
    (GDispose, "GDISPOSE", Int, false, false),
    (GClear, "GCLEAR", Int, false, false),
    (GFillRectangle, "GFILLRECTANGLE", Int, false, false),
    (GDrawSprite, "GDRAWSPRITE", Int, false, true),
    (GSetColor, "GSETCOLOR", Int, false, false),
    (GDrawG, "GDRAWG", Int, false, true),
    (GDrawGWithMask, "GDRAWGWITHMASK", Int, false, false),
    (GSetBrush, "GSETBRUSH", Int, false, false),
    (GSetFont, "GSETFONT", Int, false, false),
    (GSetPen, "GSETPEN", Int, false, false),
    (SpriteCreate, "SPRITECREATE", Int, false, false),
    (SpriteDispose, "SPRITEDISPOSE", Int, false, false),
    (CbgSetG, "CBGSETG", Int, false, false),
    (CbgSetSprite, "CBGSETSPRITE", Int, false, false),
    (CbgClear, "CBGCLEAR", Int, false, false),
    (CbgClearButton, "CBGCLEARBUTTON", Int, false, false),
    (CbgRemoveRange, "CBGREMOVERANGE", Int, false, false),
    (CbgRemoveBMap, "CBGREMOVEBMAP", Int, false, false),
    (CbgSetBMapG, "CBGSETBMAPG", Int, false, false),
    (CbgSetButtonSprite, "CBGSETBUTTONSPRITE", Int, false, false),
    (GSave, "GSAVE", Int, false, false),
    (GLoad, "GLOAD", Int, false, false),
    (SpriteAnimeCreate, "SPRITEANIMECREATE", Int, false, false),
    (SpriteAnimeAddFrame, "SPRITEANIMEADDFRAME", Int, false, false),
    (SetAnimeTimer, "SETANIMETIMER", Int, false, false),

    // Opt-in LLM queries
    (LlmReady, "LLM_READY", Int, false, false),
    (LlmLastError, "LLM_LAST_ERROR", Str, false, false),
    (LlmCharaBrief, "LLM_CHARA_BRIEF", Str, false, false),
    (LlmJsonInt, "LLM_JSON_INT", Int, false, false),
    (LlmJsonStr, "LLM_JSON_STR", Str, false, false),
    (LlmJsonBool, "LLM_JSON_BOOL", Int, false, false),
    (LlmEscapeHtml, "LLM_ESCAPE_HTML", Str, false, false),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_discriminants_match_table_indices() {
        for (idx, meta) in BUILTIN_METHODS.iter().enumerate() {
            assert_eq!(meta.id as usize, idx, "mismatch at {}", meta.name);
        }
        assert_eq!(BUILTIN_METHODS.len(), 197);
    }
}
