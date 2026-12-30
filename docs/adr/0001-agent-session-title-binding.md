# Bind Agent Sessions via Lifecycle Hooks and Lock Titles to the Agent

When multiple Tabs run `agy` or `codex` in the same workspace directory, guessing session identity from working directory and timestamps risks mixing up titles across Tabs. We bind each Tab's Pane to its active Agent Session through lifecycle Hooks (`~/.gemini/config/hooks.json` and `~/.codex/hooks.json`) paired with `AETERM_PANE_ID`, and read authoritative titles from local read-only metadata files (`annotations/<id>.pbtxt` and `session_index.jsonl`) without adding SQLite or network dependencies.

When Hooks are not installed, `aeterm` degrades safely to OSC/first-prompt fallback and only attempts local metadata discovery when a single unbound active pane of that Agent CLI exists in the same working directory—never guessing across multiple same-directory Tabs.

While an Agent Session is active, the Agent Session Title unidirectionally drives the Tab's display title across the sidebar, top bar, and tab switcher, and manual renaming is disabled. Any prior shell Custom Title is preserved underneath and restored when the Agent Session exits back to the shell.
