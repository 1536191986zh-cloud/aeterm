pub mod agy_hook;
pub mod config;
pub mod input;
pub mod layout;
pub mod session;
pub mod shell;
pub mod snapshot;
pub mod terminal;

pub use agy_hook::{
    agy_hooks_json_path, default_hook_events_dir, handle_agy_hook_payload, handle_cli_agy_hook,
    install_agy_hook, is_agy_hook_installed, poll_hook_events, uninstall_agy_hook, AgyHookEvent,
    AETERM_HOOK_DIR_ENV, AETERM_PANE_ID_ENV, AGY_HOOK_ENTRY_KEY,
};

pub use config::{
    AppConfig, AppearanceConfig, BackdropMode, ConfigManager, CursorStyleConfig, FontConfig,
    GeneralConfig, KeybindingsConfig, LanguageConfig, ThemeConfig, UiLocale,
};
pub use input::{encode_key, encode_mouse_sgr, encode_paste, KeyInput, Modifiers};
pub use layout::{PaneId, Rect, Tab, TabId, Workspace, WorkspaceId};
pub use session::{
    LocalConPtyProvider, SessionConfig, SessionEvent, SessionEventCallback, SessionId,
    SessionProvider,
};
pub use shell::{default_shell, discover_shells, ShellKind, ShellProfile};
pub use snapshot::{
    infer_workspace_name, load_snapshot, sanitize_dir_path, save_snapshot, PaneSnapshot,
    TabSnapshot, WorkspaceSnapshot, SNAPSHOT_RESTORED_MARKER,
};
pub use terminal::{
    CellFlags, CursorShapeSnapshot, CursorSnapshot, HoveredLink, LinkTarget, RenderCell,
    RenderSnapshot, SearchMatch, TerminalSession,
};
