use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_shell: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub init_command: Option<String>,
}

impl WorkspaceProfile {
    pub fn is_empty(&self) -> bool {
        self.default_shell
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
            && self.env.iter().all(|(k, _)| k.trim().is_empty())
            && self
                .init_command
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
    }

    pub fn normalized(&self) -> Self {
        let default_shell = self
            .default_shell
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let env = self
            .env
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim();
                if key.is_empty() {
                    None
                } else {
                    Some((key.to_string(), v.clone()))
                }
            })
            .collect();
        let init_command = self
            .init_command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        Self {
            default_shell,
            env,
            init_command,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchTabSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell_id: Option<String>,
    /// Optional path relative to `Workspace::root_dir` (or absolute path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl LaunchTabSpec {
    pub fn resolve_cwd(&self, root_dir: &Path) -> PathBuf {
        match self.cwd.as_deref() {
            Some(p) if !p.as_os_str().is_empty() => {
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    root_dir.join(p)
                }
            }
            _ => root_dir.to_path_buf(),
        }
    }

    pub fn normalized(&self) -> Self {
        let title = self
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let shell_id = self
            .shell_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let cwd = self
            .cwd
            .as_deref()
            .map(|p| p.to_string_lossy().trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let command = self
            .command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        Self {
            title,
            shell_id,
            cwd,
            command,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(pub Uuid);

impl TabId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for TabId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneId(pub Uuid);

impl PaneId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for PaneId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub custom_title: Option<String>,
    pub pane_id: PaneId,
}

impl Tab {
    pub fn new(title: impl Into<String>, pane_id: PaneId) -> Self {
        Self {
            id: TabId::new(),
            title: title.into(),
            custom_title: None,
            pane_id,
        }
    }

    pub fn display_title(&self) -> &str {
        self.custom_title.as_deref().unwrap_or(&self.title)
    }
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub root_dir: PathBuf,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub mru_tabs: Vec<TabId>,
    pub collapsed: bool,
    pub profile: WorkspaceProfile,
    pub launch_template: Vec<LaunchTabSpec>,
}

impl Workspace {
    pub fn new(name: impl Into<String>, root_dir: PathBuf, initial_tab: Tab) -> Self {
        let mru_tabs = vec![initial_tab.id];
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            root_dir,
            tabs: vec![initial_tab],
            active_tab: 0,
            mru_tabs,
            collapsed: false,
            profile: WorkspaceProfile::default(),
            launch_template: Vec::new(),
        }
    }

    pub fn new_dormant(name: impl Into<String>, root_dir: PathBuf) -> Self {
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            root_dir,
            tabs: Vec::new(),
            active_tab: 0,
            mru_tabs: Vec::new(),
            collapsed: false,
            profile: WorkspaceProfile::default(),
            launch_template: Vec::new(),
        }
    }

    pub fn from_parts(
        id: WorkspaceId,
        name: impl Into<String>,
        root_dir: PathBuf,
        tabs: Vec<Tab>,
        active_tab: usize,
    ) -> Self {
        let active_tab = if tabs.is_empty() {
            0
        } else {
            active_tab.min(tabs.len() - 1)
        };
        let mut mru_tabs = Vec::with_capacity(tabs.len());
        if let Some(active) = tabs.get(active_tab) {
            mru_tabs.push(active.id);
        }
        for tab in &tabs {
            if !mru_tabs.contains(&tab.id) {
                mru_tabs.push(tab.id);
            }
        }
        Self {
            id,
            name: name.into(),
            root_dir,
            tabs,
            active_tab,
            mru_tabs,
            collapsed: false,
            profile: WorkspaceProfile::default(),
            launch_template: Vec::new(),
        }
    }

    pub fn is_dormant(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn clear_tabs(&mut self) -> Vec<Tab> {
        self.active_tab = 0;
        self.mru_tabs.clear();
        std::mem::take(&mut self.tabs)
    }

    pub fn current_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn current_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    pub fn tab_index_by_id(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn touch_mru(&mut self, id: TabId) {
        self.mru_tabs.retain(|&tid| tid != id && self.tabs.iter().any(|t| t.id == tid));
        if self.tabs.iter().any(|t| t.id == id) {
            self.mru_tabs.insert(0, id);
        }
        for tab in &self.tabs {
            if !self.mru_tabs.contains(&tab.id) {
                self.mru_tabs.push(tab.id);
            }
        }
    }

    pub fn mru_order(&self) -> Vec<TabId> {
        let mut out = Vec::with_capacity(self.tabs.len());
        for &tid in &self.mru_tabs {
            if self.tabs.iter().any(|t| t.id == tid) && !out.contains(&tid) {
                out.push(tid);
            }
        }
        for tab in &self.tabs {
            if !out.contains(&tab.id) {
                out.push(tab.id);
            }
        }
        out
    }

    pub fn push_tab(&mut self, tab: Tab) {
        let id = tab.id;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.touch_mru(id);
    }

    pub fn insert_tab(&mut self, idx: usize, tab: Tab) {
        let id = tab.id;
        let insert_at = idx.min(self.tabs.len());
        self.tabs.insert(insert_at, tab);
        self.active_tab = insert_at;
        self.touch_mru(id);
    }

    pub fn select_tab(&mut self, idx: usize) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        self.active_tab = idx;
        let id = self.tabs[idx].id;
        self.touch_mru(id);
        true
    }

    pub fn select_tab_by_id(&mut self, id: TabId) -> bool {
        let Some(idx) = self.tab_index_by_id(id) else {
            return false;
        };
        self.select_tab(idx)
    }

    pub fn remove_tab(&mut self, idx: usize) -> Option<Tab> {
        if idx >= self.tabs.len() {
            return None;
        }
        let was_active = idx == self.active_tab;
        let prev_active_id = self.current_tab().map(|t| t.id);
        let removed = self.tabs.remove(idx);
        self.mru_tabs.retain(|&tid| tid != removed.id);

        if self.tabs.is_empty() {
            self.active_tab = 0;
        } else if was_active {
            let next_idx = self
                .mru_tabs
                .iter()
                .find_map(|&tid| self.tab_index_by_id(tid))
                .unwrap_or_else(|| idx.min(self.tabs.len() - 1));
            self.active_tab = next_idx;
            let next_id = self.tabs[next_idx].id;
            self.touch_mru(next_id);
        } else {
            self.active_tab = prev_active_id
                .and_then(|id| self.tab_index_by_id(id))
                .unwrap_or(0);
        }

        Some(removed)
    }

    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let active_id = self.current_tab().map(|t| t.id);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(id) = active_id {
            if let Some(idx) = self.tab_index_by_id(id) {
                self.active_tab = idx;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_tab(name: &str) -> Tab {
        Tab::new(name, PaneId::new())
    }

    #[test]
    fn mru_order_and_select_updates_stack() {
        let t1 = make_tab("t1");
        let t2 = make_tab("t2");
        let t3 = make_tab("t3");
        let (id1, id2, id3) = (t1.id, t2.id, t3.id);

        let mut ws = Workspace::new("ws", PathBuf::from("."), t1);
        ws.push_tab(t2);
        ws.push_tab(t3);
        assert_eq!(ws.active_tab, 2);
        assert_eq!(ws.mru_order(), vec![id3, id2, id1]);

        assert!(ws.select_tab(0));
        assert_eq!(ws.active_tab, 0);
        assert_eq!(ws.mru_order(), vec![id1, id3, id2]);
    }

    #[test]
    fn remove_active_tab_falls_back_to_next_mru() {
        let t1 = make_tab("t1");
        let t2 = make_tab("t2");
        let t3 = make_tab("t3");
        let (id1, id2, id3) = (t1.id, t2.id, t3.id);

        let mut ws = Workspace::new("ws", PathBuf::from("."), t1);
        ws.push_tab(t2);
        ws.push_tab(t3);
        ws.select_tab(0); // MRU: [t1, t3, t2]

        let removed = ws.remove_tab(0).expect("removed t1");
        assert_eq!(removed.id, id1);
        assert_eq!(ws.current_tab().map(|t| t.id), Some(id3));
        assert_eq!(ws.mru_order(), vec![id3, id2]);
    }

    #[test]
    fn remove_inactive_tab_preserves_active_tab() {
        let t1 = make_tab("t1");
        let t2 = make_tab("t2");
        let t3 = make_tab("t3");
        let (id1, id3) = (t1.id, t3.id);

        let mut ws = Workspace::new("ws", PathBuf::from("."), t1);
        ws.push_tab(t2);
        ws.push_tab(t3); // active is t3 (index 2)

        ws.remove_tab(0); // remove t1 before active
        assert_eq!(ws.active_tab, 1);
        assert_eq!(ws.current_tab().map(|t| t.id), Some(id3));
        assert_ne!(ws.current_tab().map(|t| t.id), Some(id1));
    }

    #[test]
    fn move_tab_reorders_and_tracks_active_tab_and_mru() {
        let t1 = make_tab("t1");
        let t2 = make_tab("t2");
        let t3 = make_tab("t3");
        let (id1, id2, id3) = (t1.id, t2.id, t3.id);

        let mut ws = Workspace::new("ws", PathBuf::from("."), t1);
        ws.push_tab(t2);
        ws.push_tab(t3);
        ws.select_tab(0); // active t1, MRU [t1, t3, t2]

        assert!(ws.move_tab(0, 2));
        assert_eq!(
            ws.tabs.iter().map(|t| t.id).collect::<Vec<_>>(),
            vec![id2, id3, id1]
        );
        assert_eq!(ws.active_tab, 2);
        assert_eq!(ws.current_tab().map(|t| t.id), Some(id1));
        assert_eq!(ws.mru_order(), vec![id1, id3, id2]);
    }

    #[test]
    fn dormant_workspace_and_clear_tabs_stay_safe() {
        let mut ws = Workspace::new_dormant("dormant", PathBuf::from(r"C:\Projects\demo"));
        assert!(ws.is_dormant());
        assert!(ws.current_tab().is_none());
        assert_eq!(ws.active_tab, 0);
        assert!(ws.mru_order().is_empty());
        assert!(ws.remove_tab(0).is_none());
        assert!(!ws.select_tab(0));
        assert!(!ws.move_tab(0, 0));

        let t1 = make_tab("t1");
        let t2 = make_tab("t2");
        ws.push_tab(t1);
        ws.push_tab(t2);
        assert!(!ws.is_dormant());
        assert_eq!(ws.tabs.len(), 2);

        let cleared = ws.clear_tabs();
        assert_eq!(cleared.len(), 2);
        assert!(ws.is_dormant());
        assert_eq!(ws.active_tab, 0);
        assert!(ws.mru_order().is_empty());
    }

    #[test]
    fn removing_last_tab_leaves_workspace_dormant() {
        let mut ws = Workspace::new("ws", PathBuf::from("."), make_tab("only"));
        let removed = ws.remove_tab(0);
        assert!(removed.is_some());
        assert!(ws.is_dormant());
        assert_eq!(ws.active_tab, 0);
        assert!(ws.current_tab().is_none());
    }

    #[test]
    fn profile_normalization_and_launch_cwd_resolution() {
        let raw = WorkspaceProfile {
            default_shell: Some("  pwsh ".into()),
            env: vec![
                ("  ".into(), "ignored".into()),
                (" RUST_LOG ".into(), "debug".into()),
            ],
            init_command: Some("   ".into()),
        };
        let norm = raw.normalized();
        assert_eq!(norm.default_shell.as_deref(), Some("pwsh"));
        assert_eq!(norm.env, vec![("RUST_LOG".into(), "debug".into())]);
        assert!(norm.init_command.is_none());
        assert!(!norm.is_empty());
        assert!(WorkspaceProfile::default().is_empty());

        let root = Path::new(r"C:\Projects\aeterm");
        let none_spec = LaunchTabSpec::default();
        assert_eq!(none_spec.resolve_cwd(root), root);

        let rel_spec = LaunchTabSpec {
            cwd: Some(PathBuf::from("crates/app")),
            ..Default::default()
        };
        assert_eq!(rel_spec.resolve_cwd(root), root.join("crates/app"));

        let abs_spec = LaunchTabSpec {
            cwd: Some(PathBuf::from(r"D:\shared")),
            ..Default::default()
        };
        assert_eq!(abs_spec.resolve_cwd(root), PathBuf::from(r"D:\shared"));
    }
}
