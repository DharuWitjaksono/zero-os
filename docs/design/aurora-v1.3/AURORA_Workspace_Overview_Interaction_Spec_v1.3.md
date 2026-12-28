# AURORA OS — Workspace Overview
## Keyboard, Touch, Multi-Monitor & Display Scaling Specification

**Section:** 14 — Desktop Experience  
**Surface:** Workspace Overview — B1 Flat Top Workspace Strip  
**Design direction:** Spatial Desk  
**Signature interaction:** Context Anchor  
**Method:** Design Anything v0.7.0 + Unslop Anything v0.11.0 (selected procedures)  
**Revision:** 1.3  
**Status:** HISTORICAL PROPOSAL — not an implementation or validation record.  
**Authority:** [`DESIGN.md`](../../../DESIGN.md) is the current AURORA v0.6 visual authority; this v1.3 document does not override it.  
**Implementation target:** Native desktop UI, implemented in Rust

---

## 0. Evidence boundary

This revision proposes keyboard, touch, multi-monitor, mixed-scaling, and display-disconnect behavior. It defines acceptance tests but does not establish implementation or runtime validation. The referenced PNG/SVG mockup assets are not present in the repository tree at the 28 December 2026 checkpoint.

**Not tested:** native keyboard event delivery, focus manager behavior, touch hardware, gesture arbitration, screen-reader output, actual display enumeration, DPI transforms, hotplug, window relocation, or native renderer clipping. All dimensions and timings below are proposed logical-pixel values until verified on target hardware.

## 1. Locked decisions carried forward

1. B1 Flat Top Workspace Strip remains the preferred composition candidate.
2. One workspace is global across all connected displays.
3. Switching workspace changes the visible workspace on all displays.
4. The Overview groups window previews by display, but does not create display-specific workspaces.
5. Context Anchor remains attached to the display that owns its trigger.
6. Drag-and-drop is optional; a keyboard and menu-based alternative must complete the same task.
7. Focus, selected workspace, active window and pointer hover are distinct states.

## 2. Keyboard interaction contract

### 2.1 Entry and focus restoration

- When Overview opens from a focused window, initial keyboard focus is placed on that window's preview.
- If opened from the workspace control, focus begins on the selected workspace item.
- If there is no active/focused window, focus begins on the selected workspace item.
- Closing Overview restores focus to the invoking control or the previously focused application window if it still exists.
- If the original target no longer exists, focus moves to the nearest surviving item in the same workspace; it must never disappear into an undefined state.

### 2.2 Navigation model

Use **roving focus** for the workspace strip and window preview grid:

| Input | Focused on workspace strip | Focused on window previews |
|---|---|---|
| Left / Right | Move focus to adjacent workspace item; do not activate | Move spatially to nearest preview left/right |
| Up / Down | No action unless the strip has a defined second row | Move spatially to nearest preview above/below |
| Home / End | Focus first / last workspace | Focus first / last preview in reading order |
| Enter / Space | Activate focused workspace | Activate focused window |
| Tab | Move to next interactive region | Move to next interactive region |
| Shift + Tab | Move to previous interactive region | Move to previous interactive region |
| Shift + F10 / Menu key | Open menu for focused workspace when supported | Open Context Anchor for focused window |
| Escape | Close topmost menu, then Overview | Close topmost menu, then Overview |

Arrow navigation moves focus only. It does not switch workspace until Enter or Space is pressed. This avoids accidental context switching during exploration.

### 2.3 Keyboard window transfer (non-drag alternative)

Use the same semantic action as pointer and touch rather than adding a competing default shortcut:

1. Focus the required window preview.
2. Press `Shift+F10` or the platform Context Menu key.
3. Navigate to **Move to Workspace** and press Enter or Right to open its destination submenu.
4. Navigate to a destination workspace; the source workspace is excluded.
5. Press Enter to commit the move.
6. Escape closes the submenu and parent menu in order; if the move has not been committed, no state changes.
7. On confirmed success, the same success announcement and Undo affordance used by pointer drag are presented.

`Space` remains the standard activation key for the focused workspace or window preview. A separate configurable Move Window shortcut may be considered later, only after the global shortcut map in Sections 02, 03 and 10 is reconciled. No default chord is assigned in this revision.

### 2.4 Menu keyboard behavior

- Menu opens with focus on the first enabled item or the previously active item, following the native menu convention selected by the implementation.
- Up / Down moves between items.
- Right opens a submenu; Left returns focus to the parent item.
- Escape closes the topmost submenu first, then its parent menu.
- On final close, focus returns to the exact trigger if available.
- Disabled items are discoverable but cannot activate.

### 2.5 Focus distinction

AURORA must visually distinguish:
- **Selected workspace:** indicates which workspace is currently shown.
- **Keyboard focus:** indicates which control will receive keyboard input.
- **Active window:** indicates which application window owns current application focus.
- **Pointer hover:** indicates the item currently under the pointer.

Do not use the same underline or surface treatment for all four states. Focus must remain visible in both light and dark appearances and in high-contrast mode.

## 3. Touch interaction contract

### 3.1 Primary actions

| Gesture | Result |
|---|---|
| Tap workspace item | Activate that workspace across all displays |
| Tap window preview | Activate the window; leave Overview according to the existing activation contract |
| Long-press window preview | Open the same Context Anchor action menu as pointer secondary-click |
| Long-press then move | Begin optional window drag after touch slop is crossed |
| Tap Move to Workspace | Move through explicit destination selection without dragging |
| Tap outside menu | Close menu without executing an action |

### 3.2 Proposed gesture thresholds

- Long-press recognition: **approximately 300 ms** after touch-down.
- Drag movement threshold after long-press: **approximately 8 logical px**, subject to the platform's native touch-slop value.
- Touch target: **at least 44 × 44 logical px** for interactive controls.
- These numbers are provisional. Prefer native platform gesture thresholds where those are available and consistent.

### 3.3 Scroll and drag arbitration

- A movement consistent with scrolling before long-press recognition cancels the long-press candidate and scrolls the relevant container.
- Once a drag is active, the source slot remains as a placeholder.
- A drag must not begin from a small nested control such as the preview's more-actions button.
- Touch drop targets use the entire workspace tab hit region, not a small label.
- Releasing outside a valid target cancels and restores the source.
- No hover-dependent behavior is permitted.

### 3.4 Touch fallback and cancellation

Every drag action has a menu-based equivalent. Users can move a window through Context Anchor → Move to Workspace → destination. Escape is not a touch requirement; a visible Cancel action must be available while a touch drag is active when the platform does not provide a consistent system cancellation gesture.

## 4. Accessibility semantics

### 4.1 Accessible naming

Proposed announcements:

- Workspace item: `Research, selected, 3 windows`.
- Window preview: `Research Notes, window preview, Research workspace, Display 1`.
- Destination: `Writing, 0 windows, drop target`.
- Successful transfer: `Reference Library moved to Writing. Research now has 2 windows. Writing now has 1 window. Undo available.`
- Failed transfer: `Could not move Reference Library to Writing. It remains in Research.`

### 4.2 Status and focus

- Success and failure use a polite status announcement; neither steals keyboard focus.
- The focused control must expose its role, name, selected/pressed state and enabled state.
- The workspace count is announced only after authoritative state confirmation.
- Reduced Motion removes spatial travel but retains an immediate, perceivable state change.
- Focus indicator cannot rely on color alone; use a shape/outline or surface boundary plus adequate contrast.

### 4.3 Screen-reader test cases

- Navigate all workspace items and confirm selected state is announced.
- Navigate window previews and confirm title, workspace and display identity are available.
- Open/close Context Anchor and confirm focus restoration.
- Perform a keyboard window move and confirm success/failure without focus theft.
- Confirm counts are not announced before commit.

## 5. Multi-monitor model

### 5.1 Global workspace semantics

A workspace spans all connected displays. For example, Research can show two windows on Display 1 and one window on Display 2. Switching from Research to Writing changes the workspace on both displays together.

### 5.2 Overview invocation display

The Overview is rendered on one display while representing all connected displays:

1. Pointer invocation: display containing the pointer at invocation time.
2. Keyboard invocation with a focused window: display containing that window.
3. Keyboard invocation with no focused window: primary display.

The Overview groups previews under display labels. Display grouping is organizational, not a new workspace level.

### 5.3 Window placement and transfer

- A window preview includes its current display identity when multiple displays are connected.
- Context Anchor may offer `Move to Display` in addition to `Move to Workspace` when at least two eligible displays exist.
- A display destination is valid only when connected and able to host the window's minimum size.
- Moving a window between displays preserves workspace ownership; it changes display placement only.
- A workspace move preserves display placement where possible. If the target workspace has no saved geometry for that display, use a safe default arrangement within that display's work area.
- Do not switch workspace or display merely because a preview is hovered.

### 5.4 Hot-unplug

If a display disconnects while windows are assigned to it:

- Move affected windows into the primary display's work area so they remain reachable.
- Preserve application/window identity and open state.
- Clamp geometry to the primary work area while respecting minimum window size where possible.
- Recompute any open Context Anchor menu; if its trigger disappears or becomes invalid, dismiss the menu safely.
- Do not automatically move windows back when the display reconnects. Reattachment is an explicit user action to avoid surprise movement.

### 5.5 Overview when displays have different sizes

- Each display group is labeled by a stable user-facing display name and a short role such as Primary or External.
- Preview thumbnails preserve the source window aspect ratio.
- Preview size is normalized to the Overview's available content area, not to the monitor's physical pixel count.
- A portrait display may form a narrower display group; its contents reflow vertically rather than being scaled into unreadable thumbnails.
- If there are too many windows to fit, the Overview scrolls within the display group; it does not shrink all previews below legibility.

## 6. Display scaling and coordinate contract

### 6.1 Per-display transforms

Each display has its own logical work area and scale transform. UI geometry such as 12 px safe inset, 8 px anchor gap and 44 px touch targets is expressed in logical units, then rendered through the owning display's transform.

### 6.2 Context Anchor ownership

- The trigger's display owns the popover's placement calculation.
- Collision checks are performed against that display's usable work area only.
- A popover must not cross onto a neighboring monitor to find more room.
- A display with negative virtual-desktop coordinates is valid; do not assume all display origins begin at `(0, 0)`.
- When scale, resolution, orientation or work area changes, remeasure the anchor and reposition the popover.

### 6.3 Mixed-DPI transition

When a window is moved from a 100% display to a 150% display:

- Keep its logical dimensions where possible, subject to minimum and maximum constraints.
- Recompute physical backing dimensions and text/raster resources for the destination scale.
- Avoid blurry bitmap scaling of interface text and vector controls.
- Preserve logical location relative to the destination work area where practical; clamp to visible bounds.
- Reflow if the destination display cannot accommodate the source logical size.

## 7. Validation matrix

| ID | Configuration / task | Expected result | Evidence | Status |
|---|---|---|---|---|
| KB-01 | Open Overview from focused window | Initial focus on matching preview | Native keyboard test | NOT TESTED |
| KB-02 | Open Overview with no focused window | Focus selected workspace | Native keyboard test | NOT TESTED |
| KB-03 | Arrow through workspace strip | Focus changes; workspace does not activate | Native keyboard test | NOT TESTED |
| KB-04 | Enter on workspace item | Workspace activates globally | Native keyboard test | NOT TESTED |
| KB-05 | Arrow through preview grid | Focus follows spatial neighbors | Native keyboard test | NOT TESTED |
| KB-06 | Shift+F10 on preview | Context Anchor opens | Native keyboard test | NOT TESTED |
| KB-07 | Escape through nested menu | Closes one layer at a time and restores focus | Native keyboard test | NOT TESTED |
| KB-08 | Keyboard move | Same transfer semantics as pointer drag | Native keyboard test | NOT TESTED |
| TC-01 | Tap workspace | Workspace switches across all displays | Touch test | NOT TESTED |
| TC-02 | Tap window preview | Window activates | Touch test | NOT TESTED |
| TC-03 | Long-press preview | Context Anchor opens | Touch test | NOT TESTED |
| TC-04 | Scroll before long-press threshold | Scroll wins; no accidental menu | Touch test | NOT TESTED |
| TC-05 | Long-press then drag | Drag begins after native touch slop | Touch test | NOT TESTED |
| TC-06 | Release outside valid target | Source restored; no state mutation | Touch test | NOT TESTED |
| TC-07 | Menu alternative | Move completes without dragging | Touch + keyboard test | NOT TESTED |
| AX-01 | Screen-reader workspace navigation | Name, selected state and count announced | Screen-reader test | NOT TESTED |
| AX-02 | Window preview navigation | Window, workspace and display announced | Screen-reader test | NOT TESTED |
| AX-03 | Success/failure feedback | Announced without focus theft | Screen-reader test | NOT TESTED |
| MM-01 | 2 displays, same workspace | Both displays show the same workspace | Runtime multi-monitor test | NOT TESTED |
| MM-02 | Move window to another display | Workspace owner unchanged | Runtime multi-monitor test | NOT TESTED |
| MM-03 | Disconnect secondary display | Windows remain reachable on primary | Hot-unplug test | NOT TESTED |
| MM-04 | Reconnect secondary display | No surprise automatic window move | Hot-plug test | NOT TESTED |
| DPI-01 | 100% + 150% mixed scaling | Each display uses its own logical transform | Runtime DPI test | NOT TESTED |
| DPI-02 | Open Context Anchor at scaled edge | Menu stays within trigger display work area | Runtime geometry test | NOT TESTED |
| DPI-03 | Negative display origin | Anchor placement remains correct | Runtime geometry test | NOT TESTED |
| DPI-04 | Portrait + landscape displays | Preview groups reflow without illegible shrink | Runtime layout test | NOT TESTED |

## 8. Proposed test configurations

| Test | Display setup | Purpose |
|---|---|---|
| DS-01 | 1366 × 768 @ 100% | Compact desktop baseline |
| DS-02 | 1920 × 1080 @ 100% | Primary design reference |
| DS-03 | 2560 × 1440 @ 150% | High-density scaling |
| DS-04 | 1920 × 1080 @ 100% + 2560 × 1440 @ 150% | Mixed DPI and global workspace |
| DS-05 | 1920 × 1080 landscape + 1080 × 1920 portrait | Orientation and reflow |
| DS-06 | Secondary display disconnect during Overview | Hot-unplug recovery |
| DS-07 | Secondary display placed left of primary (negative X origin) | Coordinate-origin correctness |

These are proposed test fixtures, not supported-hardware claims.

## 9. Unslop Anything review

### Floor
- Keyboard focus must not disappear.
- Touch must not depend on hover.
- A drag must have a non-drag alternative.
- A display disconnect must not strand windows off-screen.
- Context Anchor must not cross displays to find space.
- Focus and selected workspace must not be represented as the same state.

### Reflex
- Keep the Overview focused on workspace/window organization; do not embed Quick Settings or Notifications.
- Avoid extra floating cards around every display preview.
- Display metadata stays quiet and factual.
- Do not decorate each display with unrelated accent colors.

### Finish
- Preview aspect ratios remain consistent.
- Mixed-scale text remains sharp.
- Focus indication aligns optically with the preview boundary.
- Touch hit areas extend beyond small icons without visibly bloating the UI.

No visual score is assigned; only static vector mockups exist.

## 10. Proposed artifacts — not committed

The following names describe proposed exports only. No corresponding PNG or SVG files were present in the repository tree at the 28 December 2026 checkpoint:

- `AURORA_Keyboard_Focus_Validation.png` — keyboard focus and navigation.
- `AURORA_Touch_Interaction_Validation.png` — tap, long-press, drag, and fallback.
- `AURORA_Multi_Monitor_Workspace_Validation.png` — one workspace across two displays.
- `AURORA_Display_Scaling_Context_Anchor.png` — display-local transform and anchored placement.
- `AURORA_Keyboard_Touch_MultiMonitor_Validation_Board.png` — proposed combined overview.
- Matching `.svg` editable source files are also proposed, not committed.

## 11. Current status

**Keyboard contract:** PROPOSED; no runtime validation.  
**Touch contract:** PROPOSED; no real hardware validation.  
**Multi-monitor model:** PROPOSED; no native display hotplug/scaling validation.  
**Accessibility:** semantics and test cases defined; not screen-reader tested.  
**Visual Lock:** PENDING.  
**Rust implementation:** NOT STARTED / NOT IN SCOPE OF THIS DESIGN PASS.

Next gate: run the acceptance matrix against an actual Rust UI build and revise only from observed evidence.
