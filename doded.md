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
- [x] **#22** `grep-find` (`M-g r`) command using `rg`: prompts with the editable command line `Grep find: rg -uu --no-heading --color=never -nSe ''` (point inside the quotes) so flags/pattern can be changed easily, runs it in the focused buffer's directory, and streams parsed file:line hits into `*compilation*` with `n`/`p`/RET jumping, `g` recompile, and clean "Grep finished with no matches" handling.
- [x] **#23** `fd-find` (`M-g f`) command: runs `fd --type f --unrestricted --exclude .git --color=never --strip-cwd-prefix` in the focused buffer's directory, caches sorted relative paths once, and picks a file via fido minibuffer completion (flex filter, `C-s`/`C-r` rotate, `Tab` complete, `RET` open, typed literal paths open new buffers).
- [x] **#24** no persistent temp/lock files clutter parent directories; atomic saves use hidden same-directory temp files that are renamed into place or removed on failure.
- [x] **#26** dired delete moves entries to the freedesktop.org trash (`files/` + `.trashinfo` with percent-encoded original path and deletion date, unique collision names), falling back to permanent deletion when trash is unavailable.
- [x] **#62** ctags-like tag support: read/generate a tags file for the focused project and jump to symbol definitions with completion/history (covered by #90 / `src/tags.rs`).
- [x] **#68** RET-and-indent for Rust/C/Go/Python/JSON/TOML with lightweight opener/closer (`{`/`(`/`[` and `}`/`)`/`]`) and Python `:` heuristics, honoring tab/spaces settings, replacing active delete-selection regions, inserting multiple newlines with a prefix count followed by indentation once, and undoing newline+indent as a single edit.
- [x] **#69** move-line (`M-n` / `M-p`) with active region moves the selected block of logical lines together while preserving point/mark byte columns, selection orientation and `mark_active`; undo/redo restores text, point, mark, and mark state.
- [x] **#70** Corfu/Cape-style in-buffer completion popup with automatic typing and manual `M-TAB` / `C-M-i` / `M-x completion-at-point` triggers, dabbrev/keyword/file sources, child-window overlay rendering, and minimal popup key capture (`C-p`/`C-n`/`C-g`/`Tab`/`RET`; `C-n`/`Tab` next, `C-p` previous, `RET` accept, `C-g` cancel; other keys pass through and refresh or close).
- [x] **#71** ffap (`C-x C-d`) has find-file UX: when a target is found the Find file prompt opens prefilled with it so it can be edited and accepted with RET; no target falls back to the Find file prompt, missing paths open as new-file buffers like `C-x C-f`, and files/URLs/directories (with `:line[:col]` jump) keep their behavior on submit.
- [x] **#72** dired buffer names end with `/` (e.g. `src/`), are Directory-highlighted in `*Buffer List*`, and appear as directory-colored candidates in fido switch-buffer; the mode-line shows the slashed name plainly. Directory entries inside the dired listing omit the trailing `/`.
- [x] **#73** minibuffer editing keys like a normal buffer: `M-f`/`C-Right`, `M-b`/`C-Left` word movement, `M-d`, `M-DEL`/`C-Backspace`, `M-<`/`M->`, and `C-k` share the buffer word helpers and kill ring with `C-y` yank.
- [x] **#74** `M-x` fido candidates include recent command history first (deduplicated against the command list), while `M-p`/`M-n` still navigate history.
- [x] **#75** simple snippet system: `~/.config/cemacs/snippets` (`trigger<TAB>body` with `\n`/`\t`/`\\` escapes), small mode-scoped built-ins, Tab auto-expansion when the token before point matches a trigger, and `M-x insert-snippet` fido picker; expansions indent continuation lines and undo as one edit.
- [x] **#76** real Emacs `C-M-f`/`C-M-b` bind to `forward-sexp`/`backward-sexp` (nested balanced expressions, strings with escapes, atoms, count/negative prefix); `M-f`/`M-b` and `C-Left`/`C-Right` remain word movement.
- [x] **#77** per-buffer comment syntax when the major mode has none: `comment-dwim` prompts for a prefix and remembers it on that buffer; `M-x set-comment-prefix` sets it explicitly without commenting.
- [x] **#78** regex search/replace uses Rust `regex` crate syntax (no Emacs regexp translation); command docs state this and tests cover `(?i)`, `\d+`, and named-group `${name}` replacements.
- [x] **#79** compilation mode coloring: strips ANSI SGR escape sequences from compile/grep output into per-line styled spans (16/256/truecolor fg/bg, bold/underline/reverse, state across lines), and adds Emacs-style semantic colors for file paths, line/column numbers, severity keywords, headers, started commands, finished/no-match/abnormal status lines.
- [x] **#80** path-completion prompts (find-file, write-file, insert-file, and dired dir/create/rename/copy) always list hidden dotfiles and dot-directories; in-buffer path completion still hides them.
- [x] **#81** fido uses optimal Emacs-style flex matching as its sole completion style: dynamic-programming alignment over query/candidate characters with consecutive-match and word/path-boundary bonuses, gap penalties, case-insensitive subsequence matching, and no greedy false rejections.
- [x] **#82** Java programming mode (`ModeId::Java`): `.java` detection, keywords, types, strings, char literals, `//` and `/* */` comments across lines, comment prefix, brace RET indentation, in-buffer completion, and basic snippets.
- [x] **#83** compilation output: stdout and stderr share one `os_pipe` pipe so lines arrive in process write order; byte-wise lossy decoding keeps arbitrary non-UTF-8 output instead of silently truncating at `lines()` errors.
- [x] **#84** crash-safe persistence: shared `fsutil::atomic_write` writes a same-directory temp file, preserves existing permissions, syncs, and renames (following symlinks); used by buffer save, history save, and unique wdired temp names.
- [x] **#85** external-change detection checks all file-visiting buffers using `(mtime, size, inode)` fingerprints; dired auto-revert caches the directory stamp and validates entries by metadata before doing a full rescan.
- [x] **#86** flex scoring ASCII fast path with reusable DP scratch buffers, ordered-subsequence prefilter, and lowercased query computed once; non-ASCII falls back to the original DP.
- [x] **#87** renderer reuses frame cell buffers via `Renderer::render_into` (zero full-screen clone per frame in the main loop); `AnsiBackend` reuses its front buffer with `clone_from`.
- [x] **#88** Unix terminal/process hardening: replaced raw `libc` in `src/terminal.rs` and `src/compile.rs` with safe `rustix` syscalls (winsize, termios raw mode, poll, read, process-group kill) and `signal-hook` for SIGWINCH flag registration and SIGTSTP suspend; removed the direct `libc` dependency while keeping the Windows module unchanged.
- [x] **#89** `directories` path resolution: runtime config/cache/state/data directories now come from `directories::ProjectDirs` (`$XDG_CONFIG_HOME/cemacs`, `$XDG_CACHE_HOME/cemacs`, `$XDG_STATE_HOME/cemacs`, etc.), with the pure `config_dir_from` helper retained for deterministic tests and `history_file_path_from`; added `cache_dir`, `state_dir`, and `data_dir` APIs plus path-resolution tests.
- [x] **#90** ropey text buffer, syntect syntax highlighting, large-file optimizations, shell commands, ctags/TAGS support, and join-line (`M-^`).
- [x] **#91** hide fido inline candidates and completion in shell-command, async-shell-command, query-replace, yes/no confirmation prompts, find-tag, compile, and grep prompts; history stays available with `M-n`/`M-p`.
- [x] **#92** fido unselected candidate text uses the normal buffer foreground color (`theme.fg`) instead of comment color.
- [x] **#93** `C-x C-d` FFAP uses find-file-style path completion (including `.` and directory drilling) instead of history candidates; submit still opens files, URLs, directories, and `:line[:col]` targets.
- [x] **#94** path completion for `~`/`~/...` preserves the `~` prefix in candidate values instead of expanding displayed/inserted paths to `/home/...`.
- [x] **#95** `C-x k` orders the current buffer first in candidates so Tab/RET can kill the buffer being edited easily.
- [x] **#96** removed the `$` truncation and `\` continuation indicators from the right edge of rendered lines.
- [x] **#97** jumping to a compilation error whose target file does not exist shows a "File not found" message and does not create a new buffer.
- [x] **#98** major mode is detected from a buffer's name when creating a new buffer via `C-x b` (e.g. `tool.py` -> Python).
- [x] **#99** `visit-tags-table` prompt uses find-file-style path completion with directory drilling and hidden files.
- [x] **#100** verified `PROG_KEYWORD` is already absent from `modes.rs` (syntect highlighting does not use it).
- [x] **#101** minibuffer `C-y`/kill-ring editing and key handling verified; `C-x k` current-buffer default also covered by regression tests.
- [x] **#102** `C-x C-c` (`save-buffers-kill-terminal`) warns once (`Modified buffers exist; exit anyway? (yes/no) `) when modified file buffers exist, then exits without saving on `yes` and cancels on any other answer.
- [x] **#103** `revert-buffer` reloads the buffer from disk immediately and reports `Reverted from disk` without a confirmation prompt.
- [x] **#104** `keyboard-quit` runs the shared quit path (cancels active minibuffer/search/query-replace/prefix/exit prompt and deactivates mark) instead of only displaying `Quit`.
- [x] **#105** `join-line` guards read-only buffers.
- [x] **#106** `M-y` (`yank-pop`) cycles after `yank`/`yank-pop` and opens a fido `YankHistory` selector otherwise (`note.md` #103).
- [x] **#107** `M-C-SPC` (`mark-sexp`) supports negative counts and direction-aware active-region extension (`note.md` #122).
- [x] **#108** `query-replace` and `query-replace-regexp` restrict replacements to the active region bounds when a region is active (`note.md` #111).
- [x] **#109** `Tab` in shell-command, async-shell-command, compile, and grep minibuffer prompts completes file paths against the focused buffer directory without requiring `./` (`note.md` #123).
- [x] **#110** minibuffer `C-y` syncs with the system clipboard and minibuffer supports `UndoLog` undo/redo (`C-/` / `C-_`, `C-?`) plus mark/region kill/copy (`C-SPC`, `C-w`, `M-w`) (`note.md` #120 & #121).
- [x] **#111** programming modes indent the current line or active region on `TAB` (`indent-for-tab-command`) (`note.md` #105).
- [x] **#112** added the `two-face` crate and switched `syntax_set()` to its extra Syntect syntax set (TOML, TypeScript, Dockerfile, and more), removing the bundled `assets/syntaxes/TOML` grammar and precompiled dump.

## In progress / partial (ranked)

- [~] **P1** Audit command behavior against GNU Emacs and add safeguards (note.md #113): first pass done for `C-x C-c` unsaved-file warning, automatic `revert-buffer`, `keyboard-quit`, and read-only `join-line` (#102–#105); continue command-by-command parity audit.
- [~] **P1** Follow-up hardening for terminal-independent key input (`#1`), display (`#2`), and renderer engine (`#3`).
- [~] **P2** Multiple cursors / replace rectangle-mark-mode (note.md #58 & #128, doded #14 / #108): previous implementation removed and deferred; evaluate a crate to reduce implementation work.

## Todo (ranked by priority, grouped by area)

### P1 — Core editing & GNU Emacs parity

- [ ] **1.5** Add an xref-like window when (`note.md` #107).

### P2 — Modes, syntax & indentation

- [ ] **3.2** Decide whether non-UTF-8 text file support is needed, and implement if so (`note.md` #95).
- [ ] **3.3** Recheck that ropey is used everywhere a buffer is involved (`note.md` #97).
- [ ] **3.4** Find useful tricks from other popular text editors and document what to apply (`note.md` #125).

### P2 — Tags

- [ ] **4.1** Use ctags format instead of eTAGS format (`note.md` #98).
- [ ] **4.2** Make `generate-tags` asynchronous and show a success/failure message (`note.md` #101).

### P2 — Testing & refactoring

- [ ] **5.1** Move all tests from `src/` to `tests/` (`note.md` #106).
- [ ] **5.2** Add more test suites/coverage (`note.md` #118).

### P2 — Performance

- [ ] **6.1** Continue optimizing raw editor performance on `sqlite3.c` (SQLite amalgamation), focusing on ropey and syntect (`note.md` #127).
- [ ] **6.2** Optimize flex completion (`note.md` #100).

### P2 — Integration

- [ ] **7.1** Find a crate to handle the system clipboard instead of the hardcoded backend (`note.md` #99).

## Deferred / far future (P3)

- [ ] **#61** Magit-like git interface: status buffer with stage/unstage, commit, diff, log, and branch operations built on git process integration (`note.md` #51).
- [ ] **#66** Add an `eframe`/`egui` GUI backend over the existing `Frame` renderer; terminal stays default, select GUI with `--gui`. TUI-only for now; GUI is far future.
- [ ] **#67** Add a simple TOML config at `~/.config/cemacs/config.toml` for editor settings, key bindings, ordered `[[decode]]` rules, and layout overrides; parse into typed structs with defaults, warn and continue on invalid config, keep `keys.conf` as deprecated fallback, apply through existing APIs, support `M-x reload-config` (`note.md` #108, delayed forever).