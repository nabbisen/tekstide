mod appearance;
mod builtin_theme;
mod explorer;
mod load;
mod mimlys;
mod model;
mod path;
mod profile;
mod recovery;
mod sensitive;
mod system_theme;
mod terminal;
mod theme_write;

pub use appearance::{
    CONTRAST_RULES, Colour, ColourError, ContrastFor, ContrastRatio, FamilyError, FontSettings,
    FontSizes, MAX_FONT_FAMILY_CHARS, MAX_FONT_SIZE_PX, MAX_SCRIM_ALPHA,
    MIN_DIALOG_BORDER_CONTRAST, MIN_FOCUS_CONTRAST, MIN_FONT_SIZE_PX, MIN_SCROLLBAR_CONTRAST,
    MIN_TEXT_CONTRAST, Palette, TERMINAL_NAMED_COLOUR_NAMES, TerminalPalette, ThemeRole,
    ThemeSettings, contrast_ratio, enforce_contrast, parse_family, relative_luminance, rule_ratio,
};
pub use builtin_theme::BuiltInTheme;
pub use explorer::ExplorerSettings;
pub use load::{
    ConfigDiagnostic, ConfigLoadOutcome, ConfigLoadReport, ConfigReloadOutcome, ConfigStore,
    ConfigWarning, parse_and_validate,
};
pub use mimlys::MimlysSettings;
pub use model::{
    AgentSettings, ConfigurationDocument, ConfiguredAiCliAdapter, ConfiguredAiCliProfile,
    FallbackReason, KeybindingSettings, ResourceSettings, SettingFallback,
};
pub use path::{
    ConfigPathError, ConfigPathErrorReason, ConfigPathProvider, ConfigPathResolver,
    ConfigStoragePath,
};
pub use profile::to_ai_cli_profile;
pub use recovery::RecoverySettings;
pub use sensitive::{
    SecuritySensitiveDirection, SecuritySensitiveField, apply_safe_fields, direction,
    security_sensitive_diff,
};
pub use system_theme::{
    SystemAnswer, SystemNote, SystemPlatform, SystemResolution, ThemeChoice, resolve_system_theme,
};
pub use terminal::{
    DEFAULT_SCROLLBACK_LINES, MAX_SCROLLBACK_LINES, SCROLLBACK_BLOCK_SLACK,
    SCROLLBACK_BUDGET_BYTES, SCROLLBACK_BYTES_PER_CELL, SCROLLBACK_FIXED_BYTES_PER_COLUMN,
    SCROLLBACK_ROW_BLOCK, TerminalSettings, effective_scrollback_lines, scrollback_bytes,
};
pub use theme_write::{ThemeBaseRefusal, ThemePreview};

#[cfg(test)]
mod tests;
