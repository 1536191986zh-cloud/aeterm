use crate::layout::{LaunchTabSpec, PaneId, TabId, WorkspaceId, WorkspaceProfile};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneSnapshot {
    pub id: PaneId,
    pub shell_id: String,
    pub cwd: PathBuf,
    pub title: String,
    #[serde(default)]
    pub scrollback_tail: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub id: TabId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_title: Option<String>,
    pub pane: PaneSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub version: u32,
    pub active_workspace: usize,
    pub workspaces: Vec<SingleWorkspaceSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SingleWorkspaceSnapshot {
    pub id: WorkspaceId,
    pub name: String,
    pub root_dir: PathBuf,
    pub active_tab: usize,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "WorkspaceProfile::is_empty")]
    pub profile: WorkspaceProfile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch_template: Vec<LaunchTabSpec>,
    pub tabs: Vec<TabSnapshot>,
}

// Legacy v1 snapshot format kept strictly for migrating split-node trees into flat tabs.
#[derive(Deserialize)]
struct LegacyWorkspaceSnapshotV1 {
    active_workspace: usize,
    workspaces: Vec<LegacySingleWorkspaceSnapshotV1>,
}

#[derive(Deserialize)]
struct LegacySingleWorkspaceSnapshotV1 {
    id: WorkspaceId,
    name: String,
    root_dir: PathBuf,
    active_tab: usize,
    tabs: Vec<LegacyTabSnapshotV1>,
}

#[derive(Deserialize)]
struct LegacyTabSnapshotV1 {
    id: TabId,
    title: String,
    root: LegacySplitNodeV1,
    active_pane: PaneId,
}

#[derive(Deserialize)]
enum LegacySplitNodeV1 {
    Leaf(PaneSnapshot),
    Split {
        first: Box<LegacySplitNodeV1>,
        second: Box<LegacySplitNodeV1>,
    },
}

impl LegacySplitNodeV1 {
    fn collect_leaves(self, out: &mut Vec<PaneSnapshot>) {
        match self {
            LegacySplitNodeV1::Leaf(p) => out.push(p),
            LegacySplitNodeV1::Split { first, second } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }
}

fn migrate_v1(legacy: LegacyWorkspaceSnapshotV1) -> WorkspaceSnapshot {
    let workspaces = legacy
        .workspaces
        .into_iter()
        .map(|ws| {
            let active_legacy_tab = ws.active_tab;
            let mut tabs = Vec::new();
            let mut migrated_active_tab = 0usize;

            for (t_idx, legacy_tab) in ws.tabs.into_iter().enumerate() {
                let mut leaves = Vec::new();
                legacy_tab.root.collect_leaves(&mut leaves);
                for (l_idx, pane) in leaves.into_iter().enumerate() {
                    if t_idx == active_legacy_tab && pane.id == legacy_tab.active_pane {
                        migrated_active_tab = tabs.len();
                    }
                    let id = if l_idx == 0 {
                        legacy_tab.id
                    } else {
                        TabId::new()
                    };
                    let title = if l_idx == 0 || pane.title.trim().is_empty() {
                        legacy_tab.title.clone()
                    } else {
                        pane.title.clone()
                    };
                    tabs.push(TabSnapshot {
                        id,
                        title,
                        custom_title: None,
                        pane,
                    });
                }
            }

            if !tabs.is_empty() {
                migrated_active_tab = migrated_active_tab.min(tabs.len() - 1);
            } else {
                migrated_active_tab = 0;
            }

            SingleWorkspaceSnapshot {
                id: ws.id,
                name: ws.name,
                root_dir: ws.root_dir,
                active_tab: migrated_active_tab,
                collapsed: false,
                profile: WorkspaceProfile::default(),
                launch_template: Vec::new(),
                tabs,
            }
        })
        .collect();

    WorkspaceSnapshot {
        version: 2,
        active_workspace: legacy.active_workspace,
        workspaces,
    }
}

/// Atomically writes workspace layout & scrollback snapshot to disk via temp file + rename.
pub fn save_snapshot(path: &Path, snapshot: &WorkspaceSnapshot) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create snapshot dir {}", parent.display()))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(snapshot)?;
    std::fs::write(&tmp_path, body)
        .with_context(|| format!("write temp snapshot {}", tmp_path.display()))?;
    std::fs::rename(&tmp_path, path)
        .with_context(|| format!("rename snapshot to {}", path.display()))?;
    Ok(())
}

pub const SNAPSHOT_RESTORED_MARKER: &str = "--- snapshot restored ---";

/// Strips surrounding whitespace and matching quotes (common in PowerShell OSC 9;9
/// and Explorer "Copy as path" strings).
pub fn sanitize_dir_path(raw: &str) -> PathBuf {
    let mut s = raw.trim();
    loop {
        let stripped = s
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| s.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')));
        match stripped {
            Some(inner) => s = inner.trim(),
            None => break,
        }
    }
    PathBuf::from(s)
}

/// Derives a friendly workspace display name from a directory path.
pub fn infer_workspace_name(dir: &Path) -> String {
    if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let raw = dir.to_string_lossy();
    let cleaned = raw.trim().trim_end_matches(['\\', '/']).trim_end_matches(':');
    if !cleaned.is_empty() {
        cleaned.to_string()
    } else {
        "Workspace".to_string()
    }
}

fn heal_pane(ps: &mut PaneSnapshot) {
    ps.cwd = sanitize_dir_path(&ps.cwd.to_string_lossy());
    ps.scrollback_tail
        .retain(|line| line.trim() != SNAPSHOT_RESTORED_MARKER);
}

pub fn load_snapshot(path: &Path) -> Option<WorkspaceSnapshot> {
    let raw = std::fs::read(path).ok()?;
    let mut snap: WorkspaceSnapshot = serde_json::from_slice(&raw)
        .or_else(|_| serde_json::from_slice::<LegacyWorkspaceSnapshotV1>(&raw).map(migrate_v1))
        .ok()?;
    if snap.workspaces.is_empty() {
        return None;
    }
    for ws in &mut snap.workspaces {
        ws.root_dir = sanitize_dir_path(&ws.root_dir.to_string_lossy());
        for tab in &mut ws.tabs {
            heal_pane(&mut tab.pane);
        }
    }
    Some(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("aeterm-snap-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("snapshot.json");
        let pane_id = PaneId::new();
        let snap = WorkspaceSnapshot {
            version: 2,
            active_workspace: 0,
            workspaces: vec![SingleWorkspaceSnapshot {
                id: WorkspaceId::new(),
                name: "aeterm".into(),
                root_dir: PathBuf::from(r"C:\Projects\aeterm"),
                active_tab: 0,
                collapsed: true,
                profile: WorkspaceProfile::default(),
                launch_template: Vec::new(),
                tabs: vec![TabSnapshot {
                    id: TabId::new(),
                    title: "pwsh".into(),
                    custom_title: Some("Backend API".into()),
                    pane: PaneSnapshot {
                        id: pane_id,
                        shell_id: "pwsh".into(),
                        cwd: PathBuf::from(r"C:\Projects\aeterm"),
                        title: "pwsh".into(),
                        scrollback_tail: vec!["hello".into()],
                    },
                }],
            }],
        };

        save_snapshot(&path, &snap).expect("save snapshot");
        let loaded = load_snapshot(&path).expect("load snapshot");
        assert_eq!(loaded.version, 2);
        assert_eq!(loaded.workspaces.len(), 1);
        assert_eq!(loaded.workspaces[0].name, "aeterm");
        assert!(loaded.workspaces[0].collapsed);
        assert_eq!(
            loaded.workspaces[0].tabs[0].custom_title.as_deref(),
            Some("Backend API")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_snapshot_v2_without_collapsed_defaults_to_false() {
        let dir = std::env::temp_dir().join(format!("aeterm-snap-v2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("snapshot.json");
        let ws_id = WorkspaceId::new().0;
        let tab_id = TabId::new().0;
        let pane_id = PaneId::new().0;

        let v2_json = serde_json::json!({
            "version": 2,
            "active_workspace": 0,
            "workspaces": [{
                "id": ws_id,
                "name": "demo",
                "root_dir": "C:\\Projects\\aeterm",
                "active_tab": 0,
                "tabs": [{
                    "id": tab_id,
                    "title": "pwsh",
                    "pane": {
                        "id": pane_id,
                        "shell_id": "pwsh",
                        "cwd": "C:\\Projects\\aeterm",
                        "title": "pwsh",
                        "scrollback_tail": []
                    }
                }]
            }]
        });

        std::fs::write(&path, serde_json::to_vec_pretty(&v2_json).unwrap()).expect("write v2");
        let loaded = load_snapshot(&path).expect("load v2 snapshot");
        assert!(!loaded.workspaces[0].collapsed);
        assert!(loaded.workspaces[0].profile.is_empty());
        assert!(loaded.workspaces[0].launch_template.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_round_trips_profile_template_and_dormant_workspace() {
        let dir =
            std::env::temp_dir().join(format!("aeterm-snap-dormant-{}", uuid::Uuid::new_v4()));
        let path = dir.join("snapshot.json");
        let snap = WorkspaceSnapshot {
            version: 2,
            active_workspace: 0,
            workspaces: vec![
                SingleWorkspaceSnapshot {
                    id: WorkspaceId::new(),
                    name: "active-ws".into(),
                    root_dir: PathBuf::from(r"C:\Projects\aeterm"),
                    active_tab: 0,
                    collapsed: false,
                    profile: WorkspaceProfile {
                        default_shell: Some("pwsh".into()),
                        env: vec![("FOO".into(), "bar".into())],
                        init_command: Some("echo ready".into()),
                    },
                    launch_template: vec![
                        LaunchTabSpec {
                            title: Some("Agent".into()),
                            shell_id: Some("pwsh".into()),
                            cwd: None,
                            command: Some("agy".into()),
                        },
                        LaunchTabSpec {
                            title: Some("Shell".into()),
                            shell_id: None,
                            cwd: Some(PathBuf::from("crates/app")),
                            command: None,
                        },
                    ],
                    tabs: vec![TabSnapshot {
                        id: TabId::new(),
                        title: "pwsh".into(),
                        custom_title: None,
                        pane: PaneSnapshot {
                            id: PaneId::new(),
                            shell_id: "pwsh".into(),
                            cwd: PathBuf::from(r"C:\Projects\aeterm"),
                            title: "pwsh".into(),
                            scrollback_tail: vec![],
                        },
                    }],
                },
                SingleWorkspaceSnapshot {
                    id: WorkspaceId::new(),
                    name: "dormant-ws".into(),
                    root_dir: PathBuf::from(r"C:\Projects\api"),
                    active_tab: 0,
                    collapsed: false,
                    profile: WorkspaceProfile::default(),
                    launch_template: vec![LaunchTabSpec {
                        title: Some("Server".into()),
                        shell_id: None,
                        cwd: None,
                        command: Some("cargo run".into()),
                    }],
                    tabs: Vec::new(),
                },
            ],
        };

        save_snapshot(&path, &snap).expect("save snapshot");
        let loaded = load_snapshot(&path).expect("load snapshot");
        assert_eq!(loaded.workspaces.len(), 2);

        let active = &loaded.workspaces[0];
        assert_eq!(active.profile.default_shell.as_deref(), Some("pwsh"));
        assert_eq!(active.profile.env, vec![("FOO".into(), "bar".into())]);
        assert_eq!(active.profile.init_command.as_deref(), Some("echo ready"));
        assert_eq!(active.launch_template.len(), 2);
        assert_eq!(active.launch_template[0].command.as_deref(), Some("agy"));
        assert_eq!(
            active.launch_template[1].cwd.as_deref(),
            Some(Path::new("crates/app"))
        );

        let dormant = &loaded.workspaces[1];
        assert!(dormant.tabs.is_empty());
        assert_eq!(dormant.name, "dormant-ws");
        assert_eq!(dormant.launch_template.len(), 1);
        assert_eq!(dormant.launch_template[0].command.as_deref(), Some("cargo run"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_dir_path_strips_quotes_and_spaces() {
        assert_eq!(
            sanitize_dir_path(r#"  "C:\Projects\aeterm"  "#),
            PathBuf::from(r"C:\Projects\aeterm")
        );
        assert_eq!(
            sanitize_dir_path(r#"'C:\Work\demo'"#),
            PathBuf::from(r"C:\Work\demo")
        );
        assert_eq!(
            sanitize_dir_path(r#"  ""D:\nested""  "#),
            PathBuf::from(r"D:\nested")
        );
    }

    #[test]
    fn infer_workspace_name_handles_normal_and_drive_root() {
        assert_eq!(infer_workspace_name(Path::new(r"C:\Projects\aeterm")), "aeterm");
        assert_eq!(infer_workspace_name(Path::new(r"D:\")), "D");
    }

    #[test]
    fn load_snapshot_migrates_legacy_v1_split_and_heals_paths() {
        let dir = std::env::temp_dir().join(format!("aeterm-snap-v1-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("snapshot.json");
        let ws_id = WorkspaceId::new().0;
        let tab_id = TabId::new().0;
        let p1 = PaneId::new().0;
        let p2 = PaneId::new().0;

        let legacy_json = serde_json::json!({
            "version": 1,
            "active_workspace": 0,
            "workspaces": [{
                "id": ws_id,
                "name": "demo",
                "root_dir": "\"C:\\Projects\\aeterm\"",
                "active_tab": 0,
                "tabs": [{
                    "id": tab_id,
                    "title": "pwsh",
                    "root": {
                        "Split": {
                            "direction": "horizontal",
                            "ratio": 0.5,
                            "first": {
                                "Leaf": {
                                    "id": p1,
                                    "shell_id": "pwsh",
                                    "cwd": "\"C:\\Projects\\aeterm\"",
                                    "title": "left",
                                    "scrollback_tail": ["line1", SNAPSHOT_RESTORED_MARKER, "line2"]
                                }
                            },
                            "second": {
                                "Leaf": {
                                    "id": p2,
                                    "shell_id": "cmd",
                                    "cwd": "C:\\Projects\\aeterm",
                                    "title": "right",
                                    "scrollback_tail": ["cmd-line"]
                                }
                            }
                        }
                    },
                    "active_pane": p2
                }]
            }]
        });

        std::fs::write(&path, serde_json::to_vec_pretty(&legacy_json).unwrap())
            .expect("write legacy v1");
        let loaded = load_snapshot(&path).expect("load migrated snapshot");
        assert_eq!(loaded.version, 2);
        let ws = &loaded.workspaces[0];
        assert_eq!(ws.root_dir, PathBuf::from(r"C:\Projects\aeterm"));
        assert_eq!(ws.tabs.len(), 2);
        assert_eq!(ws.active_tab, 1);
        assert_eq!(ws.tabs[0].id.0, tab_id);
        assert_eq!(ws.tabs[0].title, "pwsh");
        assert_eq!(ws.tabs[0].pane.cwd, PathBuf::from(r"C:\Projects\aeterm"));
        assert_eq!(ws.tabs[0].pane.scrollback_tail, vec!["line1", "line2"]);
        assert_eq!(ws.tabs[1].title, "right");
        assert_eq!(ws.tabs[1].pane.id.0, p2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
