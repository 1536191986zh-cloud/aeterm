# aeterm

Native Windows 11 terminal featuring multi-workspace tab management and live CLI agent session tracking.

## Language

**Workspace**:
A project-scoped container grouping one or more Tabs under a shared root directory.
_Avoid_: Project, folder

**Tab**:
A switchable unit inside a Workspace that hosts a single Pane and displays a unified title across the sidebar, top bar, and tab switcher.
_Avoid_: Window, session

**Terminal Session**:
The lifecycle of an underlying shell process attached to a Tab's Pane.
_Avoid_: Agent Session, conversation

**Agent Session**:
An interactive conversation or thread running inside a supported Agent CLI (`agy` or `codex`) within a Terminal Session. A single Terminal Session can host multiple Agent Sessions sequentially over time via start, resume, new, or exit.
_Avoid_: Terminal Session, Tab

**Agent Session Title**:
The authoritative title owned and maintained by the active Agent CLI for an Agent Session, whether auto-generated or renamed inside the Agent CLI.
_Avoid_: Custom Title, prompt fallback

**Custom Title**:
A user-defined Tab title set manually inside `aeterm`. It applies only while the Tab is in normal shell mode and is disabled during an active Agent Session.
_Avoid_: Agent Session Title, auto title

**Scrollback**:
Output lines scrolled off the top of a Terminal Session's primary screen buffer, navigable locally via wheel, touchpad, scrollbar, or keyboard shortcuts.
_Avoid_: Command history, log buffer

**Alternate Screen**:
A separate full-screen buffer used by interactive TUI applications that has no local Scrollback; scroll input routes to the application unless bypassed with `Shift`.
_Avoid_: Scrollback, primary screen
