- [~] handle the key on the keyboard exactly, individualy from terminal, show correctly keypress don't depend on terminal, make keymap can passthrough other pressed key to more freedom user experience
- [~] handle the display not only depend on the current terminal
- [~] handle the renderer engine not only depend on the current terminal
- [x] add display line numbers, may be only relative line number(to prevent line numbers width changing when the line increase)
- [x] fido/ido style completion can use RET to choose in all minibuffer has fido
- [x] implemented a way to revert(notice and reload) when buffer change
- [x] make an easy way to change the them, may be a theme.rs file to change color of a element
- [x] dired move up and down will go to the directory if the mark not in directory
- [x] dired should show lile `ls -alh` for better readability
- [x] wdired is a buffer so C-x C-s should working normally
- [x] implemented M-C-SPC
- [x] minimal whitespace-mode that show whitespace and tab, delete-trailing-whitespace when save
- [x] delete-selection-mode, also can press <Backspace>(DEL in emacs) to delete the marked region like modern text editor
- [x] add a way to save the M-x command history, save to a file in .config dir
- [x] find a smartly way to intergated with system clipboard
- [x] C-DEL(backspace) like M-DEL
- [x] C-; to comment
- [x] C-M-b, C-M-f
- [x] compilation mode can parse the `grep -rn` output
- [x] add grep-find command but using rg
- [x] add the fd mode to bulk find file in current directory through all folders, of course compatible with fido
- [x] temporary file, lock file should not show in it parent directory, instead it can save on .cache or ~/.local/share/state
- [x] add dired-dwim-target to easy move, copy
- [x] dired delete can move to trash if possible
- [x] the command which need the directory should rely on the current buffer working directory instead of terminal cwd
- [x] highlight the directory end with / in fido in minibuffer
- [x] header line in dired should in one line
- [x] add cursor blinking when not typing
- [x] add duplicate line command that does not change the vertical cursor position and cursor go to next line
- [x] add redo using C-?
- [x] add . to fido path completion (find-file, dired copy/move/dir) to choose the current directory
- [x] add dired auto revert when directory changes externally
- [x] remove the nlink number 1 column in dired format
- [x] dired cursor should go back to filename when moving up/down
- [x] make the incremental search highlight easy to see
[x] delete trailling line combine in delete trailling whitespace mode and enable by default
[x] region mark select highligh full line like emacs
[x] change color cursor to an specific color instead of based on current char, change gruber theme cursor to its yellow
[x] add more pattern to compilation mode error parse
[x] make syntax highlighting state cache instead of 200-line warmup
[x] make buffer point single authority instead of duplicated window/buffer sync
[x] compile prompt should not show fido, keep M-n M-p history
[x] add cape and corfu like feature (in-buffer completion popup with dabbrev, keyword, and file sources)
[x] minibuffer C-x b in the way like emacs fido like [previous, ..., current]
[x] add color to the compilation, may be has the underline the parsed text that can jump
[x] implement ffap(emacs find file at point to open file, url, ...) for C-x C-g
[x] move line up down using M-n M-p, keep cursor pos
[x] compile highlight only match partern, not entire line
[x] add more color to compile, n and p in compilation move the cursor to the begin of error instead of jump to it
[x] dtrt-indent like feature: detect indentation style (tabs/spaces and width) from buffer contents and use it for indentation
[ ] magit-like git interface: status buffer with stage/unstage, commit, diff, log, branch operations
[x] find file at point should be find file but can do more
[x] remove the trailing endline in M-x compile and other commands
[x] move line also compatible with marked region (selected line block moves with point/mark and selection)
[x] corfu cape like completion system with dabbrev, keyword, and file; popup captures only C-p/C-n/C-g/Tab/RET (C-n/Tab next, C-p previous, RET accept, C-g cancel), other keys pass through and refresh or close
[x] change the ffap to C-x C-d
- [x] add RET-and-indent for programming modes with basic brace/colon indentation
- [~]rectangle-mark-mode will be replaced by multiple cursor
- [x] ffap has the ux of file-find like emacs: found target opens Find file prompt prefilled for editing + RET; no target opens Find file prompt; missing path opens new-file buffer
- [x] add the / to the dired buffer name and highlight it in list buffer/fido (done); directory entries inside the dired buffer already omit trailing /
- [x] fix the M-b M-f and other movement key for minibuffer, minibuffer can interactive like normal buffer
- [x] add history to M-x(.config/cemacs/history)
- [x] add simple snippet system
- [x] add real emacs M-C-b M-C-f (forward-sexp/backward-sexp)
- [x] add way to add comment syntax to buffer if not found
- [x] use rust regex syntax instead of emacs for easy code
- [x] find file always show hiddens file
- [x] add flex pattern matching to fido (completion-styles '(flex))
- [x] add java prog mode
- [x] add more color to compilation mode (ANSI colors + semantic compilation faces)
- [x] merge compile stdout/stderr in process write order and handle non-UTF-8 output
- [x] atomic save for buffers/history using a unique same-directory temp file
- [x] detect external changes for all file buffers with size/inode fingerprints; dired fast metadata check
- [x] flex matching ASCII fast path and reusable DP scratch buffers
- [x] reuse renderer frame cells instead of cloning the full screen each frame
- [x] replace libc terminal/process syscalls with rustix and signal-hook
- [x] use directories crate for runtime config/cache/state/data paths
- [x] replace gap buffer with a ropey-backed char-indexed TextBuffer (ropey 1.6, LF-only line metrics)
- [x] replace hand-written language highlighters with syntect (Sublime grammars, embedded TOML syntax, TokenKind scope mapping)
- [x] remove the egui/eframe GUI backend; keep ropey and syntect and focus on TUI only
- [x] keymap audit: remove unreachable C-M-i binding and verify all global/mode bindings resolve
- [x] harden ropey/syntect edge cases and trim dependency tree (precompiled TOML syntax dump, built-in XDG/OS path resolver)
- [x] complete syntect programming-mode migration (split C/C++ syntect grammars and verify all language modes use Syntect state)
- [x] optimize large-file syntect highlighting (SQLite amalgamation benchmark: 11.4s -> ~3.7s, RSS 306MB -> ~55MB)
- [x] benchmark and optimize all editor features on sqlite3.c (search snapshot/ASCII fast path, completion scanner, trailing-whitespace scan)
- [x] optimize undo/redo cache invalidation on large files (invalidate only from earliest undone/redone edit)
- [x] ropey-native search, streaming save, and renderer line buffer reuse
- [x] reduce dead and duplicated code: delete unused helpers, consolidate mode metadata into a ModeSpec table, share search selection and char/byte helpers, unify ASCII/Unicode flex scoring, share layout/line helpers, generate the command registry from one table, and share integration test typing helpers
- [x] add common language syntax highlighting (YAML, Shell, JavaScript, TypeScript, HTML, XML, CSS, SQL, C#, Ruby, PHP)
- [x] add shell-command (M-!), async-shell-command (M-&), dired ! / &, C-u M-! output insertion, and streaming async output buffers
- [x] ctags/TAGS support: generate-tags, visit-tags-table, find-tag (M-.), pop-tag-mark (M-,), tag completion candidates
- [x] join-line command bound to M-^ (active region support)
- [x] whitespace_mode whitespace dots smaller

- support for non utf8 text file (hmmm, does it really need)

- recheck to make sure implement ropey in eveywhere have buffer
- using ctags format instead of eTAGS format
- find a crate to handle system clipboard, hardcoded seem to be not good
- optimize the flex completion
- generate-tags command should be aync and create a message when created success or not
- [x] C-x k should prefer current buffer to easy kill
- [x] Fix M-y to show a list of yank history, fido to choose, and pop yank like emacs
- [x] path completion ~ do do not expand to full path to /home/user
- [x] add prog mode indent using TAB, with the indentation rules build up on syntect
- refactor move all test from src/ to tests/
- xref-like window
- add a simple TOML config file (~/.config/cemacs/config.toml) for editor settings, key bindings, ordered decode rules, and layout overrides, with keys.conf fallback and reload support (delay forever)
- [x] don't show fido in some mode shell command, async shell, query replace, in yes no prompt, in tags find definition
- [x] change the fido unselected text color same as normal buffer text
- [x] add query replace in region
- [x] don't need to show history in fido in ffap, instead show like find-file
- [~] scan and fit the editor command behaviour to match with them in gnu emacs, find the lack of command behaviour, also add some safe guard (first pass: simple C-x C-c unsaved-buffer warning, automatic revert-buffer with message, real keyboard-quit cancel path, read-only join-line)
- [x] add a message when error jumps in compilation go to file not exists
- [x] check modes.rs when const PROG_KEYWORD is not affect syntect highlight, remove it
- [x] tags file choose should show like find file
- [x] remove $ annoying when toogle truncates line also \ when in normal visual line mode
- add more test suite
- [x] add modes recognize through buffer name
- [x] make mark undo/redo and other editor command work in minibuffer, minibuffer is buffer
- [x] fix minibuffer like shellcommand, compile, ... can not paste from system clipboard
- [x] make M-C-SPC more like emacs
- [x] support file completion(without ./ to active) in some mode like compilation, shell command, ...
- [x] fix the C-y in minibuffer, also for other key
- find some tricks apply by other popular text editor and tell what to apply
- command line in region also unmark the region
- make region command action work in minibuffer
- fix the C-x C-j in completion window go to cwd instead of buffer directory
- [x] add two face crate to have more syntect also replace the toml definition in ./assets/

- continue optimizing text editor raw performance, using sqlite-amalgamation.c, focus on ropey and syntect
- [~] multiple cursors (removed previous implementation; deferred to do later) find a crate to reduce the work
