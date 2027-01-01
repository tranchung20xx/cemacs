use crate::display::Color;
use crate::modes::TokenKind;

/// 24-bit color theme. Edit a field here to recolor an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub region_bg: Color,
    pub cursor_bg: Color,
    pub cursor_fg: Color,
    pub isearch_bg: Color,
    pub isearch_current_bg: Color,
    pub isearch_fg: Color,
    pub isearch_current_fg: Color,
    pub modeline_active_bg: Color,
    pub modeline_active_fg: Color,
    pub modeline_inactive_bg: Color,
    pub modeline_inactive_fg: Color,
    pub border_fg: Color,
    pub linenum_fg: Color,
    pub dir_fg: Color,
    pub comment_fg: Color,
    pub keyword_fg: Color,
    pub string_fg: Color,
    pub number_fg: Color,
    pub type_fg: Color,
    pub heading_fg: Color,
    pub preproc_fg: Color,
    pub error_fg: Color,
    pub warning_fg: Color,
    pub note_fg: Color,
}

impl Theme {
    /// Modus Vivendi-inspired dark theme.
    pub const fn modus_vivendi() -> Self {
        Self {
            bg: Color::rgb(0x00, 0x00, 0x00),
            fg: Color::rgb(0xff, 0xff, 0xff),
            region_bg: Color::rgb(0x2f, 0x38, 0x49),
            cursor_bg: Color::rgb(0xff, 0xdd, 0x33),
            cursor_fg: Color::rgb(0x00, 0x00, 0x00),
            isearch_bg: Color::rgb(0x22, 0x57, 0x6c),
            isearch_current_bg: Color::rgb(0x70, 0x4f, 0x00),
            isearch_fg: Color::rgb(0xff, 0xff, 0xff),
            isearch_current_fg: Color::rgb(0xff, 0xff, 0xff),
            modeline_active_bg: Color::rgb(0x50, 0x50, 0x50),
            modeline_active_fg: Color::rgb(0xff, 0xff, 0xff),
            modeline_inactive_bg: Color::rgb(0x2d, 0x2d, 0x2d),
            modeline_inactive_fg: Color::rgb(0x96, 0x96, 0x96),
            border_fg: Color::rgb(0x64, 0x64, 0x64),
            linenum_fg: Color::rgb(0x70, 0x70, 0x70),
            dir_fg: Color::rgb(0x6f, 0xb7, 0xff),
            comment_fg: Color::rgb(0x98, 0x98, 0x98),
            keyword_fg: Color::rgb(0xb6, 0xa0, 0xff),
            string_fg: Color::rgb(0x79, 0xa8, 0xff),
            number_fg: Color::rgb(0x00, 0xd3, 0xd0),
            type_fg: Color::rgb(0x6a, 0xe4, 0xb9),
            heading_fg: Color::rgb(0xfe, 0xac, 0xd0),
            preproc_fg: Color::rgb(0xff, 0x7f, 0x9f),
            error_fg: Color::rgb(0xff, 0x5f, 0x59),
            warning_fg: Color::rgb(0xf0, 0xb0, 0x40),
            note_fg: Color::rgb(0x6f, 0xb7, 0xff),
        }
    }

    /// Modus Operandi-inspired light theme.
    pub const fn modus_operandi() -> Self {
        Self {
            bg: Color::rgb(0xff, 0xff, 0xff),
            fg: Color::rgb(0x00, 0x00, 0x00),
            region_bg: Color::rgb(0xc9, 0xd6, 0xff),
            cursor_bg: Color::rgb(0x00, 0x00, 0x00),
            cursor_fg: Color::rgb(0xff, 0xff, 0xff),
            isearch_bg: Color::rgb(0xff, 0xe0, 0x80),
            isearch_current_bg: Color::rgb(0xff, 0xb0, 0x40),
            isearch_fg: Color::rgb(0x00, 0x00, 0x00),
            isearch_current_fg: Color::rgb(0x00, 0x00, 0x00),
            modeline_active_bg: Color::rgb(0xdd, 0xdd, 0xdd),
            modeline_active_fg: Color::rgb(0x00, 0x00, 0x00),
            modeline_inactive_bg: Color::rgb(0xee, 0xee, 0xee),
            modeline_inactive_fg: Color::rgb(0x44, 0x44, 0x44),
            border_fg: Color::rgb(0x80, 0x80, 0x80),
            linenum_fg: Color::rgb(0x66, 0x66, 0x66),
            dir_fg: Color::rgb(0x00, 0x5f, 0xd7),
            comment_fg: Color::rgb(0x50, 0x50, 0x50),
            keyword_fg: Color::rgb(0x53, 0x00, 0xaa),
            string_fg: Color::rgb(0x00, 0x40, 0x80),
            number_fg: Color::rgb(0x00, 0x4e, 0x4e),
            type_fg: Color::rgb(0x00, 0x60, 0x50),
            heading_fg: Color::rgb(0x80, 0x00, 0x50),
            preproc_fg: Color::rgb(0x80, 0x30, 0x00),
            error_fg: Color::rgb(0xc0, 0x00, 0x00),
            warning_fg: Color::rgb(0x9a, 0x5a, 0x00),
            note_fg: Color::rgb(0x00, 0x5f, 0xaf),
        }
    }

    /// Gruber Darker theme, palette taken from rexim/gruber-darker-theme
    /// (`gruber-darker-theme.el`).
    ///
    /// Palette: fg #e4e4ef, fg+1 #f4f4ff, fg+2 #f5f5f5, white #ffffff,
    /// bg-1 #101010, bg #181818, bg+1 #282828, bg+2 #453d41, bg+3 #484848,
    /// bg+4 #52494e, red #f43841, green #73c936, yellow #ffdd33,
    /// brown #cc8c3c, quartz #95a99f, niagara-1 #565f73, niagara #96a6c8,
    /// wisteria #9e95c7.
    pub const fn gruber_darker() -> Self {
        Self {
            bg: Color::rgb(0x18, 0x18, 0x18),
            fg: Color::rgb(0xe4, 0xe4, 0xef),
            // region: bg+3
            region_bg: Color::rgb(0x48, 0x48, 0x48),
            // cursor: yellow block with dark text
            cursor_bg: Color::rgb(0xff, 0xdd, 0x33),
            cursor_fg: Color::rgb(0x18, 0x18, 0x18),
            // isearch: other matches on niagara, current match on yellow
            // with dark text so matches and the active match stand out.
            isearch_fg: Color::rgb(0x18, 0x18, 0x18),
            isearch_bg: Color::rgb(0x96, 0xa6, 0xc8),
            isearch_current_fg: Color::rgb(0x18, 0x18, 0x18),
            isearch_current_bg: Color::rgb(0xff, 0xdd, 0x33),
            // mode-line: bg+1 / white; mode-line-inactive: bg+1 / quartz
            modeline_active_bg: Color::rgb(0x28, 0x28, 0x28),
            modeline_active_fg: Color::rgb(0xff, 0xff, 0xff),
            modeline_inactive_bg: Color::rgb(0x28, 0x28, 0x28),
            modeline_inactive_fg: Color::rgb(0x95, 0xa9, 0x9f),
            // border: fg bg+2 (vertical-border)
            border_fg: Color::rgb(0x45, 0x3d, 0x41),
            // line-number: fg bg+4
            linenum_fg: Color::rgb(0x52, 0x49, 0x4e),
            // neo-dir-link-face / minibuffer-prompt / link: niagara
            dir_fg: Color::rgb(0x96, 0xa6, 0xc8),
            // font-lock-comment-face / comment-delimiter-face: brown
            comment_fg: Color::rgb(0xcc, 0x8c, 0x3c),
            // font-lock-keyword-face: yellow (bold)
            keyword_fg: Color::rgb(0xff, 0xdd, 0x33),
            // font-lock-string-face: green
            string_fg: Color::rgb(0x73, 0xc9, 0x36),
            // font-lock-constant-face: quartz
            number_fg: Color::rgb(0x95, 0xa9, 0x9f),
            // font-lock-type-face: quartz
            type_fg: Color::rgb(0x95, 0xa9, 0x9f),
            // org-agenda-structure / slide titles: niagara
            heading_fg: Color::rgb(0x96, 0xa6, 0xc8),
            // font-lock-preprocessor-face: quartz
            preproc_fg: Color::rgb(0x95, 0xa9, 0x9f),
            // compilation-error / font-lock-warning: red (red-1 #c73c3f for
            // org-todo / isearch-fail, red #f43841 for warnings)
            error_fg: Color::rgb(0xf4, 0x38, 0x41),
            warning_fg: Color::rgb(0xff, 0xdd, 0x33),
            note_fg: Color::rgb(0x96, 0xa6, 0xc8),
        }
    }

    pub fn token_fg(&self, kind: TokenKind) -> Color {
        match kind {
            TokenKind::Default => self.fg,
            TokenKind::Comment => self.comment_fg,
            TokenKind::Keyword => self.keyword_fg,
            TokenKind::String => self.string_fg,
            TokenKind::Number => self.number_fg,
            TokenKind::Type => self.type_fg,
            TokenKind::Heading => self.heading_fg,
            TokenKind::Preprocessor => self.preproc_fg,
            TokenKind::Directory => self.dir_fg,
        }
    }
}

pub type ThemeFactory = fn() -> Theme;
pub type ThemeEntry = (&'static str, ThemeFactory);

pub const THEMES: &[ThemeEntry] = &[
    ("modus-vivendi", Theme::modus_vivendi as fn() -> Theme),
    ("modus-operandi", Theme::modus_operandi as fn() -> Theme),
    ("gruber-darker", Theme::gruber_darker as fn() -> Theme),
];

pub fn theme_by_name(name: &str) -> Option<Theme> {
    THEMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, make)| make())
}

pub fn theme_names() -> Vec<&'static str> {
    THEMES.iter().map(|(n, _)| *n).collect()
}