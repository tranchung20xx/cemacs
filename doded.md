# Sorted note.md backlog (priority order)

Legend: `[x]` done · `[~]` partially done · `[ ]` not started

## Tier 1 — done

- [x] **#13** delete-selection-mode — typing/DEL replaces active region; kill commands kill region; `M-x delete-selection-mode` toggle.
- [x] **#5** fido/ido style completion can use RET to choose in all minibuffers (already implemented; verified).
- [x] **#10** wdired is a buffer so `C-x C-s` works normally (already implemented; verified).

## Tier 2 — small correctness / editing fundamentals

- [x] **#27** commands that need a directory use the focused buffer's directory instead of terminal cwd (`active_buffer_dir()`, path completion/submission via `resolve_against`, compile/dired/find-file).
- [x] **#6** revert (notice and reload) when file changes externally (`check_external_change`, `revert_from_disk`, `M-x revert-buffer`).
- [x] **#18** `C-DEL` (C-Backspace) works like `M-DEL`.
- [x] **#19** comment command (`comment-dwim`, bound to `C-x C-;`; originally planned `C-;`).
- [x] **#20** `C-M-b`, `C-M-f` word motion bindings.
- [x] **#31** duplicate-line command (copy below, cursor to same column on next line; bound to `C-,` / `M-x duplicate-line`).
- [x] **#36** redo command (`C-?` / `M-x undo-redo`) backed by explicit grouped undo/redo history; redoing restores text and point, repeated redo walks undone groups, new edits discard redo history; `C-?` is recognized via kitty/modifyOtherKeys (`keys.conf` can map legacy `0x7f` with `decode "\x7f" C-?`).
- [x] **#37** find-file and dired path prompts (`DiredDir`, `DiredRename`, `DiredCopy`) include a `.` candidate for the currently listed directory; its value is the directory path plus `/.` (no trailing slash, so RET submits instead of drilling), RET opens/selects the directory (e.g. dired on find-file), and `.` is highlighted with the directory color; write/insert/create-dir prompts keep existing candidates.
- [x] **#38** dired auto-revert: dired buffers refresh automatically when their directory changes externally (entry add/delete/rename/metadata), preserving entry marks and the filename under point; polls from the main loop and on key events, skipping Wdired buffers.
- [x] **#39** dired format omits the nlink (`1`) column; `NAME_COL`/`entry_name_col` updated to the new `mark perms size date name` layout.
- [x] **#40** dired vertical motion (`C-n`/`C-p`, arrow Up/Down, `n`/`p`) snaps point back to the filename column on the destination entry.
- [x] **#41** isearch highlighting is easy to see in gruber-darker: other matches use niagara background (`#96a6c8`) with dark text and the current match uses yellow (`#ffdd33`) with dark text, distinct from region/background.
- [x] **#42** `delete-trailing-whitespace` (and whitespace-mode save/write cleanup, enabled by default) removes all trailing newlines/blank lines, leaving the last real line with no final newline; undo restores removed lines.
- [x] **#43** prefix arguments are capped at `MAX_PREFIX_COUNT` (100000) with saturating arithmetic, preventing repeated `C-u` or huge numeric prefix overflow.
- [x] **#44** dired listings include synthetic `.` and `..` entries first; opening them navigates to the current/parent directory, and destructive operations/wdired reject modifying them.
- [x] **#45** Go major mode (`.go` detection) with Go keywords, `//`/block comments, strings, rune literals and multi-line backtick raw strings.
- [x] **#46** whitespace-mode renders tabs with `»` (Emacs-like double-chevron) instead of `→`.
- [x] **#47** removed the virtual final line feature (field/rendering/navigation/scrolling) to avoid scroll glitches and make deleted trailing lines apparent.
- [x] **#48** active mark region highlights selected full lines to the right window edge when the line newline is included (Emacs-like), including empty/wrapped lines; exact region bytes elsewhere unchanged.
- [x] **#49** themed cursor colors (`cursor_bg`/`cursor_fg`): renderer draws the cursor as an explicit block cell independent of the character under it; gruber-darker cursor is yellow `#ffdd33` with dark text; hardware terminal cursor stays hidden.
- [x] **#50** compilation parser supports panic wrappers, stack frames (`at fn(file:line)`), parenthesized MSVC/TS locations, CMake `at file:line`, and shell `file: line N` formats.
- [x] **#51** incremental per-buffer syntax-state cache replaces the fixed 200-line comment-state warmup: arbitrary-length block comments/raw strings highlight correctly, edits invalidate from the edited line, and undo/revert/mode changes clear the cache.
- [x] **#52** single point authority: `Buffer.point` is authoritative for the selected window and `Window.point` only stores saved cursors for unselected windows; explicit window select/save/restore helpers replace scattered cursor sync calls and window clone workarounds.
- [x] **#53** compile-command prompt no longer shows fido candidates or selects history on RET; `M-p`/`M-n` (and Up/Down) still recall compile-command history.
- [x] **#54** `C-x b` fido candidates follow buffer MRU order: previously used buffer first, other buffers by recency, current buffer last.
- [x] **#55** compilation output colors parsed diagnostics by severity and underlines the parsed location span; `Cell`/ANSI support underline and themes gain warning/note colors.
- [x] **#56** ffap (`find-file-at-point`) on `C-x C-g`: opens files/directories (with `:line[:col]`, tilde and focused-buffer-relative paths) and URLs under point; plain `C-g` still quits.
- [x] **#57** `M-n` / `M-p` move the current line down/up via undoable buffer swaps, preserving the cursor's byte column; final-newline boundaries are respected.
- [x] **#58** compilation highlighting now colors and underlines only the parsed location span, not the whole diagnostic line.
- [x] **#59** dired displays directory entries (including `.`/`..`) with a highlighted trailing `/`; wdired strips the display slash when parsing and round-trips directory renames.
- [x] **#16** persist minibuffer / `M-x` command history to `~/.config/cemacs/history` (XDG_CONFIG_HOME respected, Windows APPDATA fallback, load on start + save after each submit/exit).
- [x] **#12** minimal whitespace-mode (`M-x whitespace-mode` shows spaces as `·`, tabs as `»`) plus `delete-trailing-whitespace` and trimming before save when enabled.
- [x] **#29** dired header line is one line (`dir: total <size>`).
- [x] **#9** dired shows `ls -alh` style columns with human-readable sizes (`format_size`).
- [x] **#7** easy theming via `src/theme.rs` (modus-vivendi + modus-operandi presets, `M-x load-theme` with fido selection, renderer syncs from `Editor.theme`).
- [x] **#28** fido minibuffer highlights directories ending with `/` (`Theme.dir_fg`).
- [x] **#30** cursor blinks after 500 ms idle and redraws visible on input.
- [x] **#17** smart system clipboard integration (`wl-copy`/`xclip`/`xsel`/`pbcopy`/`clip`; kills mirror to clipboard, external clipboard text is imported on `C-y`; Memory backend for tests).
- [x] **#11** `M-C-SPC` (`mark-sexp`) implemented and bound.
- [x] **#1** handle keys independent of terminal (raw `KeyDecoder` + `KeyRecognizer`/input-decode-map, kitty CSI-u with alternate keys, xterm modifyOtherKeys, layout shift map, `~/.config/cemacs/keys.conf` overrides, raw passthrough, keymap fallback/self-insert).
- [x] **#2** display independent of current terminal (own `Color`, cell grid, `Frame`).
- [x] **#3** renderer engine independent of current terminal (pure `Renderer::render -> Frame`, swappable ANSI backend).

## Tier 3 — subsystem features

- [ ] **#22** add `grep-find` command using `rg`.
- [ ] **#23** fd mode to bulk find files in current directory tree, compatible with fido.
- [x] **#21** compilation mode parses `grep -rn` / `rg` output (including column and extensionless paths), tested.
- [x] **#25** dired-dwim-target enabled by default: dired copy (`C`) and rename/move (`R`) prompts prefill the next/other dired window's directory as the target; `M-x dired-dwim-target` toggles it off/on.
- [ ] **#26** dired delete moves to trash when possible.
- [ ] **#8** dired move up/down goes to directory when mark not in directory.
- [ ] **#24** temporary/lock files stored under `.cache` or `~/.local/share/state`, not shown in parent directory.
- [x] **#4** line numbers render relative (current line absolute) when `display-line-numbers-mode` is on; stable gutter width.
- [ ] **#32** completion: file name completion (paths in minibuffer/buffer) using current directory.
- [ ] **#33** dabbrev dynamic abbreviation completion (`M-/`, `dabbrev-expand`) from words in open buffers.
- [ ] **#34** programming keyword completion (language keywords / buffer symbols, tree-sitter-aware later).
- [ ] **#35** corfu-like popup completion window showing candidates near point, usable by file/dabbrev/keyword completion.
- [ ] **#60** dtrt-indent-like indentation detection: infer tab-vs-spaces and indent width from the buffer contents and apply them to `tab-width` / `indent-tabs-mode` and indentation commands.

## Tier 4 — large / architectural

- [ ] **#14** multiple cursors like multiple-cursor.el.
- [ ] **Buffer model** (AGENTS.md open question) — evaluate replacing the gap buffer with a piece-tree buffer (like modern editors), and analyze its impact on tree-sitter integration, undo/point mapping, and editing performance.
- [ ] **#15** integrated tree-sitter for highlighting and indentation (AGENTS.md main focus; needs piece-tree vs gap-buffer decision).