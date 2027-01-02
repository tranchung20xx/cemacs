# cemacs

> **Note:** This is the LLM-generated prettier version based on [`README.md`](README.md). [Go to the original human-written version here](README.md).

Hey, this is cemacs: a stupid little Emacs clone that hardcodes everything in its source code. It copies my own Emacs workflow, which I stole from Tsoding's Emacs. So if you use it, you're following my flow. That's just how it is.

Fair warning: an LLM wrote this. It's slop. I don't understand a single line in this codebase, and you probably shouldn't trust it with anything important. Use it at your own risk. It's hardcoded and not meant to be extensible like Emacs — that's the point.

It uses vanilla Emacs keybindings. Vim might happen in a fork.

## What it has

- **Emacs basics:** vanilla Emacs keybindings, kill ring, mark/region, undo/redo (`C-/`, `C-?`), universal argument (`C-u`), and keyboard macros (`C-x (`, `C-x )`, `C-x e`).
- **Buffers and windows:** list/switch/kill buffers, and split/resize/balance windows (`C-x 2/3/o/0/1/^/{/}/+`).
- **Search:** incremental search forward and backward (`C-s`/`C-r`, regex too) and query-replace.
- **Dired**, including wdired.
- **Completion:** fido (no vertical, obviously) and corfu/cape-style completion.
- **Programming modes:** syntax highlighting and major modes for Rust, C, Go, Python, Markdown, JSON, TOML, and plain Text. Auto-indent on RET, comment-dwim on `C-x C-;`.
- **Themes:** Modus Vivendi and Modus Operandi. Use `M-x load-theme`, or edit `theme.rs` for your own.
- **Compile:** compilation mode, and it also understands grep/rg output.
- **Line stuff:** relative line numbers toggle, truncate-lines toggle, duplicate-line on `C-,`, and move-line on `M-p`/`M-n`.
- **Other handy bits:** whitespace-mode, delete-selection-mode, and find-file-at-point on `C-x C-d` for files, URLs, and `line:col`.
- **Files and state:** external file change detection with revert-buffer, persistent minibuffer/M-x history in `~/.config/cemacs/history`, and key decoding/layout overrides in `~/.config/cemacs/keys.conf`.
- **Clipboard:** optional `wl-copy`/`xclip`/`xsel` integration.
- **QoL stuff:** some defaults Emacs should really enable out of the box, plus one built-in QoL package (move-line; multiple cursors are planned).
- **Shell, search, and tags:** shell-command and async-shell-command, fd + fido fuzzy file finding, rg-backed grep mode (wgrep not implemented), and ctags/TAGS support.

## Showcase

<img src="showcase/compare_with_emacs.png" alt="Compare with emacs" width="800">

<img src="showcase/dired_and_fido.png" alt="Dired with Fido" width="800">

## System dependencies

- Rust toolchain and Cargo (to build)
- On Unix: `libc`
- Optional clipboard tools: `wl-copy`/`wl-paste`, `xclip`, or `xsel`
- `xdg-open` for opening files

## Build and run

Good news: building a Rust project still starts with `cargo`. From the repo root:

```sh
cargo build --release
./target/release/cemacs
```

Or just `cargo run --release`.

## Future plans

Things I'd like to add or improve. Help me out if you want:

- Improve the things that are already implemented and make them work together
- Write plans/status in `./doded.md`
- A simple `config.toml`
- A Magit (or vc) clone for simple git commands

## Not planned

- An operating system
- A game launcher
- A music player or image viewer
- A web browser
- An RSS reader (I didn't even know Emacs had this until I saw Tsoding's videos)
- A calendar
- A window manager

## FAQ (nobody asked, but hey)

**Why Rust?**
If I'm gonna vibe code, I don't need to understand what's going on in my source code. So why not?

**Why the name cemacs?**
It's an Emacs clone, so c(lone)emacs. Also, "c" is the first letter of my name.

**Why does this project exist?**
I have a free Google AI Plus license and $2 of DeepSeek API credit. Let's gooo.

**Will you maintain this project, or will it die like other LLM codebases?**
Yep — after my Google AI Plus weekly reset :)), or when my parents give me some money to "ăn phở".

**How can I contribute?**
I create issues, you fix them. Or read the LLM-written `doded.md`, use your leftover tokens after a hard day's work, and I'll merge it.

**Will this project get advanced features like LSP (eglot) or treesitter?**
No, it's too hard for me to implement (I don't have that many tokens), and it would become too much for me (the LLM). Maybe LSP.

**How do I change themes?**
Modus Vivendi and Modus Operandi are built in — try `M-x load-theme`. Want something else? Clone the repo, let an LLM change `theme.rs`, build it, and push it back if you want.

**How do I add more prog modes?**
Same as themes, but in `modes.rs`.

**Will it have a GUI?**
No — this project is TUI-only for now; a GUI is far in the future.

**Is this editor fast?**
Not sure, but I tune performance with the help of the SQLite amalgamation source.

**Is it suckless?**
No. It sucks, and Emacs and suckless will never go together.

**When is 1.0?**
When the LLM says there's nothing left to add.

**What features do I still need to open Emacs for when using this?**
Magit — I miss you, `C-x g`.

**Will this project aim to replace GNU Emacs?**
Haha, what are you talking about? Never, never, and never.

**Why do you use Emacs instead of Vim?**
My hands are too small to rest all my fingers on the home row, so Vim feels uncomfortable. I prefer pressing keys like a piano.

## Emacs tips

Remap Caps Lock to Ctrl. Bye-bye, Emacs pinky — now you only have to learn the piano keyboard.