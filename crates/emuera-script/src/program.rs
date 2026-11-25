use crate::argument::{FunctionParam, InstructionArg};
use crate::ident::{IdentifierDictionary, UserMethodParam, UserMethodSignature};
use crate::instruction::FunctionCode;
use crate::value::ValueType;
use emuera_core::{Config, DiagnosticSink, ScriptPosition, WarningLevel};
use emuera_data::UserDefinedVarDef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Stable handle to a loaded `@FUNCTION` inside `Program::labels`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LabelId(pub usize);

/// Stable handle to a line inside `FunctionLabel::lines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LineId {
    pub label: LabelId,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstructionNode {
    pub code: FunctionCode,
    pub raw_arg: String,
    pub arg: Option<InstructionArg>,
    /// Intra-function jump target index within `FunctionLabel::lines`
    /// (`SIF` skip, `IF`/`ELSEIF` false branch, loop head/exit, `GOTO` target, `TRYC` -> `CATCH`/`ENDCATCH`).
    pub jump_to_line: Option<usize>,
    /// Closing / fallthrough-exit line index (`ENDIF`, `ENDSELECT`, `REND`/`NEXT`/`WEND`/`LOOP`, `ENDCATCH`, `ENDDATA`, `ENDLIST`, `ENDFUNC`, `ENDNOSKIP`).
    pub jump_to_end: Option<usize>,
    /// Optional intra-function branch table (`SELECTCASE` -> `CASE`/`CASEELSE`/`ENDSELECT`).
    pub case_jumps: Vec<usize>,
    /// Static inter-function jump/call target (`CALL`/`JUMP`/`CALLF`/`TRY*`).
    pub jump_to_label: Option<LabelId>,
    /// Event target key for `CALLEVENT` / `CALL EVENT*`.
    pub jump_to_event: Option<String>,
    pub is_error: bool,
    pub err_message: Option<String>,
}

impl InstructionNode {
    pub fn new(code: FunctionCode, raw_arg: impl Into<String>) -> Self {
        Self {
            code,
            raw_arg: raw_arg.into(),
            arg: None,
            jump_to_line: None,
            jump_to_end: None,
            case_jumps: Vec::new(),
            jump_to_label: None,
            jump_to_event: None,
            is_error: false,
            err_message: None,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        let msg = message.into();
        Self {
            code: FunctionCode::Null,
            raw_arg: String::new(),
            arg: None,
            jump_to_line: None,
            jump_to_end: None,
            case_jumps: Vec::new(),
            jump_to_label: None,
            jump_to_event: None,
            is_error: true,
            err_message: Some(msg),
        }
    }

    pub fn mark_error(&mut self, msg: impl Into<String>) {
        self.is_error = true;
        self.err_message = Some(msg.into());
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LineKind {
    GotoLabel {
        name: String,
        key: String,
        is_duplicate: bool,
    },
    Instruction(Box<InstructionNode>),
    Invalid {
        raw: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogicalLine {
    pub position: ScriptPosition,
    pub kind: LineKind,
}

impl LogicalLine {
    pub fn is_error(&self) -> bool {
        match &self.kind {
            LineKind::GotoLabel { is_duplicate, .. } => *is_duplicate,
            LineKind::Instruction(node) => node.is_error,
            LineKind::Invalid { .. } => true,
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
    /// Keyed by normalized variable name (`idents.norm_var(&def.name)`).
    pub private_vars: HashMap<String, UserDefinedVarDef>,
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
            private_vars: HashMap::new(),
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
                .map(|l| l.position.line_no)
                .unwrap_or(0);
            return Err(format!(
                "ラベル\"${name}\"は既に{prev_line}行目で定義されています"
            ));
        }
        self.goto_labels.insert(key, line_idx);
        Ok(())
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
}

impl Program {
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
