pub mod agent_metadata;
pub mod agy_hook;
pub mod config;
pub mod input;
pub mod layout;
pub mod session;
pub mod shell;
pub mod snapshot;
pub mod terminal;

pub use agent_metadata::{
    default_agy_annotations_dir, default_agy_history_path, default_codex_session_index_path,
    default_codex_sessions_dir, normalize_dir_key, parse_agy_annotation_title,
    parse_codex_session_index, AgentMetadataStore,
};
pub use agy_hook::{
    agy_hook_status, agy_hooks_json_path, codex_hook_status, codex_hooks_json_path,
    default_hook_events_dir, handle_agy_hook_payload, handle_cli_agy_hook, handle_cli_codex_hook,
    handle_codex_hook_payload, install_agy_hook, install_codex_hook, is_agy_hook_installed,
    poll_hook_events, uninstall_agy_hook, uninstall_codex_hook, watch_hook_events_dir,
    AgentHookEvent, AgyHookEvent, HookEventsWatcher, HookInstallStatus, AETERM_HOOK_DIR_ENV,
    AETERM_PANE_ID_ENV, AGY_HOOK_ENTRY_KEY,
};

pub use config::{
    AppConfig, AppearanceConfig, BackdropMode, ConfigManager, CursorStyleConfig, FontConfig,
    GeneralConfig, KeybindingsConfig, LanguageConfig, ResolvedThemePalette, ThemeConfig, UiLocale,
};
pub use input::{
    encode_alternate_scroll, encode_key, encode_mouse_event, encode_mouse_sgr, encode_paste,
    KeyInput, Modifiers,
};
pub use layout::{
    LaunchTabSpec, PaneId, Rect, Tab, TabId, Workspace, WorkspaceId, WorkspaceProfile,
};
pub use session::{
    LocalConPtyProvider, SessionConfig, SessionEvent, SessionEventCallback, SessionId,
    SessionProvider,
};
pub use shell::{
    default_shell, discover_local_shells, discover_shells, discover_wsl_shells, ShellKind,
    ShellProfile,
};
pub use snapshot::{
    infer_workspace_name, load_snapshot, sanitize_dir_path, save_snapshot, PaneSnapshot,
    TabSnapshot, WorkspaceSnapshot, SNAPSHOT_RESTORED_MARKER,
};
pub use terminal::{
    CellFlags, CursorShapeSnapshot, CursorSnapshot, HoveredLink, LinkTarget, RenderCell,
    RenderSnapshot, SearchMatch, TerminalSession,
};
