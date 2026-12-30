use aeterm_core::UiLocale;

pub struct Strings {
    // Sidebar
    pub workspaces: &'static str,
    pub sidebar_new_workspace: &'static str,
    pub sidebar_collapse_tooltip: &'static str,
    pub sidebar_new_tab_tooltip: &'static str,
    pub commands: &'static str,
    pub settings: &'static str,
    pub menu_rename: &'static str,
    pub menu_new_terminal_here: &'static str,
    pub menu_open_in_explorer: &'static str,
    pub menu_remove_workspace: &'static str,

    // Agent / terminal states
    pub state_running: &'static str,
    pub state_waiting: &'static str,
    pub state_completed: &'static str,
    pub state_error: &'static str,
    pub state_idle: &'static str,

    // Topbar `+ ▾` dropdown
    pub profiles: &'static str,
    pub menu_command_palette: &'static str,
    pub menu_settings: &'static str,

    // Tab context menu
    pub tab_new: &'static str,
    pub tab_duplicate: &'static str,
    pub tab_rename: &'static str,
    pub tab_reset_auto_title: &'static str,
    pub tab_close: &'static str,
    pub tab_close_others: &'static str,
    pub tab_close_right: &'static str,

    // Terminal context menu
    pub ctx_copy: &'static str,
    pub ctx_paste: &'static str,
    pub ctx_find: &'static str,
    pub ctx_clear: &'static str,

    // Find bar
    pub find_placeholder: &'static str,

    // Settings modal
    pub settings_title: &'static str,
    pub settings_nav_appearance: &'static str,
    pub settings_nav_typography: &'static str,
    pub settings_nav_behavior: &'static str,
    pub settings_theme: &'static str,
    pub settings_backdrop: &'static str,
    pub backdrop_solid: &'static str,
    pub settings_opacity: &'static str,
    pub settings_pad_x: &'static str,
    pub settings_pad_y: &'static str,
    pub settings_font_family: &'static str,
    pub settings_font_size: &'static str,
    pub settings_line_height: &'static str,
    pub settings_preview: &'static str,
    pub settings_language: &'static str,
    pub lang_auto: &'static str,
    pub settings_cursor_style: &'static str,
    pub cursor_bar: &'static str,
    pub cursor_block: &'static str,
    pub cursor_underline: &'static str,
    pub toggle_blink_title: &'static str,
    pub toggle_blink_sub: &'static str,
    pub toggle_copy_on_select_title: &'static str,
    pub toggle_copy_on_select_sub: &'static str,
    pub toggle_restore_snapshot_title: &'static str,
    pub toggle_restore_snapshot_sub: &'static str,
    pub settings_agy_section: &'static str,
    pub settings_agy_title: &'static str,
    pub settings_agy_sub: &'static str,
    pub settings_agy_install: &'static str,
    pub settings_agy_uninstall: &'static str,
    pub settings_agy_installed_badge: &'static str,
    pub settings_agy_not_installed_badge: &'static str,
    pub save_config_btn: &'static str,

    // New Workspace modal
    pub new_ws_title: &'static str,
    pub new_ws_dir_label: &'static str,
    pub new_ws_browse: &'static str,
    pub new_ws_dir_hint: &'static str,
    pub new_ws_dir_found: &'static str,
    pub new_ws_dir_is_file: &'static str,
    pub new_ws_dir_missing: &'static str,
    pub new_ws_dir_empty_err: &'static str,
    pub new_ws_create_dir_err_prefix: &'static str,
    pub new_ws_name_label: &'static str,
    pub new_ws_name_hint: &'static str,
    pub new_ws_create: &'static str,
    pub new_ws_create_and_add: &'static str,
    pub new_ws_cancel: &'static str,
    pub folder_picker_title: &'static str,

    // MRU Tab Switcher
    pub switcher_title: &'static str,
    pub switcher_hint: &'static str,
    pub tab_exited: &'static str,

    // Floating capsules
    pub zoom_reset_suffix: &'static str,

    // Toasts
    pub toast_copied: &'static str,
    pub toast_copy_failed: &'static str,
    pub toast_copied_dir: &'static str,
    pub toast_opened_link: &'static str,
    pub toast_revealed_file: &'static str,
    pub toast_opened_folder: &'static str,
    pub toast_open_failed: &'static str,
    pub toast_saved_config: &'static str,
    pub toast_save_failed: &'static str,
    pub toast_config_reloaded: &'static str,
    pub toast_language_updated: &'static str,
    pub toast_agy_hook_installed: &'static str,
    pub toast_agy_hook_uninstalled: &'static str,
    pub toast_agy_hook_failed: &'static str,
}

static EN_US: Strings = Strings {
    workspaces: "WORKSPACES",
    sidebar_new_workspace: "New Workspace (Ctrl+Shift+N)",
    sidebar_collapse_tooltip: "Hide Sidebar (Ctrl+B)",
    sidebar_new_tab_tooltip: "New Terminal (right-click to pick shell)",
    commands: "Commands (F2 / Ctrl+Shift+P)",
    settings: "Settings (Ctrl+,)",
    menu_rename: "Rename",
    menu_new_terminal_here: "New Terminal Here",
    menu_open_in_explorer: "Open in Explorer",
    menu_remove_workspace: "Remove Workspace",

    state_running: "Running",
    state_waiting: "Needs approval",
    state_completed: "Done",
    state_error: "Error",
    state_idle: "Idle",

    profiles: "PROFILES",
    menu_command_palette: "Command Palette   F2",
    menu_settings: "Settings...   Ctrl+,",

    tab_new: "New Tab   Ctrl+Shift+T",
    tab_duplicate: "Duplicate Tab",
    tab_rename: "Rename",
    tab_reset_auto_title: "Reset Auto Title",
    tab_close: "Close Tab   Ctrl+Shift+W",
    tab_close_others: "Close Other Tabs",
    tab_close_right: "Close Tabs to the Right",

    ctx_copy: "Copy   Ctrl+Shift+C",
    ctx_paste: "Paste   Ctrl+V",
    ctx_find: "Find...   Ctrl+Shift+F",
    ctx_clear: "Clear Terminal",

    find_placeholder: "Find in terminal...",

    settings_title: "Settings",
    settings_nav_appearance: "Appearance",
    settings_nav_typography: "Typography",
    settings_nav_behavior: "Behavior",
    settings_theme: "THEME",
    settings_backdrop: "WINDOW BACKDROP",
    backdrop_solid: "Solid",
    settings_opacity: "Background Opacity",
    settings_pad_x: "Horizontal Padding",
    settings_pad_y: "Vertical Padding",
    settings_font_family: "FONT FAMILY",
    settings_font_size: "Font Size",
    settings_line_height: "Line Height",
    settings_preview: "PREVIEW",
    settings_language: "LANGUAGE",
    lang_auto: "Auto (System)",
    settings_cursor_style: "CURSOR STYLE",
    cursor_bar: "Bar",
    cursor_block: "Block",
    cursor_underline: "Underline",
    toggle_blink_title: "Blink cursor",
    toggle_blink_sub: "Pulse the cursor while the window is focused",
    toggle_copy_on_select_title: "Copy on select",
    toggle_copy_on_select_sub: "Automatically copy selected text on mouse release",
    toggle_restore_snapshot_title: "Restore session snapshot",
    toggle_restore_snapshot_sub: "Reopen workspaces and tabs when launching aeterm",
    settings_agy_section: "ANTIGRAVITY (AGY) INTEGRATION",
    settings_agy_title: "Sync agy session titles & status",
    settings_agy_sub: "Manages only the aeterm-status entry in ~/.gemini/config/hooks.json",
    settings_agy_install: "Install Hook",
    settings_agy_uninstall: "Uninstall Hook",
    settings_agy_installed_badge: "Installed",
    settings_agy_not_installed_badge: "Not installed (zero-config active)",
    save_config_btn: "Save to config.toml",

    new_ws_title: "New Workspace",
    new_ws_dir_label: "PROJECT DIRECTORY",
    new_ws_browse: "Browse…",
    new_ws_dir_hint: "Enter a folder path or click Browse…",
    new_ws_dir_found: "Directory found",
    new_ws_dir_is_file: "Path is a file, not a directory",
    new_ws_dir_missing: "Directory does not exist",
    new_ws_dir_empty_err: "Please enter a directory path",
    new_ws_create_dir_err_prefix: "Failed to create folder",
    new_ws_name_label: "WORKSPACE NAME",
    new_ws_name_hint: "Auto-filled from folder name",
    new_ws_create: "Create",
    new_ws_create_and_add: "Create Folder & Add",
    new_ws_cancel: "Cancel",
    folder_picker_title: "Select Workspace Directory",

    switcher_title: "Switch Terminal",
    switcher_hint: "Release Ctrl to switch",
    tab_exited: "exited",

    zoom_reset_suffix: "Reset",

    toast_copied: "Copied",
    toast_copy_failed: "Copy failed",
    toast_copied_dir: "Copied directory",
    toast_opened_link: "Opened link",
    toast_revealed_file: "Revealed in Explorer",
    toast_opened_folder: "Opened folder",
    toast_open_failed: "Open failed",
    toast_saved_config: "Saved config.toml",
    toast_save_failed: "Save failed",
    toast_config_reloaded: "Config reloaded",
    toast_language_updated: "Language: English",
    toast_agy_hook_installed: "agy hook installed",
    toast_agy_hook_uninstalled: "agy hook removed",
    toast_agy_hook_failed: "Failed to update agy hook",
};

static ZH_CN: Strings = Strings {
    workspaces: "工作区",
    sidebar_new_workspace: "新建工作区 (Ctrl+Shift+N)",
    sidebar_collapse_tooltip: "收起侧边栏 (Ctrl+B)",
    sidebar_new_tab_tooltip: "新建终端（右键选择 Shell）",
    commands: "命令面板 (F2 / Ctrl+Shift+P)",
    settings: "设置 (Ctrl+,)",
    menu_rename: "重命名",
    menu_new_terminal_here: "在此新建终端",
    menu_open_in_explorer: "在资源管理器中打开",
    menu_remove_workspace: "移除工作区",

    state_running: "运行中",
    state_waiting: "等待确认",
    state_completed: "已完成",
    state_error: "出错",
    state_idle: "空闲",

    profiles: "配置档案",
    menu_command_palette: "命令面板   F2",
    menu_settings: "设置…   Ctrl+,",

    tab_new: "新建标签   Ctrl+Shift+T",
    tab_duplicate: "复制标签",
    tab_rename: "重命名",
    tab_reset_auto_title: "恢复自动标题",
    tab_close: "关闭标签   Ctrl+Shift+W",
    tab_close_others: "关闭其他标签",
    tab_close_right: "关闭右侧标签",

    ctx_copy: "复制   Ctrl+Shift+C",
    ctx_paste: "粘贴   Ctrl+V",
    ctx_find: "查找…   Ctrl+Shift+F",
    ctx_clear: "清屏",

    find_placeholder: "在终端中查找…",

    settings_title: "设置",
    settings_nav_appearance: "外观",
    settings_nav_typography: "字体",
    settings_nav_behavior: "行为",
    settings_theme: "主题",
    settings_backdrop: "窗口材质",
    backdrop_solid: "纯色",
    settings_opacity: "背景不透明度",
    settings_pad_x: "水平内边距",
    settings_pad_y: "垂直内边距",
    settings_font_family: "字体",
    settings_font_size: "字号",
    settings_line_height: "行高",
    settings_preview: "预览",
    settings_language: "界面语言",
    lang_auto: "跟随系统",
    settings_cursor_style: "光标样式",
    cursor_bar: "竖线",
    cursor_block: "方块",
    cursor_underline: "下划线",
    toggle_blink_title: "光标闪烁",
    toggle_blink_sub: "窗口聚焦时使光标周期闪烁",
    toggle_copy_on_select_title: "选中即复制",
    toggle_copy_on_select_sub: "拖选松开鼠标后自动复制文本（保留高亮）",
    toggle_restore_snapshot_title: "恢复会话快照",
    toggle_restore_snapshot_sub: "启动 aeterm 时自动恢复上次的工作区与标签",
    settings_agy_section: "ANTIGRAVITY (AGY) 联动",
    settings_agy_title: "自动同步 agy 会话标题与状态",
    settings_agy_sub: "在 ~/.gemini/config/hooks.json 中仅维护 aeterm-status 节点，不覆盖其他配置",
    settings_agy_install: "一键安装 Hook",
    settings_agy_uninstall: "卸载 Hook",
    settings_agy_installed_badge: "已启用",
    settings_agy_not_installed_badge: "未启用（使用零配置检测）",
    save_config_btn: "保存到 config.toml",

    new_ws_title: "新建工作区",
    new_ws_dir_label: "项目目录",
    new_ws_browse: "浏览…",
    new_ws_dir_hint: "请输入文件夹路径或点击「浏览…」",
    new_ws_dir_found: "目录可用",
    new_ws_dir_is_file: "该路径是文件，不是目录",
    new_ws_dir_missing: "目录不存在",
    new_ws_dir_empty_err: "请输入目录路径",
    new_ws_create_dir_err_prefix: "创建目录失败",
    new_ws_name_label: "工作区名称",
    new_ws_name_hint: "默认使用文件夹名称",
    new_ws_create: "创建",
    new_ws_create_and_add: "创建目录并添加",
    new_ws_cancel: "取消",
    folder_picker_title: "选择工作区目录",

    switcher_title: "切换终端",
    switcher_hint: "松开 Ctrl 确认切换",
    tab_exited: "已退出",

    zoom_reset_suffix: "重置",

    toast_copied: "已复制",
    toast_copy_failed: "复制失败",
    toast_copied_dir: "已复制目录",
    toast_opened_link: "已打开链接",
    toast_revealed_file: "已在资源管理器中定位",
    toast_opened_folder: "已打开文件夹",
    toast_open_failed: "打开失败",
    toast_saved_config: "已保存 config.toml",
    toast_save_failed: "保存失败",
    toast_config_reloaded: "配置已重载",
    toast_language_updated: "语言：简体中文",
    toast_agy_hook_installed: "已安装 agy Hook",
    toast_agy_hook_uninstalled: "已卸载 agy Hook",
    toast_agy_hook_failed: "更新 agy Hook 失败",
};

pub fn strings(locale: UiLocale) -> &'static Strings {
    match locale {
        UiLocale::ZhCn => &ZH_CN,
        UiLocale::EnUs => &EN_US,
    }
}

pub fn scroll_bottom_label(locale: UiLocale, lines: usize) -> String {
    match locale {
        UiLocale::ZhCn => format!("{lines} 行 · 回到底部"),
        UiLocale::EnUs => format!("{lines} lines · Bottom"),
    }
}

pub fn theme_toast(locale: UiLocale, name: &str) -> String {
    match locale {
        UiLocale::ZhCn => format!("主题：{name}"),
        UiLocale::EnUs => format!("Theme: {name}"),
    }
}

pub fn backdrop_toast(locale: UiLocale, label: &str) -> String {
    match locale {
        UiLocale::ZhCn => format!("窗口材质：{label}"),
        UiLocale::EnUs => format!("Backdrop: {label}"),
    }
}

pub fn workspace_created_toast(locale: UiLocale, name: &str) -> String {
    match locale {
        UiLocale::ZhCn => format!("已创建工作区：{name}"),
        UiLocale::EnUs => format!("Workspace created: {name}"),
    }
}
