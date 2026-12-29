use crate::layout::{PaneId, SplitDirection, SplitNode, TabId, WorkspaceId};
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
pub enum SplitNodeSnapshot {
    Leaf(PaneSnapshot),
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<SplitNodeSnapshot>,
        second: Box<SplitNodeSnapshot>,
    },
}

impl SplitNodeSnapshot {
    pub fn from_tree<F>(node: &SplitNode, pane_info: &F) -> Self
    where
        F: Fn(PaneId) -> PaneSnapshot,
    {
        match node {
            SplitNode::Leaf(id) => SplitNodeSnapshot::Leaf(pane_info(*id)),
            SplitNode::Split {
                direction,
                ratio,
                first,
                second,
            } => SplitNodeSnapshot::Split {
                direction: *direction,
                ratio: *ratio,
                first: Box::new(Self::from_tree(first, pane_info)),
                second: Box::new(Self::from_tree(second, pane_info)),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub id: TabId,
    pub title: String,
    pub root: SplitNodeSnapshot,
    pub active_pane: PaneId,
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
    pub tabs: Vec<TabSnapshot>,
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

pub fn load_snapshot(path: &Path) -> Option<WorkspaceSnapshot> {
    let raw = std::fs::read(path).ok()?;
    let snap: WorkspaceSnapshot = serde_json::from_slice(&raw).ok()?;
    if snap.workspaces.is_empty() {
        return None;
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
            version: 1,
            active_workspace: 0,
            workspaces: vec![SingleWorkspaceSnapshot {
                id: WorkspaceId::new(),
                name: "aeterm".into(),
                root_dir: PathBuf::from(r"D:\zh_project\aeterm"),
                active_tab: 0,
                tabs: vec![TabSnapshot {
                    id: TabId::new(),
                    title: "pwsh".into(),
                    root: SplitNodeSnapshot::Leaf(PaneSnapshot {
                        id: pane_id,
                        shell_id: "pwsh".into(),
                        cwd: PathBuf::from(r"D:\zh_project\aeterm"),
                        title: "pwsh".into(),
                        scrollback_tail: vec!["hello".into()],
                    }),
                    active_pane: pane_id,
                }],
            }],
        };

        save_snapshot(&path, &snap).expect("save snapshot");
        let loaded = load_snapshot(&path).expect("load snapshot");
        assert_eq!(loaded.workspaces.len(), 1);
        assert_eq!(loaded.workspaces[0].name, "aeterm");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
