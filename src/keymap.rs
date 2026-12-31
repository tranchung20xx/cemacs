use std::collections::HashMap;
use std::fmt;

use crate::modes::ModeId;

/// Normalized key representation matching Emacs chord semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyStroke {
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub code: Key,
}

/// Maximum number of raw bytes carried by a single `Key::Raw` event.
/// Longer unrecognised terminal sequences are split into multiple raw keys.
pub const RAW_KEY_MAX: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Esc,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    /// Bytes from an unrecognised terminal sequence, delivered verbatim.
    Raw { bytes: [u8; RAW_KEY_MAX], len: u8 },
}

impl KeyStroke {
    pub const fn new(ctrl: bool, meta: bool, shift: bool, code: Key) -> Self {
        Self {
            ctrl,
            meta,
            shift,
            code,
        }
    }

    pub const fn char(c: char) -> Self {
        Self::new(false, false, false, Key::Char(c))
    }

    pub const fn ctrl(c: char) -> Self {
        Self::new(true, false, false, Key::Char(c))
    }

    pub const fn meta(c: char) -> Self {
        Self::new(false, true, false, Key::Char(c))
    }

    pub const fn ctrl_meta(c: char) -> Self {
        Self::new(true, true, false, Key::Char(c))
    }

    /// Build a raw passthrough key from up to `RAW_KEY_MAX` bytes.
    pub fn raw(bytes: &[u8]) -> Self {
        let mut arr = [0u8; RAW_KEY_MAX];
        let len = bytes.len().min(RAW_KEY_MAX);
        arr[..len].copy_from_slice(&bytes[..len]);
        Self::new(
            false,
            false,
            false,
            Key::Raw {
                bytes: arr,
                len: len as u8,
            },
        )
    }

    pub fn with_meta(mut self) -> Self {
        self.meta = true;
        self
    }

    pub fn format_emacs(&self) -> String {
        let mut s = String::new();
        if let Key::Raw { bytes, len } = self.code {
            s.push_str("<raw:");
            for (i, b) in bytes[..len as usize].iter().enumerate() {
                if i > 0 {
                    s.push(' ');
                }
                s.push_str(&format!("{b:02x}"));
            }
            s.push('>');
            return s;
        }
        if self.ctrl {
            s.push_str("C-");
        }
        if self.meta {
            s.push_str("M-");
        }
        if self.shift && !matches!(self.code, Key::Char(_)) {
            s.push_str("S-");
        }
        match self.code {
            Key::Char(' ') => s.push_str("SPC"),
            Key::Char(c) => s.push(c),
            Key::Enter => s.push_str("RET"),
            Key::Tab => s.push_str("TAB"),
            Key::BackTab => s.push_str("S-TAB"),
            Key::Backspace => s.push_str("DEL"),
            Key::Delete => s.push_str("<delete>"),
            Key::Esc => s.push_str("ESC"),
            Key::Left => s.push_str("<left>"),
            Key::Right => s.push_str("<right>"),
            Key::Up => s.push_str("<up>"),
            Key::Down => s.push_str("<down>"),
            Key::Home => s.push_str("<home>"),
            Key::End => s.push_str("<end>"),
            Key::PageUp => s.push_str("<prior>"),
            Key::PageDown => s.push_str("<next>"),
            Key::F(n) => s.push_str(&format!("<f{n}>")),
            Key::Raw { .. } => unreachable!(),
        }
        s
    }
}

impl fmt::Display for KeyStroke {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_emacs())
    }
}

pub fn format_key_seq(keys: &[KeyStroke]) -> String {
    keys.iter()
        .map(KeyStroke::format_emacs)
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandId {
    // Motion
    ForwardChar,
    BackwardChar,
    NextLine,
    PreviousLine,
    BeginningOfLine,
    EndOfLine,
    ForwardWord,
    BackwardWord,
    ForwardSexp,
    BackwardSexp,
    BeginningOfBuffer,
    EndOfBuffer,
    ScrollUpCommand,
    ScrollDownCommand,
    RecenterTopBottom,
    GotoLine,
    ForwardParagraph,
    BackwardParagraph,

    // Editing
    SelfInsert,
    Newline,
    NewlineAndIndent,
    CompletionAtPoint,
    DeleteChar,
    BackwardDeleteChar,
    KillWord,
    BackwardKillWord,
    KillLine,
    OpenLine,
    TransposeChars,
    TransposeWords,
    UpcaseWord,
    DowncaseWord,
    CapitalizeWord,
    QuotedInsert,
    DeleteHorizontalSpace,
    JustOneSpace,
    FillParagraph,
    IndentForTab,
    DuplicateLine,
    MoveLineUp,
    MoveLineDown,

    // Region & Kill Ring
    SetMark,
    ExchangePointAndMark,
    MarkWholeBuffer,
    KillRegion,
    CopyRegionAsKill,
    Yank,
    YankPop,

    // Undo
    Undo,
    Redo,

    // Files & Buffers
    FindFile,
    FindFileAtPoint,
    SaveBuffer,
    WriteFile,
    SaveSomeBuffers,
    RevertBuffer,
    SwitchToBuffer,
    KillBuffer,
    ListBuffers,
    ReadOnlyMode,
    InsertFile,

    // Windows
    SplitWindowBelow,
    SplitWindowRight,
    DeleteWindow,
    DeleteOtherWindows,
    OtherWindow,
    EnlargeWindow,
    EnlargeWindowHorizontally,
    ShrinkWindowHorizontally,
    BalanceWindows,

    // Search & Replace
    ISearchForward,
    ISearchBackward,
    ISearchForwardRegexp,
    ISearchBackwardRegexp,
    QueryReplace,
    QueryReplaceRegexp,

    // Help & Meta
    ExecuteExtendedCommand,
    DescribeKey,
    DescribeCommand,
    DescribeBindings,
    DescribeMode,

    // Control & Macros
    KeyboardQuit,
    UniversalArgument,
    SaveBuffersKillTerminal,
    SuspendFrame,
    StartKbdMacro,
    EndKbdMacro,
    CallLastKbdMacro,
    ToggleLineNumbers,
    ToggleTruncateLines,
    DeleteSelectionMode,
    WhitespaceMode,
    DeleteTrailingWhitespace,
    MarkSexp,
    CommentDwiM,
    SetCommentPrefix,
    InsertSnippet,
    LoadTheme,

    // Dired & WDired
    Dired,
    DiredJump,
    DiredDwimTarget,
    WdiredChangeToWdiredMode,
    WdiredFinishEdit,
    WdiredAbortChanges,

    // Mode keymap commands
    DiredNextLine,
    DiredPreviousLine,
    DiredUpDirectory,
    DiredFindFile,
    DiredDisplayFile,
    DiredViewFile,
    DiredMark,
    DiredUnmark,
    DiredBackwardUnmark,
    DiredFlagDelete,
    DiredUnmarkAll,
    DiredToggleMarks,
    DiredFlaggedDelete,
    DiredDelete,
    DiredRename,
    DiredCopy,
    DiredCreateDirectory,
    DiredChmod,
    DiredSort,
    DiredToggleDotfiles,
    DiredRefresh,
    DiredCopyName,
    DiredQuit,
    CompilationGotoError,
    CompilationNextErrorInBuffer,
    CompilationPreviousErrorInBuffer,
    CompilationQuit,
    BufferListOpen,
    BufferListKill,
    BufferListQuit,

    // Compilation
    Compile,
    GrepFind,
    FdFind,
    Recompile,
    NextError,
    PreviousError,
    KillCompilation,
}

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub id: CommandId,
    pub name: &'static str,
    pub doc: &'static str,
}

pub const ALL_COMMANDS: &[CommandSpec] = &[
    // Motion
    CommandSpec { id: CommandId::ForwardChar, name: "forward-char", doc: "Move point right N characters." },
    CommandSpec { id: CommandId::BackwardChar, name: "backward-char", doc: "Move point left N characters." },
    CommandSpec { id: CommandId::NextLine, name: "next-line", doc: "Move cursor vertically down N lines." },
    CommandSpec { id: CommandId::PreviousLine, name: "previous-line", doc: "Move cursor vertically up N lines." },
    CommandSpec { id: CommandId::BeginningOfLine, name: "move-beginning-of-line", doc: "Move point to beginning of current line." },
    CommandSpec { id: CommandId::EndOfLine, name: "move-end-of-line", doc: "Move point to end of current line." },
    CommandSpec { id: CommandId::ForwardWord, name: "forward-word", doc: "Move point forward N words." },
    CommandSpec { id: CommandId::BackwardWord, name: "backward-word", doc: "Move point backward N words." },
    CommandSpec { id: CommandId::ForwardSexp, name: "forward-sexp", doc: "Move point forward across N balanced expressions." },
    CommandSpec { id: CommandId::BackwardSexp, name: "backward-sexp", doc: "Move point backward across N balanced expressions." },
    CommandSpec { id: CommandId::BeginningOfBuffer, name: "beginning-of-buffer", doc: "Move point to the beginning of the buffer." },
    CommandSpec { id: CommandId::EndOfBuffer, name: "end-of-buffer", doc: "Move point to the end of the buffer." },
    CommandSpec { id: CommandId::ScrollUpCommand, name: "scroll-up-command", doc: "Scroll text upward (page down)." },
    CommandSpec { id: CommandId::ScrollDownCommand, name: "scroll-down-command", doc: "Scroll text downward (page up)." },
    CommandSpec { id: CommandId::RecenterTopBottom, name: "recenter-top-bottom", doc: "Cycle recentering point: center, top, bottom." },
    CommandSpec { id: CommandId::GotoLine, name: "goto-line", doc: "Go to line number." },
    CommandSpec { id: CommandId::ForwardParagraph, name: "forward-paragraph", doc: "Move forward to end of paragraph." },
    CommandSpec { id: CommandId::BackwardParagraph, name: "backward-paragraph", doc: "Move backward to start of paragraph." },
    // Editing
    CommandSpec { id: CommandId::Newline, name: "newline", doc: "Insert a newline at point." },
    CommandSpec { id: CommandId::NewlineAndIndent, name: "newline-and-indent", doc: "Insert a newline and indent according to the major mode." },
    CommandSpec { id: CommandId::CompletionAtPoint, name: "completion-at-point", doc: "Complete the word or path at point." },
    CommandSpec { id: CommandId::DeleteChar, name: "delete-char", doc: "Delete N characters forward." },
    CommandSpec { id: CommandId::BackwardDeleteChar, name: "backward-delete-char", doc: "Delete N characters backward." },
    CommandSpec { id: CommandId::KillWord, name: "kill-word", doc: "Kill characters forward to end of word." },
    CommandSpec { id: CommandId::BackwardKillWord, name: "backward-kill-word", doc: "Kill characters backward to start of word." },
    CommandSpec { id: CommandId::KillLine, name: "kill-line", doc: "Kill the rest of the current line." },
    CommandSpec { id: CommandId::OpenLine, name: "open-line", doc: "Insert a newline and leave point before it." },
    CommandSpec { id: CommandId::TransposeChars, name: "transpose-chars", doc: "Interchange characters around point." },
    CommandSpec { id: CommandId::TransposeWords, name: "transpose-words", doc: "Interchange words around point." },
    CommandSpec { id: CommandId::UpcaseWord, name: "upcase-word", doc: "Convert following word to upper case." },
    CommandSpec { id: CommandId::DowncaseWord, name: "downcase-word", doc: "Convert following word to lower case." },
    CommandSpec { id: CommandId::CapitalizeWord, name: "capitalize-word", doc: "Capitalize the following word." },
    CommandSpec { id: CommandId::QuotedInsert, name: "quoted-insert", doc: "Read next input key and insert it literally." },
    CommandSpec { id: CommandId::DeleteHorizontalSpace, name: "delete-horizontal-space", doc: "Delete spaces and tabs around point." },
    CommandSpec { id: CommandId::JustOneSpace, name: "just-one-space", doc: "Delete spaces/tabs around point, leaving one space." },
    CommandSpec { id: CommandId::FillParagraph, name: "fill-paragraph", doc: "Reflow paragraph to fill-column." },
    CommandSpec { id: CommandId::IndentForTab, name: "indent-for-tab-command", doc: "Insert tab or spaces to next tab stop." },
    CommandSpec { id: CommandId::DuplicateLine, name: "duplicate-line", doc: "Duplicate current line below and move point to the copy." },
    CommandSpec { id: CommandId::MoveLineUp, name: "move-line-up", doc: "Move current line up one line, keeping point's column." },
    CommandSpec { id: CommandId::MoveLineDown, name: "move-line-down", doc: "Move current line down one line, keeping point's column." },
    // Region & Kill Ring
    CommandSpec { id: CommandId::SetMark, name: "set-mark-command", doc: "Set the mark at point and activate region." },
    CommandSpec { id: CommandId::ExchangePointAndMark, name: "exchange-point-and-mark", doc: "Swap point and mark." },
    CommandSpec { id: CommandId::MarkWholeBuffer, name: "mark-whole-buffer", doc: "Put point at beginning and mark at end of buffer." },
    CommandSpec { id: CommandId::KillRegion, name: "kill-region", doc: "Kill text between point and mark." },
    CommandSpec { id: CommandId::CopyRegionAsKill, name: "kill-ring-save", doc: "Save region to kill ring without deleting." },
    CommandSpec { id: CommandId::Yank, name: "yank", doc: "Reinsert the last stretch of killed text." },
    CommandSpec { id: CommandId::YankPop, name: "yank-pop", doc: "Replace just-yanked text with earlier kill." },
    // Undo
    CommandSpec { id: CommandId::Undo, name: "undo", doc: "Undo previous change(s)." },
    CommandSpec { id: CommandId::Redo, name: "undo-redo", doc: "Redo the last undone change(s)." },
    // Files & Buffers
    CommandSpec { id: CommandId::FindFile, name: "find-file", doc: "Edit a file." },
    CommandSpec { id: CommandId::FindFileAtPoint, name: "find-file-at-point", doc: "Open the file, URL, or location under point (ffap)." },
    CommandSpec { id: CommandId::SaveBuffer, name: "save-buffer", doc: "Save current buffer to its file." },
    CommandSpec { id: CommandId::WriteFile, name: "write-file", doc: "Write current buffer to a specified file." },
    CommandSpec { id: CommandId::SaveSomeBuffers, name: "save-some-buffers", doc: "Save all modified file-visiting buffers." },
    CommandSpec { id: CommandId::RevertBuffer, name: "revert-buffer", doc: "Reload current buffer from its file on disk." },
    CommandSpec { id: CommandId::SwitchToBuffer, name: "switch-to-buffer", doc: "Switch to another buffer." },
    CommandSpec { id: CommandId::KillBuffer, name: "kill-buffer", doc: "Kill a buffer." },
    CommandSpec { id: CommandId::ListBuffers, name: "list-buffers", doc: "Display a list of existing buffers." },
    CommandSpec { id: CommandId::ReadOnlyMode, name: "read-only-mode", doc: "Toggle read-only status of current buffer." },
    CommandSpec { id: CommandId::InsertFile, name: "insert-file", doc: "Insert contents of a file at point." },
    // Windows
    CommandSpec { id: CommandId::SplitWindowBelow, name: "split-window-below", doc: "Split window into two stacked windows." },
    CommandSpec { id: CommandId::SplitWindowRight, name: "split-window-right", doc: "Split window side by side." },
    CommandSpec { id: CommandId::DeleteWindow, name: "delete-window", doc: "Delete the selected window." },
    CommandSpec { id: CommandId::DeleteOtherWindows, name: "delete-other-windows", doc: "Make the selected window fill the frame." },
    CommandSpec { id: CommandId::OtherWindow, name: "other-window", doc: "Select the next window." },
    CommandSpec { id: CommandId::EnlargeWindow, name: "enlarge-window", doc: "Make selected window taller." },
    CommandSpec { id: CommandId::EnlargeWindowHorizontally, name: "enlarge-window-horizontally", doc: "Make selected window wider." },
    CommandSpec { id: CommandId::ShrinkWindowHorizontally, name: "shrink-window-horizontally", doc: "Make selected window narrower." },
    CommandSpec { id: CommandId::BalanceWindows, name: "balance-windows", doc: "Balance sizes of split windows." },
    // Search & Replace
    CommandSpec { id: CommandId::ISearchForward, name: "isearch-forward", doc: "Incremental search forward." },
    CommandSpec { id: CommandId::ISearchBackward, name: "isearch-backward", doc: "Incremental search backward." },
    CommandSpec { id: CommandId::ISearchForwardRegexp, name: "isearch-forward-regexp", doc: "Incremental regex search forward (Rust regex crate syntax)." },
    CommandSpec { id: CommandId::ISearchBackwardRegexp, name: "isearch-backward-regexp", doc: "Incremental regex search backward (Rust regex crate syntax)." },
    CommandSpec { id: CommandId::QueryReplace, name: "query-replace", doc: "Interactively replace literal string." },
    CommandSpec { id: CommandId::QueryReplaceRegexp, name: "query-replace-regexp", doc: "Interactively replace regexp matches (Rust regex crate syntax; replacements use $1/${name})." },
    // Help & Meta
    CommandSpec { id: CommandId::ExecuteExtendedCommand, name: "execute-extended-command", doc: "Read a command name and execute it." },
    CommandSpec { id: CommandId::DescribeKey, name: "describe-key", doc: "Display documentation for a key sequence." },
    CommandSpec { id: CommandId::DescribeCommand, name: "describe-function", doc: "Display documentation for a command." },
    CommandSpec { id: CommandId::DescribeBindings, name: "describe-bindings", doc: "List all active key bindings." },
    CommandSpec { id: CommandId::DescribeMode, name: "describe-mode", doc: "Display documentation for current major mode." },
    // Control & Macros
    CommandSpec { id: CommandId::KeyboardQuit, name: "keyboard-quit", doc: "Signal a quit condition." },
    CommandSpec { id: CommandId::UniversalArgument, name: "universal-argument", doc: "Begin a numeric argument for the next command." },
    CommandSpec { id: CommandId::SaveBuffersKillTerminal, name: "save-buffers-kill-terminal", doc: "Offer to save modified buffers and exit." },
    CommandSpec { id: CommandId::SuspendFrame, name: "suspend-frame", doc: "Suspend the editor (SIGTSTP)." },
    CommandSpec { id: CommandId::StartKbdMacro, name: "start-kbd-macro", doc: "Start recording a keyboard macro." },
    CommandSpec { id: CommandId::EndKbdMacro, name: "end-kbd-macro", doc: "Finish recording a keyboard macro." },
    CommandSpec { id: CommandId::CallLastKbdMacro, name: "call-last-kbd-macro", doc: "Execute the last recorded keyboard macro." },
    CommandSpec { id: CommandId::ToggleLineNumbers, name: "display-line-numbers-mode", doc: "Toggle line numbers in the gutter." },
    CommandSpec { id: CommandId::ToggleTruncateLines, name: "toggle-truncate-lines", doc: "Toggle line truncation vs soft wrapping." },
    CommandSpec { id: CommandId::DeleteSelectionMode, name: "delete-selection-mode", doc: "Toggle Delete Selection mode: typing or DEL replaces the active region." },
    CommandSpec { id: CommandId::WhitespaceMode, name: "whitespace-mode", doc: "Toggle visible whitespace (spaces as ·, tabs as ») and trim trailing whitespace on save." },
    CommandSpec { id: CommandId::DeleteTrailingWhitespace, name: "delete-trailing-whitespace", doc: "Delete trailing spaces and tabs on every line of the buffer." },
    CommandSpec { id: CommandId::MarkSexp, name: "mark-sexp", doc: "Set mark at point and move point past the next balanced expression." },
    CommandSpec { id: CommandId::LoadTheme, name: "load-theme", doc: "Switch color theme by name." },
    CommandSpec { id: CommandId::CommentDwiM, name: "comment-dwim", doc: "Comment or uncomment the current line or active region." },
    CommandSpec { id: CommandId::SetCommentPrefix, name: "set-comment-prefix", doc: "Set this buffer's comment prefix." },
    CommandSpec { id: CommandId::InsertSnippet, name: "insert-snippet", doc: "Insert a snippet at point (choose with completion)." },
    // Dired & WDired
    CommandSpec { id: CommandId::Dired, name: "dired", doc: "Open directory editor (dired) for a directory." },
    CommandSpec { id: CommandId::DiredJump, name: "dired-jump", doc: "Jump to dired buffer corresponding to current file or directory." },
    CommandSpec { id: CommandId::DiredDwimTarget, name: "dired-dwim-target", doc: "Toggle guessing dired copy/rename targets from another dired window." },
    CommandSpec { id: CommandId::WdiredChangeToWdiredMode, name: "wdired-change-to-wdired-mode", doc: "Switch a dired buffer into editable wdired mode." },
    CommandSpec { id: CommandId::WdiredFinishEdit, name: "wdired-finish-edit", doc: "Apply wdired changes to disk and return to dired." },
    CommandSpec { id: CommandId::WdiredAbortChanges, name: "wdired-abort-changes", doc: "Abort wdired edits and restore the dired listing." },
    CommandSpec { id: CommandId::DiredNextLine, name: "dired-next-line", doc: "Move to the next dired entry." },
    CommandSpec { id: CommandId::DiredPreviousLine, name: "dired-previous-line", doc: "Move to the previous dired entry." },
    CommandSpec { id: CommandId::DiredUpDirectory, name: "dired-up-directory", doc: "Open the parent directory in dired." },
    CommandSpec { id: CommandId::DiredFindFile, name: "dired-find-file", doc: "Open the file or directory on this line." },
    CommandSpec { id: CommandId::DiredDisplayFile, name: "dired-display-file", doc: "Open the entry on this line in another window." },
    CommandSpec { id: CommandId::DiredViewFile, name: "dired-view-file", doc: "Open the entry on this line." },
    CommandSpec { id: CommandId::DiredMark, name: "dired-mark", doc: "Mark the entry on this line and move down." },
    CommandSpec { id: CommandId::DiredUnmark, name: "dired-unmark", doc: "Unmark the entry on this line and move down." },
    CommandSpec { id: CommandId::DiredBackwardUnmark, name: "dired-backward-unmark", doc: "Unmark the previous entry." },
    CommandSpec { id: CommandId::DiredFlagDelete, name: "dired-flag-file-deletion", doc: "Flag the entry on this line for deletion and move down." },
    CommandSpec { id: CommandId::DiredUnmarkAll, name: "dired-unmark-all-marks", doc: "Remove all marks from the listing." },
    CommandSpec { id: CommandId::DiredToggleMarks, name: "dired-toggle-marks", doc: "Invert marked and unmarked entries." },
    CommandSpec { id: CommandId::DiredFlaggedDelete, name: "dired-do-flagged-delete", doc: "Delete all flagged entries." },
    CommandSpec { id: CommandId::DiredDelete, name: "dired-do-delete", doc: "Delete marked entries or the entry on this line." },
    CommandSpec { id: CommandId::DiredRename, name: "dired-do-rename", doc: "Rename marked entries or the entry on this line." },
    CommandSpec { id: CommandId::DiredCopy, name: "dired-do-copy", doc: "Copy marked entries or the entry on this line." },
    CommandSpec { id: CommandId::DiredCreateDirectory, name: "dired-create-directory", doc: "Create a new directory." },
    CommandSpec { id: CommandId::DiredChmod, name: "dired-do-chmod", doc: "Change mode bits of marked entries." },
    CommandSpec { id: CommandId::DiredSort, name: "dired-sort-toggle-or-edit", doc: "Cycle the dired sort order." },
    CommandSpec { id: CommandId::DiredToggleDotfiles, name: "dired-toggle-dotfiles", doc: "Show or hide dotfiles." },
    CommandSpec { id: CommandId::DiredRefresh, name: "dired-revert", doc: "Refresh the directory listing." },
    CommandSpec { id: CommandId::DiredCopyName, name: "dired-copy-filename-as-kill", doc: "Copy the entry name on this line to the kill ring." },
    CommandSpec { id: CommandId::DiredQuit, name: "dired-quit", doc: "Leave dired and switch to another buffer." },
    CommandSpec { id: CommandId::CompilationGotoError, name: "compilation-goto-error", doc: "Jump to the source location of the error on this line." },
    CommandSpec { id: CommandId::CompilationNextErrorInBuffer, name: "compilation-next-error-in-buffer", doc: "Move to the next error line inside the compilation buffer." },
    CommandSpec { id: CommandId::CompilationPreviousErrorInBuffer, name: "compilation-previous-error-in-buffer", doc: "Move to the previous error line inside the compilation buffer." },
    CommandSpec { id: CommandId::CompilationQuit, name: "compilation-quit", doc: "Leave the compilation buffer." },
    CommandSpec { id: CommandId::BufferListOpen, name: "buffer-list-open", doc: "Open the buffer on this line." },
    CommandSpec { id: CommandId::BufferListKill, name: "buffer-list-kill", doc: "Kill the buffer on this line." },
    CommandSpec { id: CommandId::BufferListQuit, name: "buffer-list-quit", doc: "Leave the buffer list." },
    // Compilation
    CommandSpec { id: CommandId::Compile, name: "compile", doc: "Run a shell command in *compilation* buffer." },
    CommandSpec { id: CommandId::GrepFind, name: "grep-find", doc: "Edit the rg command line (default: rg -uu --no-heading --color=never -nSe '') and run it in the focused buffer's directory." },
    CommandSpec { id: CommandId::FdFind, name: "fd-find", doc: "Find a file in the focused buffer's directory tree using fd with fido completion." },
    CommandSpec { id: CommandId::Recompile, name: "recompile", doc: "Re-run the last compilation command." },
    CommandSpec { id: CommandId::NextError, name: "next-error", doc: "Visit the next compilation error." },
    CommandSpec { id: CommandId::PreviousError, name: "previous-error", doc: "Visit the previous compilation error." },
    CommandSpec { id: CommandId::KillCompilation, name: "kill-compilation", doc: "Terminate the running compilation process." },
];

pub fn command_spec(id: CommandId) -> Option<&'static CommandSpec> {
    ALL_COMMANDS.iter().find(|c| c.id == id)
}

pub fn command_by_name(name: &str) -> Option<&'static CommandSpec> {
    ALL_COMMANDS.iter().find(|c| c.name == name)
}

#[derive(Debug, Clone)]
pub enum Binding {
    Command(CommandId),
    Prefix(Keymap),
}

#[derive(Debug, Clone, Default)]
pub struct Keymap {
    map: HashMap<KeyStroke, Binding>,
}

pub enum Lookup<'a> {
    Command(CommandId),
    Prefix(&'a Keymap),
    Unbound,
}

impl Keymap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bind(&mut self, seq: &[KeyStroke], cmd: CommandId) {
        if seq.is_empty() {
            return;
        }
        if seq.len() == 1 {
            self.map.insert(seq[0], Binding::Command(cmd));
            return;
        }
        let entry = self
            .map
            .entry(seq[0])
            .or_insert_with(|| Binding::Prefix(Keymap::new()));
        if let Binding::Prefix(sub) = entry {
            sub.bind(&seq[1..], cmd);
        } else {
            let mut sub = Keymap::new();
            sub.bind(&seq[1..], cmd);
            *entry = Binding::Prefix(sub);
        }
    }

    pub fn lookup(&self, seq: &[KeyStroke]) -> Lookup<'_> {
        let mut cur = self;
        for (i, key) in seq.iter().enumerate() {
            match cur.map.get(key) {
                Some(Binding::Command(cmd)) if i + 1 == seq.len() => {
                    return Lookup::Command(*cmd);
                }
                Some(Binding::Prefix(sub)) if i + 1 == seq.len() => {
                    return Lookup::Prefix(sub);
                }
                Some(Binding::Prefix(sub)) => {
                    cur = sub;
                }
                _ => return Lookup::Unbound,
            }
        }
        Lookup::Prefix(cur)
    }

    pub fn collect_bindings(&self) -> Vec<(String, CommandId)> {
        let mut out = Vec::new();
        self.collect_inner(&mut Vec::new(), &mut out);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn collect_inner(&self, prefix: &mut Vec<KeyStroke>, out: &mut Vec<(String, CommandId)>) {
        for (k, v) in &self.map {
            prefix.push(*k);
            match v {
                Binding::Command(cmd) => out.push((format_key_seq(prefix), *cmd)),
                Binding::Prefix(sub) => sub.collect_inner(prefix, out),
            }
            prefix.pop();
        }
    }
}

pub fn default_global_keymap() -> Keymap {
    let mut km = Keymap::new();
    let k = KeyStroke::char;
    let c = KeyStroke::ctrl;
    let m = KeyStroke::meta;
    let cm = KeyStroke::ctrl_meta;
    let key = |code| KeyStroke::new(false, false, false, code);

    // Motion
    km.bind(&[c('f')], CommandId::ForwardChar);
    km.bind(&[key(Key::Right)], CommandId::ForwardChar);
    km.bind(&[c('b')], CommandId::BackwardChar);
    km.bind(&[key(Key::Left)], CommandId::BackwardChar);
    km.bind(&[c('n')], CommandId::NextLine);
    km.bind(&[key(Key::Down)], CommandId::NextLine);
    km.bind(&[c('p')], CommandId::PreviousLine);
    km.bind(&[key(Key::Up)], CommandId::PreviousLine);
    km.bind(&[c('a')], CommandId::BeginningOfLine);
    km.bind(&[key(Key::Home)], CommandId::BeginningOfLine);
    km.bind(&[c('e')], CommandId::EndOfLine);
    km.bind(&[key(Key::End)], CommandId::EndOfLine);
    km.bind(&[m('f')], CommandId::ForwardWord);
    km.bind(&[KeyStroke::new(true, false, false, Key::Right)], CommandId::ForwardWord);
    km.bind(&[m('b')], CommandId::BackwardWord);
    km.bind(&[KeyStroke::new(true, false, false, Key::Left)], CommandId::BackwardWord);
    km.bind(&[cm('b')], CommandId::BackwardSexp);
    km.bind(&[cm('f')], CommandId::ForwardSexp);
    km.bind(&[m('<')], CommandId::BeginningOfBuffer);
    km.bind(&[m('>')], CommandId::EndOfBuffer);
    km.bind(&[c('v')], CommandId::ScrollUpCommand);
    km.bind(&[key(Key::PageDown)], CommandId::ScrollUpCommand);
    km.bind(&[m('v')], CommandId::ScrollDownCommand);
    km.bind(&[key(Key::PageUp)], CommandId::ScrollDownCommand);
    km.bind(&[c('l')], CommandId::RecenterTopBottom);
    km.bind(&[m('g'), k('g')], CommandId::GotoLine);
    km.bind(&[m('g'), m('g')], CommandId::GotoLine);
    km.bind(&[m('g'), k('n')], CommandId::NextError);
    km.bind(&[m('g'), m('n')], CommandId::NextError);
    km.bind(&[m('g'), k('p')], CommandId::PreviousError);
    km.bind(&[m('g'), m('p')], CommandId::PreviousError);
    km.bind(&[m('g'), k('r')], CommandId::GrepFind);
    km.bind(&[m('g'), k('f')], CommandId::FdFind);
    km.bind(&[m('}')], CommandId::ForwardParagraph);
    km.bind(&[m('{')], CommandId::BackwardParagraph);

    // Editing
    km.bind(&[key(Key::Enter)], CommandId::Newline);
    km.bind(&[c('j')], CommandId::Newline);
    km.bind(&[c('d')], CommandId::DeleteChar);
    km.bind(&[key(Key::Delete)], CommandId::DeleteChar);
    km.bind(&[key(Key::Backspace)], CommandId::BackwardDeleteChar);
    km.bind(&[m('d')], CommandId::KillWord);
    km.bind(&[KeyStroke::new(false, true, false, Key::Backspace)], CommandId::BackwardKillWord);
    km.bind(&[KeyStroke::new(true, false, false, Key::Backspace)], CommandId::BackwardKillWord);
    km.bind(&[c('x'), c(';')], CommandId::CommentDwiM);
    km.bind(&[c('k')], CommandId::KillLine);
    km.bind(&[c('o')], CommandId::OpenLine);
    km.bind(&[c('t')], CommandId::TransposeChars);
    km.bind(&[m('t')], CommandId::TransposeWords);
    km.bind(&[m('u')], CommandId::UpcaseWord);
    km.bind(&[m('l')], CommandId::DowncaseWord);
    km.bind(&[m('c')], CommandId::CapitalizeWord);
    km.bind(&[c('q')], CommandId::QuotedInsert);
    km.bind(&[m('\\')], CommandId::DeleteHorizontalSpace);
    km.bind(&[m(' ')], CommandId::JustOneSpace);
    km.bind(&[m('q')], CommandId::FillParagraph);
    km.bind(&[key(Key::Tab)], CommandId::IndentForTab);
    km.bind(
        &[KeyStroke::new(false, true, false, Key::Tab)],
        CommandId::CompletionAtPoint,
    );
    km.bind(&[cm('i')], CommandId::CompletionAtPoint);
    km.bind(&[c(',')], CommandId::DuplicateLine);
    km.bind(&[m('p')], CommandId::MoveLineUp);
    km.bind(&[m('n')], CommandId::MoveLineDown);

    // Mark & Kill Ring
    km.bind(&[c(' ')], CommandId::SetMark);
    km.bind(&[cm(' ')], CommandId::MarkSexp);
    km.bind(&[c('x'), c('x')], CommandId::ExchangePointAndMark);
    km.bind(&[c('x'), k('h')], CommandId::MarkWholeBuffer);
    km.bind(&[c('w')], CommandId::KillRegion);
    km.bind(&[m('w')], CommandId::CopyRegionAsKill);
    km.bind(&[c('y')], CommandId::Yank);
    km.bind(&[m('y')], CommandId::YankPop);

    // Undo
    km.bind(&[c('/')], CommandId::Undo);
    km.bind(&[c('_')], CommandId::Undo);
    km.bind(&[c('x'), k('u')], CommandId::Undo);
    km.bind(&[c('?')], CommandId::Redo);

    // Files & Buffers
    km.bind(&[c('x'), c('f')], CommandId::FindFile);
    km.bind(&[c('x'), c('d')], CommandId::FindFileAtPoint);
    km.bind(&[c('x'), c('s')], CommandId::SaveBuffer);
    km.bind(&[c('x'), c('w')], CommandId::WriteFile);
    km.bind(&[c('x'), k('s')], CommandId::SaveSomeBuffers);
    km.bind(&[c('x'), k('b')], CommandId::SwitchToBuffer);
    km.bind(&[c('x'), k('k')], CommandId::KillBuffer);
    km.bind(&[c('x'), c('b')], CommandId::ListBuffers);
    km.bind(&[c('x'), c('q')], CommandId::ReadOnlyMode);
    km.bind(&[c('x'), k('i')], CommandId::InsertFile);
    km.bind(&[c('x'), k('d')], CommandId::Dired);
    km.bind(&[c('x'), c('j')], CommandId::DiredJump);

    // Windows
    km.bind(&[c('x'), k('2')], CommandId::SplitWindowBelow);
    km.bind(&[c('x'), k('3')], CommandId::SplitWindowRight);
    km.bind(&[c('x'), k('0')], CommandId::DeleteWindow);
    km.bind(&[c('x'), k('1')], CommandId::DeleteOtherWindows);
    km.bind(&[c('x'), k('o')], CommandId::OtherWindow);
    km.bind(&[c('x'), k('^')], CommandId::EnlargeWindow);
    km.bind(&[c('x'), k('}')], CommandId::EnlargeWindowHorizontally);
    km.bind(&[c('x'), k('{')], CommandId::ShrinkWindowHorizontally);
    km.bind(&[c('x'), k('+')], CommandId::BalanceWindows);

    // Search & Replace
    km.bind(&[c('s')], CommandId::ISearchForward);
    km.bind(&[c('r')], CommandId::ISearchBackward);
    km.bind(&[cm('s')], CommandId::ISearchForwardRegexp);
    km.bind(&[cm('r')], CommandId::ISearchBackwardRegexp);
    km.bind(&[m('%')], CommandId::QueryReplace);
    km.bind(&[cm('%')], CommandId::QueryReplaceRegexp);

    // Help & Meta
    km.bind(&[m('x')], CommandId::ExecuteExtendedCommand);
    km.bind(&[c('h'), k('k')], CommandId::DescribeKey);
    km.bind(&[c('h'), k('f')], CommandId::DescribeCommand);
    km.bind(&[c('h'), k('b')], CommandId::DescribeBindings);
    km.bind(&[c('h'), k('m')], CommandId::DescribeMode);

    // Control & Macros
    km.bind(&[c('g')], CommandId::KeyboardQuit);
    km.bind(&[c('u')], CommandId::UniversalArgument);
    km.bind(&[c('x'), c('c')], CommandId::SaveBuffersKillTerminal);
    km.bind(&[c('z')], CommandId::SuspendFrame);
    km.bind(&[c('x'), k('(')], CommandId::StartKbdMacro);
    km.bind(&[c('x'), k(')')], CommandId::EndKbdMacro);
    km.bind(&[c('x'), k('e')], CommandId::CallLastKbdMacro);

    km
}

/// Per-mode keymaps. Looked up before the global keymap for the active
/// buffer's major mode, so mode bindings are data and describe-key sees them.
pub fn default_mode_keymaps() -> HashMap<ModeId, Keymap> {
    let mut maps = HashMap::new();

    let mut dired = Keymap::new();
    let k = KeyStroke::char;
    let key = |code| KeyStroke::new(false, false, false, code);
    dired.bind(&[k('n')], CommandId::DiredNextLine);
    dired.bind(&[k(' ')], CommandId::DiredNextLine);
    dired.bind(&[k('p')], CommandId::DiredPreviousLine);
    dired.bind(&[k('^')], CommandId::DiredUpDirectory);
    dired.bind(&[key(Key::Enter)], CommandId::DiredFindFile);
    dired.bind(&[k('f')], CommandId::DiredFindFile);
    dired.bind(&[k('e')], CommandId::DiredFindFile);
    dired.bind(&[k('o')], CommandId::DiredDisplayFile);
    dired.bind(&[k('v')], CommandId::DiredViewFile);
    dired.bind(&[k('m')], CommandId::DiredMark);
    dired.bind(&[k('u')], CommandId::DiredUnmark);
    dired.bind(&[key(Key::Backspace)], CommandId::DiredBackwardUnmark);
    dired.bind(&[k('d')], CommandId::DiredFlagDelete);
    dired.bind(&[k('U')], CommandId::DiredUnmarkAll);
    dired.bind(&[k('t')], CommandId::DiredToggleMarks);
    dired.bind(&[k('x')], CommandId::DiredFlaggedDelete);
    dired.bind(&[k('D')], CommandId::DiredDelete);
    dired.bind(&[k('R')], CommandId::DiredRename);
    dired.bind(&[k('C')], CommandId::DiredCopy);
    dired.bind(&[k('+')], CommandId::DiredCreateDirectory);
    dired.bind(&[k('M')], CommandId::DiredChmod);
    dired.bind(&[k('s')], CommandId::DiredSort);
    dired.bind(&[k('.')], CommandId::DiredToggleDotfiles);
    dired.bind(&[k('g')], CommandId::DiredRefresh);
    dired.bind(&[k('w')], CommandId::DiredCopyName);
    dired.bind(&[k('q')], CommandId::DiredQuit);
    maps.insert(ModeId::Dired, dired);

    let mut comp = Keymap::new();
    comp.bind(&[key(Key::Enter)], CommandId::CompilationGotoError);
    comp.bind(&[k('n')], CommandId::CompilationNextErrorInBuffer);
    comp.bind(&[k('p')], CommandId::CompilationPreviousErrorInBuffer);
    comp.bind(&[k('g')], CommandId::Recompile);
    comp.bind(&[k('k')], CommandId::KillCompilation);
    comp.bind(&[k('q')], CommandId::CompilationQuit);
    comp.bind(&[KeyStroke::ctrl('c'), KeyStroke::ctrl('k')], CommandId::KillCompilation);
    maps.insert(ModeId::Compilation, comp);

    let mut buf_list = Keymap::new();
    buf_list.bind(&[key(Key::Enter)], CommandId::BufferListOpen);
    buf_list.bind(&[k('k')], CommandId::BufferListKill);
    buf_list.bind(&[k('q')], CommandId::BufferListQuit);
    maps.insert(ModeId::BufferList, buf_list);

    let mut wdired = Keymap::new();
    wdired.bind(&[KeyStroke::ctrl('c'), KeyStroke::ctrl('c')], CommandId::WdiredFinishEdit);
    wdired.bind(&[KeyStroke::ctrl('c'), KeyStroke::ctrl('k')], CommandId::WdiredAbortChanges);
    maps.insert(ModeId::Wdired, wdired);

    maps
}
