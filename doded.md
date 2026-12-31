# Sorted note.md backlog (priority order)

Legend: `[x]` done · `[~]` partially done · `[ ]` not started

## Done (sorted by id)

- [x] **#1** handle keys independent of terminal (raw `KeyDecoder` + `KeyRecognizer`/input-decode-map, kitty CSI-u with alternate keys, xterm modifyOtherKeys, layout shift map, `~/.config/cemacs/keys.conf` overrides, raw passthrough, keymap fallback/self-insert).
- [x] **#2** display independent of current terminal (own `Color`, cell grid, `Frame`).
- [x] **#3** renderer engine independent of current terminal (pure `Renderer::render -> Frame`, swappable ANSI backend).
- [x] **#4** line numbers render relative (current line absolute) when `display-line-numbers-mode` is on; stable gutter width.
- [x] **#5** fido/ido style completion can use RET to choose in all minibuffers (already implemented; verified).
- [x] **#6** revert (notice and reload) when file changes externally (`check_external_change`, `revert_from_disk`, `M-x revert-buffer`).
- [x] **#7** easy theming via `src/theme.rs` (modus-vivendi + modus-operandi presets, `M-x load-theme` with fido selection, renderer syncs from `Editor.theme`).
- [x] **#9** dired shows `ls -alh` style columns with human-readable sizes (`format_size`).
- [x] **#10** wdired is a buffer so `C-x C-s` works normally (already implemented; verified).
- [x] **#11** `M-C-SPC` (`mark-sexp`) implemented and bound.
- [x] **#12** minimal whitespace-mode (`M-x whitespace-mode` shows spaces as `·`, tabs as `»`) plus `delete-trailing-whitespace` and trimming before save when enabled.
- [x] **#13** delete-selection-mode — typing/DEL replaces active region; kill commands kill region; `M-x delete-selection-mode` toggle.
- [x] **#16** persist minibuffer / `M-x` command history to `~/.config/cemacs/history` (XDG_CONFIG_HOME respected, Windows APPDATA fallback, load on start + save after each submit/exit).
- [x] **#17** smart system clipboard integration (`wl-copy`/`xclip`/`xsel`/`pbcopy`/`clip`; kills mirror to clipboard, external clipboard text is imported on `C-y`; Memory backend for tests).
- [x] **#18** `C-DEL` (C-Backspace) works like `M-DEL`.
- [x] **#19** comment command (`comment-dwim`, bound to `C-x C-;`; originally planned `C-;`).
:line[:col]`, URLs) and fallback to the find-file prompt; integrate with the focused-buffer directory.
- [x] **#68** RET-and-indent for Rust/C/Go/Python/JSON/TOML with lightweight opener/closer (`{`/`(`/`[` and `}`/`)`/`]`) and Python `:` heuristics, honoring tab/spaces settings, replacing active delete-selection regions, inserting multiple newlines with a prefix count followed by indentation once, and undoing newline+indent as a single edit.
- [x] **#69** move-line (`M-n` / `M-p`) with active region moves the selected block of logical lines together while preserving point/mark byte columns, selection orientation and `mark_active`; undo/redo restores text, point, mark, and mark state.
- [x] **#70** Corfu/Cape-style in-buffer completion popup with automatic typing and manual `M-TAB` / `C-M-i` / `M-x completion-at-point` triggers, dabbrev/keyword/file sources, child-window overlay rendering, and minimal popup key capture (`C-p`/`C-n`/`C-g`/`Tab`/`RET`; `C-n`/`Tab` next, `C-p` previous, `RET` accept, `C-g` cancel; other keys pass through and refresh or close).
- [ ] **#22** add `grep-find` command using `rg`.
- [ ] **#23** fd mode to bulk find files in current directory tree, compatible with fido.
- [ ] **#62** ctags-like tag support: read/generate a tags file for the focused project and jump to symbol definitions (with completion/history).

### Batch D — Dired polish

- [ ] **#8** dired move up/down goes to directory when mark not in directory.
- [ ] **#24** temporary/lock files stored under `.cache` or `~/.local/share/state`, not shown in parent directory.
- [ ] **#26** dired delete moves to trash when possible.

### Batch E — Magit-style Git interface

- [ ] **#61** magit-like git interface: status buffer with stage/unstage, commit, diff, log, and branch operations built on git process integration.

## Tier 4 — large / architectural

### Batch F — Buffer model

- [ ] **Buffer model** (AGENTS.md open question) — evaluate replacing the gap buffer with a piece-tree buffer (like modern editors), and analyze its impact on undo/point mapping, line/column indexing, Unicode traversal, and editing performance.

### Batch G — Editing architecture

- [ ] **#14** multiple cursors like multiple-cursor.el.

### Batch H — GUI backend

- [ ] **#66** add an `eframe`/`egui` GUI backend as a thin paint/input layer over the existing terminal-independent `Frame` renderer: paint cells, cursor, underline, and theme colors; translate winit/egui key and IME events into the existing key abstraction; keep the terminal backend as default and select GUI with `--gui`; preserve all buffer, window, keymap, command, and theme behavior.

### Batch I — Configuration

- [ ] **#67** add a single TOML config at `~/.config/cemacs/config.toml` for editor settings (theme, line numbers, whitespace mode, tab width), key bindings, ordered `[[decode]]` rules, and layout overrides; parse into typed structs with defaults, warn and continue on invalid config, keep the existing `keys.conf` reader as a deprecated fallback, apply settings through existing APIs, and support `M-x reload-config`.