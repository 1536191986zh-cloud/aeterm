pub mod config;
pub mod input;
pub mod layout;
pub mod session;
pub mod shell;
pub mod snapshot;
pub mod terminal;

pub use config::{
    AppConfig, AppearanceConfig, BackdropMode, ConfigManager, CursorStyleConfig, FontConfig,
    GeneralConfig, KeybindingsConfig, ThemeConfig,
};
pub use input::{encode_key, encode_mouse_sgr, encode_paste, KeyInput, Modifiers};
pub use layout::{
    DividerHit, NavDirection, PaneId, Rect, SplitDirection, SplitNode, Tab, TabId, Workspace,
    WorkspaceId,
};
pub use session::{
    LocalConPtyProvider, SessionConfig, SessionEvent, SessionEventCallback, SessionId,
    SessionProvider,
};
pub use shell::{default_shell, discover_shells, ShellKind, ShellProfile};
pub use snapshot::{
    infer_workspace_name, load_snapshot, sanitize_dir_path, save_snapshot, PaneSnapshot,
    SplitNodeSnapshot, TabSnapshot, WorkspaceSnapshot, SNAPSHOT_RESTORED_MARKER,
};
pub use terminal::{
    CellFlags, CursorShapeSnapshot, CursorSnapshot, RenderCell, RenderSnapshot, SearchMatch,
    TerminalSession,
};
