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

macro_rules! define_commands {
    ($( $variant:ident $( => $name:literal, $doc:literal )? ; )*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum CommandId {
            $( $variant, )*
        }

        pub const ALL_COMMANDS: &[CommandSpec] = &[
            $( $( CommandSpec {
                id: CommandId::$variant,
                name: $name,
                doc: $doc,
            }, )? )*
        ];
    };
}

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub id: CommandId,
    pub name: &'static str,
    pub doc: &'static str,
}

define_commands! {
    ForwardChar => "forward-char", "Move point right N characters.";
    BackwardChar => "backward-char", "Move point left N characters.";
    NextLine => "next-line", "Move cursor vertically down N lines.";
    PreviousLine => "previous-line", "Move cursor vertically up N lines.";
    BeginningOfLine => "move-beginning-of-line", "Move point to beginning of current line.";
    EndOfLine => "move-end-of-line", "Move point to end of current line.";
    ForwardWord => "forward-word", "Move point forward N words.";
    BackwardWord => "backward-word", "Move point backward N words.";
    ForwardSexp => "forward-sexp", "Move point forward across N balanced expressions.";
    BackwardSexp => "backward-sexp", "Move point backward across N balanced expressions.";
    BeginningOfBuffer => "beginning-of-buffer", "Move point to the beginning of the buffer.";
    EndOfBuffer => "end-of-buffer", "Move point to the end of the buffer.";
    ScrollUpCommand => "scroll-up-command", "Scroll text upward (page down).";
    ScrollDownCommand => "scroll-down-command", "Scroll text downward (page up).";
    RecenterTopBottom => "recenter-top-bottom", "Cycle recentering point: center, top, bottom.";
    GotoLine => "goto-line", "Go to line number.";
    ForwardParagraph => "forward-paragraph", "Move forward to end of paragraph.";
    BackwardParagraph => "backward-paragraph", "Move backward to start of paragraph.";
    SelfInsert;
    Newline => "newline", "Insert a newline at point.";
    NewlineAndIndent => "newline-and-indent", "Insert a newline and indent according to the major mode.";
    CompletionAtPoint => "completion-at-point", "Complete the word or path at point.";
    DeleteChar => "delete-char", "Delete N characters forward.";
    BackwardDeleteChar => "backward-delete-char", "Delete N characters backward.";
    KillWord => "kill-word", "Kill characters forward to end of word.";
    BackwardKillWord => "backward-kill-word", "Kill characters backward to start of word.";
    KillLine => "kill-line", "Kill the rest of the current line.";
    OpenLine => "open-line", "Insert a newline and leave point before it.";
    TransposeChars => "transpose-chars", "Interchange characters around point.";
    TransposeWords => "transpose-words", "Interchange words around point.";
    UpcaseWord => "upcase-word", "Convert following word to upper case.";
    DowncaseWord => "downcase-word", "Convert following word to lower case.";
    CapitalizeWord => "capitalize-word", "Capitalize the following word.";
    QuotedInsert => "quoted-insert", "Read next input key and insert it literally.";
    DeleteHorizontalSpace => "delete-horizontal-space", "Delete spaces and tabs around point.";
    JustOneSpace => "just-one-space", "Delete spaces/tabs around point, leaving one space.";
    FillParagraph => "fill-paragraph", "Reflow paragraph to fill-column.";
    IndentForTab => "indent-for-tab-command", "Insert tab or spaces to next tab stop.";
    DuplicateLine => "duplicate-line", "Duplicate current line below and move point to the copy.";
    MoveLineUp => "move-line-up", "Move current line up one line, keeping point's column.";
    MoveLineDown => "move-line-down", "Move current line down one line, keeping point's column.";
    SetMark => "set-mark-command", "Set the mark at point and activate region.";
    ExchangePointAndMark => "exchange-point-and-mark", "Swap point and mark.";
    MarkWholeBuffer => "mark-whole-buffer", "Put point at beginning and mark at end of buffer.";
    KillRegion => "kill-region", "Kill text between point and mark.";
    CopyRegionAsKill => "kill-ring-save", "Save region to kill ring without deleting.";
    Yank => "yank", "Reinsert the last stretch of killed text.";
    YankPop => "yank-pop", "Replace just-yanked text with earlier kill.";
    Undo => "undo", "Undo previous change(s).";
    Redo => "undo-redo", "Redo the last undone change(s).";
    FindFile => "find-file", "Edit a file.";
    FindFileAtPoint => "find-file-at-point", "Open the file, URL, or location under point (ffap).";
    SaveBuffer => "save-buffer", "Save current buffer to its file.";
    WriteFile => "write-file", "Write current buffer to a specified file.";
    SaveSomeBuffers => "save-some-buffers", "Save all modified file-visiting buffers.";
    RevertBuffer => "revert-buffer", "Reload current buffer from its file on disk.";
    SwitchToBuffer => "switch-to-buffer", "Switch to another buffer.";
    KillBuffer => "kill-buffer", "Kill a buffer.";
    ListBuffers => "list-buffers", "Display a list of existing buffers.";
    ReadOnlyMode => "read-only-mode", "Toggle read-only status of current buffer.";
    InsertFile => "insert-file", "Insert contents of a file at point.";
    SplitWindowBelow => "split-window-below", "Split window into two stacked windows.";
    SplitWindowRight => "split-window-right", "Split window side by side.";
    DeleteWindow => "delete-window", "Delete the selected window.";
    DeleteOtherWindows => "delete-other-windows", "Make the selected window fill the frame.";
    OtherWindow => "other-window", "Select the next window.";
    EnlargeWindow => "enlarge-window", "Make selected window taller.";
    EnlargeWindowHorizontally => "enlarge-window-horizontally", "Make selected window wider.";
    ShrinkWindowHorizontally => "shrink-window-horizontally", "Make selected window narrower.";
    BalanceWindows => "balance-windows", "Balance sizes of split windows.";
    ISearchForward => "isearch-forward", "Incremental search forward.";
    ISearchBackward => "isearch-backward", "Incremental search backward.";
    ISearchForwardRegexp => "isearch-forward-regexp", "Incremental regex search forward (Rust regex crate syntax).";
    ISearchBackwardRegexp => "isearch-backward-regexp", "Incremental regex search backward (Rust regex crate syntax).";
    QueryReplace => "query-replace", "Interactively replace literal string.";
    QueryReplaceRegexp => "query-replace-regexp", "Interactively replace regexp matches (Rust regex crate syntax; replacements use $1/${name}).";
    ExecuteExtendedCommand => "execute-extended-command", "Read a command name and execute it.";
    DescribeKey => "describe-key", "Display documentation for a key sequence.";
    DescribeCommand => "describe-function", "Display documentation for a command.";
    DescribeBindings => "describe-bindings", "List all active key bindings.";
    DescribeMode => "describe-mode", "Display documentation for current major mode.";
    KeyboardQuit => "keyboard-quit", "Signal a quit condition.";
    UniversalArgument => "universal-argument", "Begin a numeric argument for the next command.";
    SaveBuffersKillTerminal => "save-buffers-kill-terminal", "Offer to save modified buffers and exit.";
    SuspendFrame => "suspend-frame", "Suspend the editor (SIGTSTP).";
    StartKbdMacro => "start-kbd-macro", "Start recording a keyboard macro.";
    EndKbdMacro => "end-kbd-macro", "Finish recording a keyboard macro.";
    CallLastKbdMacro => "call-last-kbd-macro", "Execute the last recorded keyboard macro.";
    ToggleLineNumbers => "display-line-numbers-mode", "Toggle line numbers in the gutter.";
    ToggleTruncateLines => "toggle-truncate-lines", "Toggle line truncation vs soft wrapping.";
    DeleteSelectionMode => "delete-selection-mode", "Toggle Delete Selection mode: typing or DEL replaces the active region.";
    WhitespaceMode => "whitespace-mode", "Toggle visible whitespace (spaces as ·, tabs as ») and trim trailing whitespace on save.";
    DeleteTrailingWhitespace => "delete-trailing-whitespace", "Delete trailing spaces and tabs on every line of the buffer.";
    MarkSexp => "mark-sexp", "Set mark at point and move point past the next balanced expression.";
    CommentDwiM => "comment-dwim", "Comment or uncomment the current line or active region.";
    SetCommentPrefix => "set-comment-prefix", "Set this buffer's comment prefix.";
    InsertSnippet => "insert-snippet", "Insert a snippet at point (choose with completion).";
    LoadTheme => "load-theme", "Switch color theme by name.";
    Dired => "dired", "Open directory editor (dired) for a directory.";
    DiredJump => "dired-jump", "Jump to dired buffer corresponding to current file or directory.";
    DiredDwimTarget => "dired-dwim-target", "Toggle guessing dired copy/rename targets from another dired window.";
    WdiredChangeToWdiredMode => "wdired-change-to-wdired-mode", "Switch a dired buffer into editable wdired mode.";
    WdiredFinishEdit => "wdired-finish-edit", "Apply wdired changes to disk and return to dired.";
    WdiredAbortChanges => "wdired-abort-changes", "Abort wdired edits and restore the dired listing.";
    DiredNextLine => "dired-next-line", "Move to the next dired entry.";
    DiredPreviousLine => "dired-previous-line", "Move to the previous dired entry.";
    DiredUpDirectory => "dired-up-directory", "Open the parent directory in dired.";
    DiredFindFile => "dired-find-file", "Open the file or directory on this line.";
    DiredDisplayFile => "dired-display-file", "Open the entry on this line in another window.";
    DiredViewFile => "dired-view-file", "Open the entry on this line.";
    DiredMark => "dired-mark", "Mark the entry on this line and move down.";
    DiredUnmark => "dired-unmark", "Unmark the entry on this line and move down.";
    DiredBackwardUnmark => "dired-backward-unmark", "Unmark the previous entry.";
    DiredFlagDelete => "dired-flag-file-deletion", "Flag the entry on this line for deletion and move down.";
    DiredUnmarkAll => "dired-unmark-all-marks", "Remove all marks from the listing.";
    DiredToggleMarks => "dired-toggle-marks", "Invert marked and unmarked entries.";
    DiredFlaggedDelete => "dired-do-flagged-delete", "Delete all flagged entries.";
    DiredDelete => "dired-do-delete", "Delete marked entries or the entry on this line.";
    DiredRename => "dired-do-rename", "Rename marked entries or the entry on this line.";
    DiredCopy => "dired-do-copy", "Copy marked entries or the entry on this line.";
    DiredCreateDirectory => "dired-create-directory", "Create a new directory.";
    DiredChmod => "dired-do-chmod", "Change mode bits of marked entries.";
    DiredSort => "dired-sort-toggle-or-edit", "Cycle the dired sort order.";
    DiredToggleDotfiles => "dired-toggle-dotfiles", "Show or hide dotfiles.";
    DiredRefresh => "dired-revert", "Refresh the directory listing.";
    DiredCopyName => "dired-copy-filename-as-kill", "Copy the entry name on this line to the kill ring.";
    DiredQuit => "dired-quit", "Leave dired and switch to another buffer.";
    CompilationGotoError => "compilation-goto-error", "Jump to the source location of the error on this line.";
    CompilationNextErrorInBuffer => "compilation-next-error-in-buffer", "Move to the next error line inside the compilation buffer.";
    CompilationPreviousErrorInBuffer => "compilation-previous-error-in-buffer", "Move to the previous error line inside the compilation buffer.";
    CompilationQuit => "compilation-quit", "Leave the compilation buffer.";
    BufferListOpen => "buffer-list-open", "Open the buffer on this line.";
    BufferListKill => "buffer-list-kill", "Kill the buffer on this line.";
    BufferListQuit => "buffer-list-quit", "Leave the buffer list.";
    ShellCommand => "shell-command", "Run a shell command synchronously in the focused buffer's directory."; 
    AsyncShellCommand => "async-shell-command", "Run a shell command asynchronously in the focused buffer's directory.";
    DiredShellCommand => "dired-do-shell-command", "Run a shell command on marked or current dired files.";
    DiredAsyncShellCommand => "dired-do-async-shell-command", "Run a shell command asynchronously on marked or current dired files.";
    Compile => "compile", "Run a shell command in *compilation* buffer.";
    GrepFind => "grep-find", "Edit the rg command line (default: rg -uu --no-heading --color=never -nSe '') and run it in the focused buffer's directory.";
    FdFind => "fd-find", "Find a file in the focused buffer's directory tree using fd with fido completion.";
    JoinLine => "join-line", "Join the current line to the previous line and fix whitespace.";
    GenerateTags => "generate-tags", "Run external ctags in the focused directory to regenerate TAGS.";
    VisitTagsTable => "visit-tags-table", "Load a TAGS or ctags file into the tag index.";
    FindTag => "find-tag", "Jump to the definition of the tag at point.";
    PopTagMark => "pop-tag-mark", "Return to the buffer and point before the last find-tag jump.";
    Recompile => "recompile", "Re-run the last compilation command.";
    NextError => "next-error", "Visit the next compilation error.";
    PreviousError => "previous-error", "Visit the previous compilation error.";
    KillCompilation => "kill-compilation", "Terminate the running compilation process.";
}

pub fn command_spec(id: CommandId) -> Option<&'static CommandSpec> {
    ALL_COMMANDS.iter().find(|c| c.id == id)
}

pub fn command_by_name(name: &str) -> Option<&'static CommandSpec> {
    let name = if name == "delete-indentation" {
        "join-line"
    } else {
        name
    };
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

    // Shell
    km.bind(&[m('!')], CommandId::ShellCommand);
    km.bind(&[m('&')], CommandId::AsyncShellCommand);

    // Tags
    km.bind(&[m('.')], CommandId::FindTag);
    km.bind(&[m(',')], CommandId::PopTagMark);

    // Join current line to previous line (Emacs delete-indentation)
    km.bind(&[m('^')], CommandId::JoinLine);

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
    dired.bind(&[k('!')], CommandId::DiredShellCommand);
    dired.bind(&[k('&')], CommandId::DiredAsyncShellCommand);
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
