# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.11] - 2026-12-30

### Changed
- Updated niri-ipc to 26.12.0 for niri 26.12

### Fixed
- Scrolling the niri view no longer makes the taskbar jump back to the focused button on niri 26.12, which now also sends layout events when only the on-screen positions of windows change

## [0.4.10] - 2026-12-19

### Fixed
- Clicking a window button no longer stalls for a few hundred milliseconds before niri focuses the window (and again before Waybar redraws): the modifier-key check now keeps keyboard input devices open instead of opening and closing every `/dev/input/event*` node on each click, and is done once per click instead of twice (#20)

## [0.4.9] - 2026-12-08

### Fixed
- The journal no longer fills with `gtk_range_get_adjustment` / `g_object_ref_sink` assertion failures after Waybar tears down a bar (e.g. on reload or output changes): the module's event loop now stops when its widgets are destroyed, and pending scroll callbacks skip the destroyed widget (#19)
- Event forwarders and niri stream threads for a torn-down bar now shut down instead of running on and logging an error for every event
- A notification no longer marks every window of the same app as urgent (e.g. all kitty windows) when the sending window is focused or on another workspace: the window the notification's PID resolves to is now matched, also with `only_current_workspace` enabled

## [0.4.8] - 2026-11-12

### Fixed
- Waybar no longer crashes at startup when the audio indicator is enabled on more than one output: all panels now share one PulseAudio connection (#18)
- The taskbar no longer lags behind niri by seconds to half a minute when niri sends events that niri-ipc 26.4.0 doesn't know, such as `TouchpadToggled` from current niri-git: these events are now skipped instead of ending the event stream (#17)
- The niri reconnect delay now starts over at 1 second after a connection that stayed up, instead of staying at 30 seconds for the rest of the session

## [0.4.7] - 2026-11-03

### Added
- `fill_available_width` option: the taskbar is sized to its buttons up to `max_taskbar_width` and shrinks (scrolling) when other modules in the bar need the space, instead of always taking a fixed `max_taskbar_width`
- `title_fade` option: truncated titles fade out on the right or left edge instead of ending in an ellipsis, with `title_fade_width` to set the fade length

## [0.4.6] - 2026-09-27

### Fixed
- Pointer cursor now shows only over window buttons and scroll arrows instead of the whole module area, and no longer sticks until a click. Setting Waybar's `cursor` option on the module restores Waybar's own cursor handling

## [0.4.5] - 2026-09-27

### Fixed
- Browser-style drag: buttons no longer become undraggable or need a second click after a drag ends outside the button
- Browser-style drag: each drag now starts from a clean slot offset instead of the previous drag's
- Browser-style drag: a lost pointer grab now cancels the drag cleanly instead of leaving a stuck ghost
- Browser-style drag: unfocused buttons can be dragged when `left_click_focus_on_press` is enabled
- Window updates from niri no longer reorder buttons in the middle of a drag

## [0.4.4] - 2026-09-24

### Added
- Window buttons now get the `.urgent` class when niri marks a window urgent (e.g. `set-window-urgent`, or `on-xdg-activate` window rules)

### Changed
- Internal: replace deprecated glib `MainContext::channel` with `async-channel` for compositor event streams

## [0.4.3] - 2026-06-07

### Added
- Per-workspace app rules: an optional `workspace` matcher (by index or name) scopes an app rule's class and click-action overrides to a single workspace
- Proportional button sizing: `proportional_button_width` sizes each button to its window's on-screen width in the niri layout, with `proportional_icon_size` to scale icons along with it
- `toggle-title` click action to show or hide an individual button's title
- `toggle_title_rules` to automatically collapse titles for windows matching app/title patterns

### Fixed
- Audio indicator now stays on the window playing audio instead of following focus
- Audio indicator now appears for X11 apps and native PipeWire clients
- Audio indicator no longer shows on every window of the same app
- Floating window buttons no longer jump to follow focus

## [0.4.2] - 2026-04-26

### Fixed
- Compatibility with niri 26.04: update niri-ipc to 26.4.0 to handle new cast-related IPC events

## [0.4.1] - 2026-04-16

### Fixed
- Event stream freeze caused by async_channel back-pressure under rapid window events
- Browser drag ghost image snapping cursor to button center

### Changed
- Internal refactor: reduced boilerplate, removed `async-stream` dependency, simplified internals

## [0.4.0] - 2026-03-17

### Added
- Browser-style drag reorder: grabbed button follows the cursor while neighboring buttons reposition around it
- `drag_style` setting to choose between `"browser"` (new default) and `"classic"` (original GTK drag-and-drop)
- Audio indicator with click-to-mute for windows playing audio
- `audio_indicator` configuration block (`enabled`, `playing_icon`, `muted_icon`, `clickable`)

### Fixed
- Click actions no longer fire after completing a drag reorder
- Drag reorder no longer flickers when hovering near button boundaries
- Audio reconnection after PulseAudio/PipeWire restart

### Changed
- Smoother drag reorder rendering (no layout recalculation during drag)

## [0.3.5] - 2026-02-20

### Added
- Configurable `button_alignment` option (left, center, right)
- `left_click_focus_on_press` option

### Changed
- Middle and right click actions now fire on press instead of release

## [0.3.2] - 2026-01-07

### Fixed
- Scroll overflow now works with smooth scrolling (touchpads, modern mice)
- Mouse wheel on buttons scrolls taskbar when `scroll_up`/`scroll_down` are `"none"`
- Container no longer expands beyond `max_taskbar_width`

### Changed
- Drag-and-drop repositioning uses `MoveColumnToIndex` for efficiency (single IPC call instead of multiple move commands)

## [0.3.1] - 2025-12-29

### Added
- Custom shell commands in click actions (not just menus)
  - Use `{ "command": "script.sh {window_id}" }` format for any click action
  - Backwards compatible: existing string format still works
- 8 new multi-select batch actions:
  - `move-to-monitor-left` / `move-to-monitor-right` / `move-to-monitor-up` / `move-to-monitor-down`
  - `maximize-columns`
  - `center-columns`
  - `consume-into-column`
  - `toggle-tabbed-display`

## [0.3.0] - 2025-12-29

### Added
- Multi-select windows with modifier key (Ctrl by default)
  - Configurable modifier via `multi_select_modifier` (ctrl, shift, alt, super)
  - Customizable multi-select context menu via `multi_select_menu`
  - Batch actions: close-windows, move-to-workspace-up/down, toggle-floating, fullscreen-windows
  - Custom scripts support with `{window_ids}` placeholder
- Separate click actions for focused vs unfocused windows:
  - `right_click_focused` / `right_click_unfocused`
  - `middle_click_focused` / `middle_click_unfocused`
- Scroll wheel actions (`scroll_up` / `scroll_down`)
- Custom shell commands in context menu items via `command` field
- 10 new window movement actions:
  - `move-column-left` / `move-column-right`
  - `move-column-to-first` / `move-column-to-last`
  - `move-window-up` / `move-window-down`
  - `move-window-up-or-to-workspace-up` / `move-window-down-or-to-workspace-down`
  - `move-column-left-or-to-monitor-left` / `move-column-right-or-to-monitor-right`

### Changed
- Modifier key detection no longer requires `input` group membership
- Selection clears automatically when window focus changes
- Click action config fields renamed for clarity (e.g., `right_click` split into `right_click_focused`/`right_click_unfocused`)

### Fixed
- Modifier key detection on Wayland layer-shell surfaces

## [0.2.0] - 2025-12-02

### Added
- Scrollable taskbar with arrow navigation when buttons exceed `max_taskbar_width`
- Configurable scroll arrow glyphs (`scroll_arrow_left` and `scroll_arrow_right`)
- Per-output max taskbar width configuration via `max_taskbar_width_per_output`
- Per-output dimension configuration via `dimensions_per_output` for fine-grained control of button sizes per monitor
- 14 new IPC window management actions:
  - `center-column` - Center the focused column on the screen
  - `center-window` - Center the window on the screen
  - `center-visible-columns` - Center all fully visible columns on the screen
  - `expand-column-to-available-width` - Expand column to fill available width
  - `consume-window-into-column` - Stack window into the adjacent column
  - `expel-window-from-column` - Unstack window from its column
  - `reset-window-height` - Reset window height to default
  - `switch-preset-column-width` - Cycle through preset column widths
  - `switch-preset-window-height` - Cycle through preset window heights
  - `move-window-to-workspace-down` - Move window to workspace below
  - `move-window-to-workspace-up` - Move window to workspace above
  - `move-window-to-monitor-left` - Move window to monitor on the left
  - `move-window-to-monitor-right` - Move window to monitor on the right
  - `toggle-column-tabbed-display` - Toggle tabbed display mode for column

### Changed
- Renamed all click actions to match niri IPC naming conventions for consistency
- Existing actions remain functional but now use standard niri terminology

### Fixed
- Workspace activation is now output-aware for proper multi-monitor support
- Per-output max taskbar width now applies correctly to each monitor
- Arrow visibility updates are deferred to prevent layout corruption
- Multi-monitor setups now properly show active workspace windows simultaneously
- Focus is restored after drag-and-drop to keep viewport at source position

## [0.1.0] - 2024-11-30

Initial release.

### Features
- Window buttons with application icons and optional title text
- Fully configurable click actions (left, right, middle, double-click)
- Configurable context menu
- Per-application click behavior and styling via regex title matching
- Advanced window filtering (by app, title, workspace)
- Drag and drop window reordering
- Dynamic button sizing with taskbar width limits
- Multi-monitor support
- Notification integration with urgency hints
- Custom CSS classes via pattern matching
- Shows active window in Niri overview
