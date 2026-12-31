use aeterm_core::{
    normalize_dir_key, poll_hook_events, save_snapshot, watch_hook_events_dir, AgentMetadataStore,
    AgyHookEvent, HookEventsWatcher, PaneId, WorkspaceSnapshot,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, SystemTime};
use tracing::warn;

const METADATA_POLL_INTERVAL: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPaneSyncEntry {
    pub pane_id: PaneId,
    pub agent_id: String,
    pub session_id: Option<String>,
    pub cwd: PathBuf,
    pub started_at: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMetadataUpdate {
    pub pane_id: PaneId,
    pub discovered_session_id: Option<String>,
    pub session_title: Option<String>,
}

enum BgMsg {
    SyncPanes(Vec<AgentPaneSyncEntry>),
    HookDirChanged,
}

pub struct AgentBgWorker {
    tx: Sender<BgMsg>,
    _watcher: Option<HookEventsWatcher>,
}

impl AgentBgWorker {
    pub fn spawn(
        hook_events_dir: PathBuf,
        on_hook_events: impl Fn(Vec<AgyHookEvent>) + Send + 'static,
        on_metadata_updates: impl Fn(Vec<AgentMetadataUpdate>) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<BgMsg>();

        // Best-effort OS watcher for instant hook delivery with zero idle polling.
        let notify_tx = tx.clone();
        let watcher = watch_hook_events_dir(&hook_events_dir, move || {
            let _ = notify_tx.send(BgMsg::HookDirChanged);
        });

        let has_watcher = watcher.is_some();
        thread::Builder::new()
            .name("aeterm-agent-bg".into())
            .spawn(move || {
                let mut store = AgentMetadataStore::new();
                let mut active: Vec<AgentPaneSyncEntry> = Vec::new();
                let mut last_sent: HashMap<PaneId, (Option<String>, Option<String>)> =
                    HashMap::new();

                // Drain any hook events queued before startup.
                let initial = poll_hook_events(&hook_events_dir);
                if !initial.is_empty() {
                    on_hook_events(initial);
                }

                loop {
                    let recv_result = if active.is_empty() {
                        if has_watcher {
                            match rx.recv() {
                                Ok(m) => Ok(m),
                                Err(_) => break,
                            }
                        } else {
                            // Rare fallback if OS file watcher could not initialize.
                            match rx.recv_timeout(Duration::from_secs(2)) {
                                Ok(m) => Ok(m),
                                Err(RecvTimeoutError::Timeout) => Err(RecvTimeoutError::Timeout),
                                Err(RecvTimeoutError::Disconnected) => break,
                            }
                        }
                    } else {
                        match rx.recv_timeout(METADATA_POLL_INTERVAL) {
                            Ok(m) => Ok(m),
                            Err(RecvTimeoutError::Timeout) => Err(RecvTimeoutError::Timeout),
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    };

                    let mut need_hook_poll = !has_watcher;
                    let mut need_meta_poll = false;

                    match recv_result {
                        Ok(BgMsg::SyncPanes(entries)) => {
                            active = entries;
                            let live_ids: HashSet<PaneId> =
                                active.iter().map(|e| e.pane_id).collect();
                            last_sent.retain(|pid, _| live_ids.contains(pid));
                            need_meta_poll = !active.is_empty();
                        }
                        Ok(BgMsg::HookDirChanged) => {
                            need_hook_poll = true;
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            need_meta_poll = !active.is_empty();
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }

                    // Coalesce bursty messages sitting in the queue before running I/O.
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            BgMsg::SyncPanes(entries) => {
                                active = entries;
                                let live_ids: HashSet<PaneId> =
                                    active.iter().map(|e| e.pane_id).collect();
                                last_sent.retain(|pid, _| live_ids.contains(pid));
                                need_meta_poll = !active.is_empty();
                            }
                            BgMsg::HookDirChanged => {
                                need_hook_poll = true;
                            }
                        }
                    }

                    if need_hook_poll {
                        let events = poll_hook_events(&hook_events_dir);
                        if !events.is_empty() {
                            on_hook_events(events);
                        }
                    }

                    if need_meta_poll && !active.is_empty() {
                        let updates =
                            collect_metadata_updates(&mut store, &active, &mut last_sent);
                        if !updates.is_empty() {
                            on_metadata_updates(updates);
                        }
                    }
                }
            })
            .ok();

        Self {
            tx,
            _watcher: watcher,
        }
    }

    pub fn sync_panes(&self, entries: Vec<AgentPaneSyncEntry>) {
        let _ = self.tx.send(BgMsg::SyncPanes(entries));
    }
}

fn collect_metadata_updates(
    store: &mut AgentMetadataStore,
    active: &[AgentPaneSyncEntry],
    last_sent: &mut HashMap<PaneId, (Option<String>, Option<String>)>,
) -> Vec<AgentMetadataUpdate> {
    let mut unbound_groups: HashMap<(String, String), Vec<&AgentPaneSyncEntry>> = HashMap::new();
    let mut claimed_by_agent: HashMap<String, HashSet<String>> = HashMap::new();

    for entry in active {
        if let Some(ref sid) = entry.session_id {
            claimed_by_agent
                .entry(entry.agent_id.clone())
                .or_default()
                .insert(sid.clone());
        } else if entry.started_at.is_some() {
            let key = (
                entry.agent_id.clone(),
                normalize_dir_key(&entry.cwd.to_string_lossy()),
            );
            unbound_groups.entry(key).or_default().push(entry);
        }
    }

    let mut discovered_map: HashMap<PaneId, String> = HashMap::new();
    for ((agent_id, _cwd_key), group) in unbound_groups {
        // Never guess across multiple unbound active panes in the same directory.
        if group.len() != 1 {
            continue;
        }
        let entry = group[0];
        let Some(started_at) = entry.started_at else {
            continue;
        };
        let claimed_refs: HashSet<&str> = claimed_by_agent
            .get(&agent_id)
            .map(|s| s.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let discovered = match agent_id.as_str() {
            "agy" => store.discover_agy_session_for_cwd(&entry.cwd, started_at, &claimed_refs),
            "codex" => store.discover_codex_session_for_cwd(&entry.cwd, started_at, &claimed_refs),
            _ => None,
        };
        if let Some(sid) = discovered {
            discovered_map.insert(entry.pane_id, sid);
        }
    }

    let mut updates = Vec::new();
    for entry in active {
        let discovered_session_id = discovered_map.get(&entry.pane_id).cloned();
        let effective_sid = entry
            .session_id
            .as_deref()
            .or(discovered_session_id.as_deref());
        let session_title =
            effective_sid.and_then(|sid| store.resolve_session_title(&entry.agent_id, sid));

        let next_state = (discovered_session_id.clone(), session_title.clone());
        let changed = last_sent
            .get(&entry.pane_id)
            .is_none_or(|prev| *prev != next_state);
        if changed && (discovered_session_id.is_some() || session_title.is_some()) {
            last_sent.insert(entry.pane_id, next_state);
            updates.push(AgentMetadataUpdate {
                pane_id: entry.pane_id,
                discovered_session_id,
                session_title,
            });
        }
    }

    updates
}

pub struct SnapshotWriter {
    tx: Sender<WorkspaceSnapshot>,
}

impl SnapshotWriter {
    pub fn spawn(snapshot_path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<WorkspaceSnapshot>();
        thread::Builder::new()
            .name("aeterm-snapshot-writer".into())
            .spawn(move || {
                while let Ok(mut latest) = rx.recv() {
                    // Coalesce bursty snapshot writes down to the newest state.
                    while let Ok(newer) = rx.try_recv() {
                        latest = newer;
                    }
                    if let Err(err) = save_snapshot(&snapshot_path, &latest) {
                        warn!(%err, "Failed to save workspace snapshot in background");
                    }
                }
            })
            .ok();
        Self { tx }
    }

    pub fn write_async(&self, snapshot: WorkspaceSnapshot) {
        let _ = self.tx.send(snapshot);
    }
}
