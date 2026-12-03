use crate::argument::{FunctionParam, InstructionArg};
use crate::ident::{IdentifierDictionary, UserMethodParam, UserMethodSignature};
use crate::instruction::FunctionCode;
use crate::value::ValueType;
use emuera_core::{Config, DiagnosticSink, PositionRef, ScriptPosition, WarningLevel};
use emuera_data::UserDefinedVarDef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Stable handle to a loaded `@FUNCTION` inside `Program::labels`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LabelId(pub usize);

/// Stable handle to a line inside `FunctionLabel::lines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LineId {
    pub label: LabelId,
    pub index: usize,
}

const NO_INDEX: u32 = u32::MAX;

static VOID_ARG: InstructionArg = InstructionArg::Void;

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<InstructionArg>();
};

fn is_void_sentinel(ptr: *const InstructionArg) -> bool {
    std::ptr::eq(ptr, &raw const VOID_ARG)
}

/// Lazily populated, lock-free cached instruction argument (0 heap allocs for `Void` / uninitialized).
pub struct LazyArg(AtomicPtr<InstructionArg>);

// SAFETY: `InstructionArg: Send + Sync`, `VOID_ARG` is immutable static data, and heap pointers are
// exclusively owned and freed on drop or cleared sequentially.
unsafe impl Send for LazyArg {}
unsafe impl Sync for LazyArg {}

impl LazyArg {
    pub const fn empty() -> Self {
        Self(AtomicPtr::new(std::ptr::null_mut()))
    }

    pub fn void() -> Self {
        Self(AtomicPtr::new(&raw const VOID_ARG as *mut InstructionArg))
    }

    pub fn from_arg(arg: InstructionArg) -> Self {
        if matches!(arg, InstructionArg::Void) {
            Self::void()
        } else {
            Self(AtomicPtr::new(Box::into_raw(Box::new(arg))))
        }
    }

    pub fn get(&self) -> Option<&InstructionArg> {
        let ptr = self.0.load(Ordering::Acquire);
        if ptr.is_null() {
            None
        } else {
            // SAFETY: non-null points either to `&VOID_ARG` or a heap `Box<InstructionArg>` valid for `&self`.
            Some(unsafe { &*ptr })
        }
    }

    pub fn get_mut(&mut self) -> Option<&mut InstructionArg> {
        let ptr = *self.0.get_mut();
        if ptr.is_null() {
            return None;
        }
        if is_void_sentinel(ptr) {
            let boxed = Box::into_raw(Box::new(InstructionArg::Void));
            *self.0.get_mut() = boxed;
            // SAFETY: freshly allocated unique `Box<InstructionArg>`.
            return Some(unsafe { &mut *boxed });
        }
        // SAFETY: `&mut self` ensures exclusive access to the owned heap `Box<InstructionArg>`.
        Some(unsafe { &mut *ptr })
    }

    pub fn set(&mut self, arg: InstructionArg) {
        self.clear();
        *self.0.get_mut() = if matches!(arg, InstructionArg::Void) {
            &raw const VOID_ARG as *mut InstructionArg
        } else {
            Box::into_raw(Box::new(arg))
        };
    }

    pub fn clear(&mut self) {
        let old = *self.0.get_mut();
        if !old.is_null() && !is_void_sentinel(old) {
            // SAFETY: non-null, non-sentinel was created via `Box::into_raw`.
            unsafe { drop(Box::from_raw(old)) };
        }
        *self.0.get_mut() = std::ptr::null_mut();
    }

    pub fn get_or_try_init<E>(
        &self,
        init: impl FnOnce() -> Result<InstructionArg, E>,
    ) -> Result<&InstructionArg, E> {
        if let Some(existing) = self.get() {
            return Ok(existing);
        }
        let built = init()?;
        let new_ptr = if matches!(built, InstructionArg::Void) {
            &raw const VOID_ARG as *mut InstructionArg
        } else {
            Box::into_raw(Box::new(built))
        };
        match self.0.compare_exchange(
            std::ptr::null_mut(),
            new_ptr,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                // SAFETY: `new_ptr` was just published and remains valid until `&mut self` drop/clear.
                Ok(unsafe { &*new_ptr })
            }
            Err(existing) => {
                if !is_void_sentinel(new_ptr) {
                    // SAFETY: lost CAS race; `new_ptr` was never shared.
                    unsafe { drop(Box::from_raw(new_ptr)) };
                }
                // SAFETY: `existing` was published with `Release` and cannot be modified while `&self` is borrowed.
                Ok(unsafe { &*existing })
            }
        }
    }
}

impl Default for LazyArg {
    fn default() -> Self {
        Self::empty()
    }
}

impl Drop for LazyArg {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Clone for LazyArg {
    fn clone(&self) -> Self {
        match self.get() {
            None => Self::empty(),
            Some(arg) => Self::from_arg(arg.clone()),
        }
    }
}

impl PartialEq for LazyArg {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl fmt::Debug for LazyArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LazyArg").field(&self.get()).finish()
    }
}

impl Serialize for LazyArg {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.get().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LazyArg {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<InstructionArg>::deserialize(deserializer)
            .map(|opt| opt.map_or_else(Self::empty, Self::from_arg))
    }
}

/// Rare / cold-path instruction metadata boxed out of [`InstructionNode`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InstructionExtra {
    pub case_jumps: Box<[u32]>,
    pub jump_to_event: Option<Box<str>>,
    pub err_message: Option<Box<str>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstructionNode {
    pub raw_arg: Box<str>,
    pub arg: LazyArg,
    pub extra: Option<Box<InstructionExtra>>,
    jump_to_line: u32,
    jump_to_end: u32,
    jump_to_label: u32,
    pub code: FunctionCode,
    pub is_error: bool,
}

impl InstructionNode {
    pub fn new(code: FunctionCode, raw_arg: impl Into<String>) -> Self {
        Self {
            raw_arg: raw_arg.into().into_boxed_str(),
            arg: LazyArg::empty(),
            extra: None,
            jump_to_line: NO_INDEX,
            jump_to_end: NO_INDEX,
            jump_to_label: NO_INDEX,
            code,
            is_error: false,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        let msg: Box<str> = message.into().into_boxed_str();
        Self {
            raw_arg: Box::from(""),
            arg: LazyArg::empty(),
            extra: Some(Box::new(InstructionExtra {
                err_message: Some(msg),
                ..InstructionExtra::default()
            })),
            jump_to_line: NO_INDEX,
            jump_to_end: NO_INDEX,
            jump_to_label: NO_INDEX,
            code: FunctionCode::Null,
            is_error: true,
        }
    }

    pub fn mark_error(&mut self, msg: impl Into<String>) {
        self.is_error = true;
        self.extra.get_or_insert_with(Default::default).err_message =
            Some(msg.into().into_boxed_str());
    }

    pub fn set_arg(&mut self, arg: InstructionArg) {
        self.arg.set(arg);
        self.raw_arg = Box::from("");
    }

    pub fn jump_to_line(&self) -> Option<usize> {
        (self.jump_to_line != NO_INDEX).then_some(self.jump_to_line as usize)
    }

    pub fn set_jump_to_line(&mut self, v: Option<usize>) {
        self.jump_to_line = v.map_or(NO_INDEX, |i| u32::try_from(i).expect("line index overflow"));
    }

    pub fn jump_to_end(&self) -> Option<usize> {
        (self.jump_to_end != NO_INDEX).then_some(self.jump_to_end as usize)
    }

    pub fn set_jump_to_end(&mut self, v: Option<usize>) {
        self.jump_to_end = v.map_or(NO_INDEX, |i| u32::try_from(i).expect("line index overflow"));
    }

    pub fn jump_to_label(&self) -> Option<LabelId> {
        (self.jump_to_label != NO_INDEX).then_some(LabelId(self.jump_to_label as usize))
    }

    pub fn set_jump_to_label(&mut self, v: Option<LabelId>) {
        self.jump_to_label =
            v.map_or(NO_INDEX, |id| u32::try_from(id.0).expect("label index overflow"));
    }

    pub fn case_jumps(&self) -> &[u32] {
        self.extra.as_deref().map_or(&[], |e| &e.case_jumps)
    }

    pub fn push_case_jump(&mut self, idx: usize) {
        let extra = self.extra.get_or_insert_with(Default::default);
        let mut jumps = std::mem::take(&mut extra.case_jumps).into_vec();
        jumps.push(u32::try_from(idx).expect("line index overflow"));
        extra.case_jumps = jumps.into_boxed_slice();
    }

    pub fn jump_to_event(&self) -> Option<&str> {
        self.extra
            .as_deref()
            .and_then(|e| e.jump_to_event.as_deref())
    }

    pub fn set_jump_to_event(&mut self, v: Option<String>) {
        match v {
            Some(ev) => {
                self.extra.get_or_insert_with(Default::default).jump_to_event =
                    Some(ev.into_boxed_str());
            }
            None => {
                if let Some(extra) = self.extra.as_deref_mut() {
                    extra.jump_to_event = None;
                }
            }
        }
    }

    pub fn err_message(&self) -> Option<&str> {
        self.extra
            .as_deref()
            .and_then(|e| e.err_message.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GotoLabelData {
    pub name: Box<str>,
    pub key: Box<str>,
    pub is_duplicate: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InvalidLineData {
    pub raw: Box<str>,
    pub message: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LineKind {
    Instruction(InstructionNode),
    GotoLabel(Box<GotoLabelData>),
    Invalid(Box<InvalidLineData>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogicalLine {
    pub line_no: i32,
    pub kind: LineKind,
}

impl LogicalLine {
    pub fn is_error(&self) -> bool {
        match &self.kind {
            LineKind::GotoLabel(g) => g.is_duplicate,
            LineKind::Instruction(node) => node.is_error,
            LineKind::Invalid(_) => true,
        }
    }

    pub fn as_instruction(&self) -> Option<&InstructionNode> {
        match &self.kind {
            LineKind::Instruction(node) => Some(node),
            _ => None,
        }
    }

    pub fn as_instruction_mut(&mut self) -> Option<&mut InstructionNode> {
        match &mut self.kind {
            LineKind::Instruction(node) => Some(node),
            _ => None,
        }
    }
}

/// Private `#DIM` definitions of a function in definition order (see `FunctionLabel::private_vars`).
pub type PrivateVarDefs = indexmap::IndexMap<String, UserDefinedVarDef, rustc_hash::FxBuildHasher>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionLabel {
    pub id: LabelId,
    pub name: String,
    pub key: String,
    pub position: ScriptPosition,
    pub file_order: usize,
    pub is_event: bool,
    pub is_system: bool,
    pub is_only: bool,
    pub is_pri: bool,
    pub is_later: bool,
    pub is_single: bool,
    pub method_return_type: Option<ValueType>,
    pub local_length: Option<usize>,
    pub locals_length: Option<usize>,
    pub arg_length: Option<usize>,
    pub args_length: Option<usize>,
    pub raw_arg_text: String,
    pub params: Vec<FunctionParam>,
    /// Keyed by normalized variable name (`idents.norm_var(&def.name)`). The definition order
    /// index is the slot of the variable in a frame's / label's private storage.
    pub private_vars: PrivateVarDefs,
    pub lines: Vec<LogicalLine>,
    /// `$LABEL` key (`idents.norm_func(name)`) -> line index within `lines`.
    pub goto_labels: HashMap<String, usize>,
    pub depth: Option<u32>,
    pub is_called: bool,
    pub is_overloaded: bool,
    pub is_error: bool,
    pub err_message: Option<String>,
}

impl FunctionLabel {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: LabelId,
        name: String,
        key: String,
        raw_arg_text: String,
        position: ScriptPosition,
        file_order: usize,
        is_event: bool,
        is_system: bool,
    ) -> Self {
        Self {
            id,
            name,
            key,
            position,
            file_order,
            is_event,
            is_system,
            is_only: false,
            is_pri: false,
            is_later: false,
            is_single: false,
            method_return_type: None,
            local_length: None,
            locals_length: None,
            arg_length: None,
            args_length: None,
            raw_arg_text,
            params: Vec::new(),
            private_vars: Default::default(),
            lines: Vec::new(),
            goto_labels: HashMap::new(),
            depth: None,
            is_called: false,
            is_overloaded: false,
            is_error: false,
            err_message: None,
        }
    }

    pub fn mark_error(&mut self, msg: impl Into<String>) {
        self.is_error = true;
        self.err_message = Some(msg.into());
    }

    pub fn add_goto_label(&mut self, name: &str, key: String, line_idx: usize) -> Result<(), String> {
        if let Some(&prev_idx) = self.goto_labels.get(&key) {
            let prev_line = self
                .lines
                .get(prev_idx)
                .map(|l| l.line_no)
                .unwrap_or(0);
            return Err(format!(
                "ラベル\"${name}\"は既に{prev_line}行目で定義されています"
            ));
        }
        self.goto_labels.insert(key, line_idx);
        Ok(())
    }

    pub fn line_position(&self, line_idx: usize) -> ScriptPosition {
        let line_no = self
            .lines
            .get(line_idx)
            .map_or(self.position.line_no, |l| l.line_no);
        ScriptPosition::new(self.position.filename.clone(), line_no)
    }

    pub fn line_pos_ref(&self, line_idx: usize) -> PositionRef<'_> {
        let line_no = self
            .lines
            .get(line_idx)
            .map_or(self.position.line_no, |l| l.line_no);
        PositionRef::new(&self.position.filename, line_no)
    }

    pub fn pos_for_line(&self, line_no: i32) -> ScriptPosition {
        ScriptPosition::new(self.position.filename.clone(), line_no)
    }

    pub fn to_user_method_signature(&self) -> Option<UserMethodSignature> {
        let ret_type = self.method_return_type?;
        let params = self
            .params
            .iter()
            .map(|p| UserMethodParam {
                value_type: p.var.value_type,
                is_ref: p.is_ref,
                ref_dims: p.ref_dims,
                ref_is_chara: p.ref_is_chara,
                default_val: p.default_val.clone(),
            })
            .collect();
        Some(UserMethodSignature {
            ret_type,
            params,
            unchecked_args: false,
        })
    }
}

/// Event dispatch buckets matching `LabelDictionary.SortLabels`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventLabelBucket {
    pub only_label: Option<LabelId>,
    pub pri_labels: Vec<LabelId>,
    pub normal_labels: Vec<LabelId>,
    pub later_labels: Vec<LabelId>,
}

impl EventLabelBucket {
    /// Execution order respecting `#ONLY` vs `#PRI` -> normal -> `#LATER`.
    pub fn ordered_labels(&self) -> Vec<LabelId> {
        if let Some(only) = self.only_label {
            return vec![only];
        }
        let mut out = Vec::with_capacity(
            self.pri_labels.len() + self.normal_labels.len() + self.later_labels.len(),
        );
        out.extend_from_slice(&self.pri_labels);
        out.extend_from_slice(&self.normal_labels);
        out.extend_from_slice(&self.later_labels);
        out
    }
}

/// Complete loaded & linked ERB program IR (`LabelDictionary.cs` + `ErbLoader.cs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub labels: Vec<FunctionLabel>,
    pub event_labels: BTreeMap<String, EventLabelBucket>,
    pub non_event_labels: HashMap<String, LabelId>,
    pub overloads: HashMap<String, Vec<LabelId>>,
    /// ENUMFUNC* 用のソート・重複除去済み関数名 (初回参照時に作成)。
    #[serde(skip)]
    pub function_name_cache: FunctionNameCache,
    /// EXISTFUNCTION 用: 関数名 → 最初のラベル (完全一致 / 大文字化)。初回参照時に作成。
    #[serde(skip)]
    pub function_lookup_cache: FunctionLookupCache,
}

/// 関数名 → ラベルの索引キャッシュ ([`FunctionNameCache`] と同じく比較・複製では無視)。
#[derive(Debug, Default)]
pub struct FunctionLookupCache(std::sync::OnceLock<(HashMap<String, LabelId>, HashMap<String, LabelId>)>);

impl Clone for FunctionLookupCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for FunctionLookupCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// 関数名一覧のキャッシュ。ラベル名はロード後に変わらないので一度だけ作る。
/// 比較・複製ではキャッシュ内容を無視する (Program の同値性に影響させない)。
#[derive(Debug, Default)]
pub struct FunctionNameCache(std::sync::OnceLock<Vec<String>>);

impl Clone for FunctionNameCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for FunctionNameCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Program {
    /// ソート・重複除去済みの関数名 (EM+EE `ENUMFUNCBEGINSWITH` など)。毎回 14k 件を複製・ソートしていたのを一度だけにする。
    /// ラベル順で最初に名前が一致するラベル (`ignore_case` なら大文字化して比較)。
    /// 以前は呼び出しのたびに全ラベルを線形走査していた (EXISTFUNCTION で 1 回 20µs 超)。
    pub fn find_label_by_name(&self, name: &str, ignore_case: bool) -> Option<LabelId> {
        let (exact, upper) = self.function_lookup_cache.0.get_or_init(|| {
            let (mut exact, mut upper) = (HashMap::new(), HashMap::new());
            for (i, l) in self.labels.iter().enumerate() {
                exact.entry(l.name.clone()).or_insert(LabelId(i));
                upper.entry(l.name.to_uppercase()).or_insert(LabelId(i));
            }
            (exact, upper)
        });
        let hit = exact.get(name).copied();
        if !ignore_case {
            return hit;
        }
        // 元の実装は「完全一致 または 大文字化一致」の最初のラベルを返していた。
        match (hit, upper.get(&name.to_uppercase()).copied()) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        }
    }

    pub fn sorted_function_names(&self) -> &[String] {
        self.function_name_cache.0.get_or_init(|| {
            let mut names: Vec<String> = self.labels.iter().map(|l| l.name.clone()).collect();
            names.sort();
            names.dedup();
            names
        })
    }

    pub fn get_label(&self, id: LabelId) -> &FunctionLabel {
        &self.labels[id.0]
    }

    pub fn get_label_mut(&mut self, id: LabelId) -> &mut FunctionLabel {
        &mut self.labels[id.0]
    }

    pub fn resolve_non_event(&self, key: &str) -> Option<LabelId> {
        self.non_event_labels.get(key).copied()
    }

    pub fn event_bucket(&self, key: &str) -> Option<&EventLabelBucket> {
        self.event_labels.get(key)
    }

    pub fn function_count(&self) -> usize {
        self.labels.len()
    }

    pub fn total_lines(&self) -> usize {
        self.labels.iter().map(|l| l.lines.len()).sum()
    }

    pub fn instruction_count(&self) -> usize {
        self.labels
            .iter()
            .flat_map(|l| l.lines.iter())
            .filter(|line| matches!(line.kind, LineKind::Instruction(_)))
            .count()
    }

    /// Groups loaded labels into event buckets and non-event map, handling overloads, `#ONLY`/`#PRI`/`#LATER`,
    /// and registering `#FUNCTION`/`#FUNCTIONS` signatures on `idents` (`LabelDictionary.SortLabels`).
    pub fn sort_labels(
        &mut self,
        idents: &mut IdentifierDictionary,
        config: &Config,
        diag: &mut DiagnosticSink,
    ) {
        self.event_labels.clear();
        self.non_event_labels.clear();
        self.overloads.clear();

        // Sort deterministic order before bucketing: file_order, then line_no.
        // We keep label ids stable in self.labels and record sorted LabelId indices.
        let mut sorted_ids: Vec<LabelId> = (0..self.labels.len()).map(LabelId).collect();
        sorted_ids.sort_by_key(|&id| {
            let l = &self.labels[id.0];
            (l.file_order, l.position.line_no)
        });

        let mut max_event_local: HashMap<String, usize> = HashMap::new();
        let mut max_event_locals: HashMap<String, usize> = HashMap::new();

        for id in sorted_ids {
            let (
                key,
                name,
                pos,
                is_event,
                is_err,
                is_only,
                is_pri,
                is_later,
                is_method,
                local_len,
                locals_len,
            ) = {
                let l = &self.labels[id.0];
                (
                    l.key.clone(),
                    l.name.clone(),
                    l.position.clone(),
                    l.is_event,
                    l.is_error,
                    l.is_only,
                    l.is_pri,
                    l.is_later,
                    l.method_return_type.is_some(),
                    l.local_length,
                    l.locals_length,
                )
            };
            if is_err {
                continue;
            }
            if is_event {
                if let Some(n) = local_len {
                    max_event_local
                        .entry(key.clone())
                        .and_modify(|v| *v = (*v).max(n))
                        .or_insert(n);
                }
                if let Some(n) = locals_len {
                    max_event_locals
                        .entry(key.clone())
                        .and_modify(|v| *v = (*v).max(n))
                        .or_insert(n);
                }
                let bucket = self.event_labels.entry(key.clone()).or_default();
                if is_only {
                    if bucket.only_label.is_some() {
                        diag.warn(
                            format!("イベント関数@{name}に#ONLYが複数指定されています"),
                            Some(pos),
                            WarningLevel::Warn,
                        );
                    } else {
                        bucket.only_label = Some(id);
                    }
                    continue;
                }
                if is_pri {
                    bucket.pri_labels.push(id);
                }
                if is_later {
                    bucket.later_labels.push(id);
                }
                if !is_pri && !is_later {
                    bucket.normal_labels.push(id);
                }
            } else if let Some(&existing_id) = self.non_event_labels.get(&key) {
                self.labels[id.0].is_overloaded = true;
                let existing_pos = self.labels[existing_id.0].position.clone();
                self.overloads.entry(key.clone()).or_default().push(id);
                if !config.allow_function_overloading {
                    let msg = format!(
                        "関数@{name}は既に{}({}行目)で定義されています",
                        existing_pos.filename, existing_pos.line_no
                    );
                    self.labels[id.0].mark_error(msg.clone());
                    diag.warn(msg, Some(pos), WarningLevel::Error);
                } else if config.warn_function_overloading
                    && (is_method || config.warn_normal_function_overloading)
                {
                    diag.warn(
                        format!(
                            "関数@{name}は{}({}行目)で既に定義されているため無視されます",
                            existing_pos.filename, existing_pos.line_no
                        ),
                        Some(pos),
                        WarningLevel::Warn,
                    );
                }
            } else {
                self.non_event_labels.insert(key.clone(), id);
                if let Some(sig) = self.labels[id.0].to_user_method_signature() {
                    idents.register_user_method_sig(&name, sig);
                }
            }
        }

        // Unify LOCAL / LOCALS lengths across shared event functions (`LabelDictionary.SortLabels`).
        for label in &mut self.labels {
            if label.is_event && !label.is_error {
                if let Some(&max_n) = max_event_local.get(&label.key) {
                    label.local_length = Some(max_n);
                }
                if let Some(&max_s) = max_event_locals.get(&label.key) {
                    label.locals_length = Some(max_s);
                }
            }
        }
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;
    use crate::ast::{Expr, VariableRef};
    use std::mem::size_of;

    #[test]
    fn ir_and_ast_type_sizes_stay_within_budget() {
        assert!(
            size_of::<InstructionNode>() <= 48,
            "InstructionNode size = {}",
            size_of::<InstructionNode>()
        );
        assert!(
            size_of::<LogicalLine>() <= 56,
            "LogicalLine size = {}",
            size_of::<LogicalLine>()
        );
        assert!(
            size_of::<Expr>() <= 32,
            "Expr size = {}",
            size_of::<Expr>()
        );
        assert!(
            size_of::<VariableRef>() <= 56,
            "VariableRef size = {}",
            size_of::<VariableRef>()
        );
        assert!(
            size_of::<InstructionArg>() <= 40,
            "InstructionArg size = {}",
            size_of::<InstructionArg>()
        );
    }
}
