use crate::buffer::TextBuffer;

const MAX_COALESCE_CHARS: usize = 20;

/// Editor state captured immediately before an edit.
#[derive(Debug, Clone, Copy)]
pub struct PreEditState {
    pub point: usize,
    pub mark: Option<usize>,
    pub mark_active: bool,
    pub state: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoEdit {
    Insert { pos: usize, len: usize },
    Delete { pos: usize, len: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
}

#[derive(Debug, Clone)]
struct EditOp {
    kind: EditKind,
    pos: usize,
    text: String,
}

/// A group of forward edits forming one undoable command (or a run of
/// coalesced self-inserts).
#[derive(Debug, Clone)]
struct ChangeGroup {
    ops: Vec<EditOp>,
    /// Point to restore when moving in the group's associated direction:
    /// the pre-edit point while on the undo stack, and the post-edit point
    /// while on the redo stack.
    point: usize,
    mark: Option<usize>,
    mark_active: bool,
    before_state: u64,
    after_state: u64,
}

/// Emacs-style grouped undo/redo history.
///
/// Edits are collected into change groups separated by `push_boundary`.
/// `undo` applies a group's edits in reverse and moves the group to the redo
/// stack; `redo` replays a group's edits forward and moves it back. Starting
/// a new edit after an undo discards the redo branch. Breaking the undo chain
/// (e.g. `C-g`) preserves GNU Emacs's behavior where the following `undo`
/// redoes the last undone group.
#[derive(Debug, Clone)]
pub struct UndoLog {
    undo_stack: Vec<ChangeGroup>,
    redo_stack: Vec<ChangeGroup>,
    current: Option<ChangeGroup>,
    in_undo_chain: bool,
    /// Set when a non-undo command broke an undo chain. The next `undo`
    /// then acts as a redo, matching GNU Emacs undo semantics.
    after_undo_break: bool,
    coalesce_count: usize,
    last_insert_end: Option<usize>,
    /// Disabled during bulk internal operations (e.g. initial file load).
    enabled: bool,
}

impl Default for UndoLog {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoLog {
    pub fn new() -> Self {
        UndoLog {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            current: None,
            in_undo_chain: false,
            after_undo_break: false,
            coalesce_count: 0,
            last_insert_end: None,
            enabled: true,
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current = None;
        self.in_undo_chain = false;
        self.after_undo_break = false;
        self.coalesce_count = 0;
        self.last_insert_end = None;
    }

    /// Finalize the open change group into the undo stack.
    fn finalize_current(&mut self) {
        if let Some(group) = self.current.take()
            && !group.ops.is_empty()
        {
            self.undo_stack.push(group);
        }
    }

    /// Start a fresh edit branch: end any undo chain and discard redo history.
    fn prepare_for_edit(&mut self) {
        self.in_undo_chain = false;
        self.after_undo_break = false;
        self.redo_stack.clear();
    }

    /// Break the current undo chain (called on any non-undo command, e.g. `C-g`).
    pub fn break_undo_chain(&mut self) {
        if self.in_undo_chain {
            self.in_undo_chain = false;
            if !self.redo_stack.is_empty() {
                self.after_undo_break = true;
            }
            self.finalize_current();
            self.coalesce_count = 0;
            self.last_insert_end = None;
        }
    }

    pub fn push_boundary(&mut self) {
        if !self.enabled {
            return;
        }
        self.coalesce_count = 0;
        self.last_insert_end = None;
        self.finalize_current();
    }

    pub fn record_insert(
        &mut self,
        pos: usize,
        text: &str,
        pre: PreEditState,
        new_state: u64,
        coalesce: bool,
    ) {
        if !self.enabled || text.is_empty() {
            return;
        }
        self.prepare_for_edit();

        if coalesce
            && text.chars().count() == 1
            && self.last_insert_end == Some(pos)
            && self.coalesce_count < MAX_COALESCE_CHARS
            && let Some(group) = self.current.as_mut()
            && let Some(last) = group.ops.last_mut()
            && last.kind == EditKind::Insert
            && last.pos + last.text.chars().count() == pos
        {
            last.text.push_str(text);
            group.after_state = new_state;
            self.coalesce_count += 1;
            self.last_insert_end = Some(pos + text.chars().count());
            // Break coalescing right after whitespace or once the coalesced
            // group reaches the cap. Finalize the group so the next insert
            // starts a fresh ChangeGroup rather than growing this one forever.
            let whitespace = text.chars().next().is_some_and(|c| c.is_whitespace());
            if whitespace || self.coalesce_count >= MAX_COALESCE_CHARS {
                self.finalize_current();
                self.coalesce_count = 0;
                self.last_insert_end = None;
            }
            return;
        }

        if self.current.is_none() {
            self.current = Some(ChangeGroup {
                ops: Vec::new(),
                point: pre.point,
                mark: pre.mark,
                mark_active: pre.mark_active,
                before_state: pre.state,
                after_state: new_state,
            });
        }
        if let Some(group) = self.current.as_mut() {
            group.ops.push(EditOp {
                kind: EditKind::Insert,
                pos,
                text: text.to_string(),
            });
            group.after_state = new_state;
        }
        if coalesce && text.chars().count() == 1 {
            self.coalesce_count = 1;
            self.last_insert_end = Some(pos + text.chars().count());
            let whitespace = text.chars().next().is_some_and(|c| c.is_whitespace());
            if whitespace || self.coalesce_count >= MAX_COALESCE_CHARS {
                self.finalize_current();
                self.coalesce_count = 0;
                self.last_insert_end = None;
            }
        } else {
            self.coalesce_count = 0;
            self.last_insert_end = None;
        }
    }

    pub fn record_delete(
        &mut self,
        pos: usize,
        text: &str,
        pre: PreEditState,
        new_state: u64,
    ) {
        if !self.enabled || text.is_empty() {
            return;
        }
        self.prepare_for_edit();
        self.coalesce_count = 0;
        self.last_insert_end = None;
        if self.current.is_none() {
            self.current = Some(ChangeGroup {
                ops: Vec::new(),
                point: pre.point,
                mark: pre.mark,
                mark_active: pre.mark_active,
                before_state: pre.state,
                after_state: new_state,
            });
        }
        if let Some(group) = self.current.as_mut() {
            group.ops.push(EditOp {
                kind: EditKind::Delete,
                pos,
                text: text.to_string(),
            });
            group.after_state = new_state;
        }
    }

    fn apply_inverse(
        group: &ChangeGroup,
        text: &mut TextBuffer,
        on_edit: &mut dyn FnMut(UndoEdit),
    ) {
        for op in group.ops.iter().rev() {
            match op.kind {
                EditKind::Insert => {
                    let pos = op.pos.min(text.len_chars());
                    let end = (pos + op.text.chars().count()).min(text.len_chars());
                    text.delete(pos, end);
                    on_edit(UndoEdit::Delete {
                        pos,
                        len: end - pos,
                    });
                }
                EditKind::Delete => {
                    let pos = op.pos.min(text.len_chars());
                    text.insert(pos, &op.text);
                    on_edit(UndoEdit::Insert {
                        pos,
                        len: op.text.chars().count(),
                    });
                }
            }
        }
    }

    fn apply_forward(
        group: &ChangeGroup,
        text: &mut TextBuffer,
        on_edit: &mut dyn FnMut(UndoEdit),
    ) {
        for op in &group.ops {
            match op.kind {
                EditKind::Insert => {
                    let pos = op.pos.min(text.len_chars());
                    text.insert(pos, &op.text);
                    on_edit(UndoEdit::Insert {
                        pos,
                        len: op.text.chars().count(),
                    });
                }
                EditKind::Delete => {
                    let pos = op.pos.min(text.len_chars());
                    let end = (pos + op.text.chars().count()).min(text.len_chars());
                    text.delete(pos, end);
                    on_edit(UndoEdit::Delete {
                        pos,
                        len: end - pos,
                    });
                }
            }
        }
    }

    /// Perform one undo step against `text`, returning the restored point.
    /// Returns `None` if there is nothing further to undo.
    pub fn undo(
        &mut self,
        text: &mut TextBuffer,
        current_point: usize,
        current_mark: Option<usize>,
        current_mark_active: bool,
        on_edit: &mut dyn FnMut(UndoEdit),
    ) -> Option<(usize, Option<usize>, bool, u64)> {
        if !self.in_undo_chain {
            self.finalize_current();
            self.coalesce_count = 0;
            self.last_insert_end = None;
            if self.after_undo_break && !self.redo_stack.is_empty() {
                return self.redo(
                    text,
                    current_point,
                    current_mark,
                    current_mark_active,
                    on_edit,
                );
            }
            self.after_undo_break = false;
            self.in_undo_chain = true;
        }

        let mut group = self.undo_stack.pop()?;
        let restore_point = group.point;
        let restore_mark = group.mark.map(|m| m.min(text.len_chars()));
        let restore_mark_active = group.mark_active;
        let restore_state = group.before_state;
        group.point = current_point;
        group.mark = current_mark.map(|m| m.min(text.len_chars()));
        group.mark_active = current_mark_active;
        Self::apply_inverse(&group, text, on_edit);
        self.redo_stack.push(group);
        Some((
            restore_point.min(text.len_chars()),
            restore_mark,
            restore_mark_active,
            restore_state,
        ))
    }

    /// Perform one redo step against `text`, returning the restored point.
    /// Returns `None` if there is nothing to redo.
    pub fn redo(
        &mut self,
        text: &mut TextBuffer,
        current_point: usize,
        current_mark: Option<usize>,
        current_mark_active: bool,
        on_edit: &mut dyn FnMut(UndoEdit),
    ) -> Option<(usize, Option<usize>, bool, u64)> {
        self.in_undo_chain = false;
        self.after_undo_break = false;
        let mut group = self.redo_stack.pop()?;
        let restore_point = group.point;
        let restore_mark = group.mark.map(|m| m.min(text.len_chars()));
        let restore_mark_active = group.mark_active;
        let restore_state = group.after_state;
        group.point = current_point;
        group.mark = current_mark.map(|m| m.min(text.len_chars()));
        group.mark_active = current_mark_active;
        Self::apply_forward(&group, text, on_edit);
        self.undo_stack.push(group);
        Some((
            restore_point.min(text.len_chars()),
            restore_mark,
            restore_mark_active,
            restore_state,
        ))
    }
}