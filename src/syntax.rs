use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use syntect::easy::ScopeRegionIterator;
use syntect::dumps::from_binary;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxDefinition, SyntaxSet};

use crate::modes::{ModeId, Span, TokenKind};

/// State carried between lines for the built-in special-mode highlighters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BuiltinState;

/// Per-line syntax state stored in a buffer's syntax cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxState {
    Builtin(BuiltinState),
    Syntect {
        parse: ParseState,
        scopes: ScopeStack,
    },
}

impl SyntaxState {
    pub fn default_for_mode(mode: ModeId) -> Self {
        if mode.syntax_name().is_some() {
            let set = syntax_set();
            let syntax = syntax_reference(set, mode);
            SyntaxState::Syntect {
                parse: ParseState::new(syntax),
                scopes: ScopeStack::new(),
            }
        } else {
            SyntaxState::Builtin(BuiltinState)
        }
    }
}

fn syntax_reference(set: &SyntaxSet, mode: ModeId) -> &syntect::parsing::SyntaxReference {
    mode.syntax_name()
        .and_then(|name| set.find_syntax_by_name(name))
        .unwrap_or_else(|| set.find_syntax_plain_text())
}

pub fn syntax_set() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(|| {
        let mut builder = SyntaxSet::load_defaults_newlines().into_builder();
        // Precompiled from assets/syntaxes/TOML.sublime-syntax to avoid the
        // yaml-load dependency (and yaml-rust/linked-hash-map) at runtime.
        let toml: SyntaxDefinition = from_binary(include_bytes!("../assets/syntaxes/TOML.syntax.bin"));
        builder.add(toml);
        builder.build()
    })
}

fn scope(s: &str) -> Option<Scope> {
    Scope::new(s).ok()
}

struct ScopeRule {
    prefix: Scope,
    kind: TokenKind,
}

fn scope_rules() -> &'static [ScopeRule] {
    static RULES: LazyLock<Vec<ScopeRule>> = LazyLock::new(|| {
        let mut rules = Vec::new();
        let mut add = |prefix: &str, kind: TokenKind| {
            if let Some(prefix) = scope(prefix) {
                rules.push(ScopeRule { prefix, kind });
            }
        };
        add("comment", TokenKind::Comment);
        add("punctuation.definition.comment", TokenKind::Comment);
        add("string", TokenKind::String);
        add("punctuation.definition.string", TokenKind::String);
        add("constant.character", TokenKind::String);
        add("constant.character.escape", TokenKind::String);
        add("keyword", TokenKind::Keyword);
        add("storage.type", TokenKind::Keyword);
        add("storage.modifier", TokenKind::Keyword);
        add("constant.language", TokenKind::Keyword);
        add("constant.numeric", TokenKind::Number);
        add("entity.name.type", TokenKind::Type);
        add("entity.name.class", TokenKind::Type);
        add("entity.name.struct", TokenKind::Type);
        add("entity.name.enum", TokenKind::Type);
        add("entity.name.interface", TokenKind::Type);
        add("entity.name.trait", TokenKind::Type);
        add("support.type", TokenKind::Type);
        add("support.class", TokenKind::Type);
        add("markup.heading", TokenKind::Heading);
        add("entity.name.section", TokenKind::Heading);
        add("meta.preprocessor", TokenKind::Preprocessor);
        drop(add);
        rules
    });
    RULES.as_slice()
}

fn stack_token_kind(scopes: &[Scope]) -> TokenKind {
    for &s in scopes.iter().rev() {
        if let Some(kind) = classify_scope(s) {
            return kind;
        }
    }
    TokenKind::Default
}

/// Cache individual scope classifications. `Some(Default)` means the scope
/// matched an explicit skip rule; `None` means no rule matched and the caller
/// should continue down the stack.
fn classify_scope(s: Scope) -> Option<TokenKind> {
    thread_local! {
        static CACHE: RefCell<HashMap<Scope, Option<TokenKind>>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(&kind) = cache.get(&s) {
            return kind;
        }
        static SKIP: LazyLock<Vec<Scope>> = LazyLock::new(|| {
            ["keyword.operator", "string.unquoted"]
                .into_iter()
                .filter_map(scope)
                .collect()
        });
        let kind = if SKIP.iter().any(|skip| skip.is_prefix_of(s)) {
            Some(TokenKind::Default)
        } else {
            scope_rules()
                .iter()
                .find(|rule| rule.prefix.is_prefix_of(s))
                .map(|rule| rule.kind)
        };
        cache.insert(s, kind);
        kind
    })
}

/// Highlight one logical line, returning char-offset spans and the state
/// entering the next line.
pub fn highlight_line(mode: ModeId, line: &str, state: SyntaxState) -> (Vec<Span>, SyntaxState) {
    if mode.syntax_name().is_none() {
        return (
            crate::modes::highlight_builtin_line(mode, line),
            SyntaxState::Builtin(BuiltinState),
        );
    }
    let original_chars = line.chars().count();
    let mut parse_text = String::with_capacity(line.len() + 1);
    parse_text.push_str(line);
    if !parse_text.ends_with('\n') {
        parse_text.push('\n');
    }
    highlight_line_prepared(mode, &parse_text, original_chars, state)
}

/// Optimized entry point for `Buffer`: `parse_text` already includes a
/// trailing newline and `original_chars` is the char length without that
/// synthetic newline.
pub fn highlight_line_prepared(
    mode: ModeId,
    parse_text: &str,
    original_chars: usize,
    state: SyntaxState,
) -> (Vec<Span>, SyntaxState) {
    if mode.syntax_name().is_none() {
        let line = parse_text.strip_suffix('\n').unwrap_or(parse_text);
        let _ = original_chars;
        return (
            crate::modes::highlight_builtin_line(mode, line),
            SyntaxState::Builtin(BuiltinState),
        );
    }
    let (mut parse, mut scopes) = match state {
        SyntaxState::Syntect { parse, scopes } => (parse, scopes),
        SyntaxState::Builtin(_) => match SyntaxState::default_for_mode(mode) {
            SyntaxState::Syntect { parse, scopes } => (parse, scopes),
            SyntaxState::Builtin(_) => unreachable!(),
        },
    };

    let ops = match parse.parse_line(parse_text, syntax_set()) {
        Ok(ops) => ops,
        Err(_) => {
            return (Vec::new(), SyntaxState::default_for_mode(mode));
        }
    };

    let mut spans: Vec<Span> = Vec::new();
    let mut char_offset = 0usize;
    for (region, op) in ScopeRegionIterator::new(&ops, parse_text) {
        if scopes.apply(op).is_err() {
            return (Vec::new(), SyntaxState::default_for_mode(mode));
        }
        let start = char_offset;
        char_offset += region.chars().count();
        if region.is_empty() {
            continue;
        }
        let kind = stack_token_kind(scopes.as_slice());
        if kind == TokenKind::Default {
            continue;
        }
        let start = start.min(original_chars);
        let end = char_offset.min(original_chars);
        if start >= end {
            continue;
        }
        if let Some(last) = spans.last_mut()
            && last.end == start
            && last.kind == kind
        {
            last.end = end;
        } else {
            spans.push(Span { start, end, kind });
        }
    }

    (
        spans,
        SyntaxState::Syntect { parse, scopes },
    )
}
