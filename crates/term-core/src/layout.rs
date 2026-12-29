use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    /// Side-by-side (left | right).
    Horizontal,
    /// Stacked (top / bottom).
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavDirection {
    Left,
    Right,
    Up,
    Down,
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
pub struct DividerHit {
    /// Path of child branches from root (`false` = first, `true` = second).
    pub path: Vec<bool>,
    pub direction: SplitDirection,
    pub rect: Rect,
    /// Full parent bounds used to compute ratio during drag.
    pub container: Rect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SplitNode {
    Leaf(PaneId),
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    pub fn leaf_ids(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            SplitNode::Leaf(id) => out.push(*id),
            SplitNode::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    pub fn split_pane(&mut self, target: PaneId, direction: SplitDirection, new_pane: PaneId) -> bool {
        match self {
            SplitNode::Leaf(id) if *id == target => {
                let existing = *id;
                *self = SplitNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(SplitNode::Leaf(existing)),
                    second: Box::new(SplitNode::Leaf(new_pane)),
                };
                true
            }
            SplitNode::Leaf(_) => false,
            SplitNode::Split { first, second, .. } => {
                first.split_pane(target, direction, new_pane)
                    || second.split_pane(target, direction, new_pane)
            }
        }
    }

    /// Removes `target` from the tree, collapsing its parent split.
    /// Returns `Some(replacement_focus_pane)` if `target` was removed.
    pub fn close_pane(&mut self, target: PaneId) -> Option<PaneId> {
        match self {
            SplitNode::Leaf(_) => None,
            SplitNode::Split { first, second, .. } => {
                if matches!(first.as_ref(), SplitNode::Leaf(id) if *id == target) {
                    let survivor = (*second).clone();
                    let next = survivor.leaf_ids().into_iter().next();
                    *self = *survivor;
                    return next;
                }
                if matches!(second.as_ref(), SplitNode::Leaf(id) if *id == target) {
                    let survivor = (*first).clone();
                    let next = survivor.leaf_ids().into_iter().next();
                    *self = *survivor;
                    return next;
                }
                first
                    .close_pane(target)
                    .or_else(|| second.close_pane(target))
            }
        }
    }

    pub fn set_split_ratio(&mut self, path: &[bool], ratio: f32) -> bool {
        match (self, path.split_first()) {
            (SplitNode::Split { ratio: r, .. }, None) => {
                *r = ratio.clamp(0.15, 0.85);
                true
            }
            (SplitNode::Split { first, second, .. }, Some((&go_second, rest))) => {
                if go_second {
                    second.set_split_ratio(rest, ratio)
                } else {
                    first.set_split_ratio(rest, ratio)
                }
            }
            _ => false,
        }
    }

    pub fn compute_layout(
        &self,
        bounds: Rect,
        divider_px: f32,
    ) -> (Vec<(PaneId, Rect)>, Vec<DividerHit>) {
        let mut panes = Vec::new();
        let mut dividers = Vec::new();
        let mut path = Vec::new();
        self.layout_rec(bounds, divider_px, &mut path, &mut panes, &mut dividers);
        (panes, dividers)
    }

    fn layout_rec(
        &self,
        bounds: Rect,
        divider_px: f32,
        path: &mut Vec<bool>,
        panes: &mut Vec<(PaneId, Rect)>,
        dividers: &mut Vec<DividerHit>,
    ) {
        match self {
            SplitNode::Leaf(id) => panes.push((*id, bounds)),
            SplitNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let ratio = ratio.clamp(0.15, 0.85);
                let (r1, r2, div_rect) = match direction {
                    SplitDirection::Horizontal => {
                        let gap = divider_px.min(bounds.width * 0.2);
                        let avail = (bounds.width - gap).max(0.0);
                        let w1 = (avail * ratio).round();
                        let w2 = (avail - w1).max(0.0);
                        (
                            Rect::new(bounds.x, bounds.y, w1, bounds.height),
                            Rect::new(bounds.x + w1 + gap, bounds.y, w2, bounds.height),
                            Rect::new(bounds.x + w1, bounds.y, gap.max(1.0), bounds.height),
                        )
                    }
                    SplitDirection::Vertical => {
                        let gap = divider_px.min(bounds.height * 0.2);
                        let avail = (bounds.height - gap).max(0.0);
                        let h1 = (avail * ratio).round();
                        let h2 = (avail - h1).max(0.0);
                        (
                            Rect::new(bounds.x, bounds.y, bounds.width, h1),
                            Rect::new(bounds.x, bounds.y + h1 + gap, bounds.width, h2),
                            Rect::new(bounds.x, bounds.y + h1, bounds.width, gap.max(1.0)),
                        )
                    }
                };
                dividers.push(DividerHit {
                    path: path.clone(),
                    direction: *direction,
                    rect: div_rect,
                    container: bounds,
                });
                path.push(false);
                first.layout_rec(r1, divider_px, path, panes, dividers);
                path.pop();
                path.push(true);
                second.layout_rec(r2, divider_px, path, panes, dividers);
                path.pop();
            }
        }
    }

    pub fn focus_direction(
        &self,
        bounds: Rect,
        divider_px: f32,
        current: PaneId,
        dir: NavDirection,
    ) -> Option<PaneId> {
        let (rects, _) = self.compute_layout(bounds, divider_px);
        let current_rect = rects.iter().find(|(id, _)| *id == current)?.1;
        let (cx, cy) = current_rect.center();

        rects
            .into_iter()
            .filter(|(id, r)| {
                if *id == current {
                    return false;
                }
                let (nx, ny) = r.center();
                match dir {
                    NavDirection::Left => nx < cx - 1.0,
                    NavDirection::Right => nx > cx + 1.0,
                    NavDirection::Up => ny < cy - 1.0,
                    NavDirection::Down => ny > cy + 1.0,
                }
            })
            .min_by(|(_, a), (_, b)| {
                let da = score_distance(current_rect, *a, dir);
                let db = score_distance(current_rect, *b, dir);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(id, _)| id)
    }
}

fn score_distance(from: Rect, to: Rect, dir: NavDirection) -> f32 {
    let (fx, fy) = from.center();
    let (tx, ty) = to.center();
    let dx = (tx - fx).abs();
    let dy = (ty - fy).abs();
    match dir {
        NavDirection::Left | NavDirection::Right => dx + dy * 2.0,
        NavDirection::Up | NavDirection::Down => dy + dx * 2.0,
    }
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub custom_title: Option<String>,
    pub root: SplitNode,
    pub active_pane: PaneId,
}

impl Tab {
    pub fn new(title: impl Into<String>, initial_pane: PaneId) -> Self {
        Self {
            id: TabId::new(),
            title: title.into(),
            custom_title: None,
            root: SplitNode::Leaf(initial_pane),
            active_pane: initial_pane,
        }
    }

    pub fn display_title(&self) -> &str {
        self.custom_title.as_deref().unwrap_or(&self.title)
    }

    pub fn pane_ids(&self) -> Vec<PaneId> {
        self.root.leaf_ids()
    }
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub root_dir: PathBuf,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
}

impl Workspace {
    pub fn new(name: impl Into<String>, root_dir: PathBuf, initial_tab: Tab) -> Self {
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            root_dir,
            tabs: vec![initial_tab],
            active_tab: 0,
        }
    }

    pub fn current_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn current_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    pub fn total_panes(&self) -> usize {
        self.tabs.iter().map(|t| t.pane_ids().len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_close_and_ratio_work() {
        let p1 = PaneId::new();
        let p2 = PaneId::new();
        let p3 = PaneId::new();
        let mut root = SplitNode::Leaf(p1);
        assert!(root.split_pane(p1, SplitDirection::Horizontal, p2));
        assert!(root.split_pane(p2, SplitDirection::Vertical, p3));
        assert_eq!(root.leaf_ids(), vec![p1, p2, p3]);

        let bounds = Rect::new(0.0, 0.0, 1000.0, 600.0);
        assert!(root.set_split_ratio(&[], 0.3));
        let (rects, divs) = root.compute_layout(bounds, 4.0);
        assert_eq!(rects.len(), 3);
        assert_eq!(divs.len(), 2);
        assert_eq!(
            root.focus_direction(bounds, 4.0, p1, NavDirection::Right),
            Some(p2)
        );

        let next = root.close_pane(p2);
        assert_eq!(next, Some(p3));
        assert_eq!(root.leaf_ids(), vec![p1, p3]);
    }
}
