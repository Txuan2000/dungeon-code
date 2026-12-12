# dng-code — Liquid Glass UI Design (macOS-inspired)

## Overview

This document describes the **Liquid Glass** visual design for dng-code, inspired by macOS translucency, blur, and depth. It is implemented on GPUI (Zed) via gpui-kit in `crates/app` (`src/glass.rs` holds the palette); the window uses the Windows 11 Mica backdrop for real translucency. The egui front-end was removed.

## Design Principles

| Principle | Description |
|-----------|-------------|
| **Translucency** | Sidebar, top bar, and bottom panel use semi-transparent frosted backgrounds so content beneath is softly visible. |
| **Blur (backdrop-filter)** | Simulated via tinted overlays and subtle gradients since egui does not support GPU blur directly. |
| **Depth** | Elevated panels cast soft shadows; active elements lift with brighter tints. |
| **Rounded corners** | 8–12px corner radius on panels, buttons, inputs, and the editor gutter. |
| **Vibrant accent** | macOS blue (`#0A84FF`) for primary actions and selection. |
| **Semantic color** | Green for success, amber for warnings, red for errors — muted on dark backgrounds. |
| **Minimal chrome** | Thin 1px borders, no heavy outlines, lots of breathing room. |

## Color Palette

### Base (dark mode)

| Token | Hex | Usage |
|-------|-----|-------|
| `--bg-window` | `#1C1C1E` | Main window background |
| `--bg-sidebar` | `#2C2C2E` (85% alpha) | Sidebar translucent panel |
| `--bg-editor` | `#1C1C1E` | Editor canvas |
| `--bg-panel` | `#2C2C2E` (85% alpha) | Bottom panel |
| `--bg-button` | `#3A3A3C` | Default button fill |
| `--bg-button-hover` | `#4A4A4C` | Button hover |
| `--bg-button-active` | `#5A5A5C` | Button active/pressed |
| `--accent` | `#0A84FF` | Primary accent / selection |
| `--accent-hover` | `#2A9CFF` | Accent hover |
| `--text-primary` | `#FFFFFF` | Primary text |
| `--text-secondary` | `#8E8E93` | Secondary / muted text |
| `--text-tertiary` | `#636366` | Disabled / placeholder |
| `--border` | `#38383A` | Subtle borders |
| `--border-focus` | `#0A84FF` | Focused element border |
| `--success` | `#30D158` | Success state |
| `--warning` | `#FFD60A` | Warning state |
| `--error` | `#FF453A` | Error state |

### Alpha / translucency

- Sidebar & bottom panel: **85% opacity** over the window background.
- Top menu bar: **80% opacity**.
- Editor gutter / line numbers: **70% opacity** text on editor background.

## Component Specifications

### Window & Root

- Background: `--bg-window` (`#1C1C1E`).
- No OS chrome; custom title bar with close/minimize/maximize buttons (macOS traffic light: red/amber/green dots).
- Window corner radius: 12px.
- Drop shadow: 20px blur, spread 0, color `rgba(0,0,0,0.4)`.

### Top Menu Bar

- Height: 28px (compact).
- Fill: translucent `--bg-panel` at 80% alpha.
- Items: File / Edit / View / Help as text buttons (no fill, hover tints to `--bg-button-hover`).
- Right-aligned window controls.

### Sidebar (Explorer)

- Width: 260px (fixed, non-resizable in G10–G14).
- Fill: translucent `--bg-sidebar` at 85% alpha.
- Left border: 1px `--border`.
- Section headings ("Explorer", "Extensions"): `--text-secondary`, 12px, letter-spaced +0.5px.
- Folder rows: `--text-primary`, hover tint `--bg-button-hover`.
- File rows: `--text-secondary`, icon `📄`, hover tint `--bg-button-hover`.
- Active file: `--accent` text + left accent indicator (2px `--accent` bar).
- Refresh / Load buttons: subtle, `--bg-button`, 6px radius.

### Central Editor

- Background: `--bg-editor` (`#1C1C1E`).
- Gutter (line numbers): `--text-tertiary`, right-aligned, 40px wide.
- Selection: `--accent` at 35% alpha.
- Cursor: 2px wide, `--accent`.
- Tab bar: thin, `--border` bottom, active tab text `--text-primary`, inactive `--text-secondary`.
- Empty state: centered, `--text-secondary`, "No file open".

### Bottom Panel

- Height: auto, min 120px.
- Fill: translucent `--bg-panel` at 85% alpha.
- Top border: 1px `--border`.
- Tab pills (Search / Settings / Terminal): `--bg-button`, 8px radius, active tab tinted `--accent` at 15% alpha.
- Inputs: `--bg-button` fill, `--border` border, `--text-primary` text, 6px radius, focus border `--border-focus`.

### Status Bar

- Height: 22px.
- Fill: `--bg-panel` (`#2C2C2E`).
- Separators: thin `--border` vertical lines between items.
- Items: mode / language / encoding / line-col, `--text-secondary`, 11px monospace.

### Buttons & Inputs

- Default button: `--bg-button`, `--text-primary`, 6px radius, padding 8px × 16px.
- Primary button: `--accent` fill, white text, 6px radius.
- Hover: lighten fill by 15%.
- Active/pressed: darken fill by 10%.
- Text input: `--bg-button` fill, `--border` border, 6px radius, focus shows `--border-focus` (1px).
- Selectable rows: transparent default, `--bg-button-hover` on hover, `--accent` at 10% alpha when selected.

### Scrollbars

- Width: 10px.
- Thumb: `--bg-button-hover`, 6px radius.
- Track: transparent or `--bg-window` at 30% alpha.

## Animation & Motion

- Panel slide-in/out: 180ms ease-out.
- Button press scale: 98% on active.
- Hover tint transition: 120ms.
- Tab switch cross-fade: 150ms.

## Implementation Notes for egui (historical, egui front-end removed)

- egui does not support true backdrop blur; simulate translucency with `egui::Color32::from_rgba_premultiplied(r, g, b, a)` on panel fills.
- Use `ui.visuals_mut().panel_fill` and `widgets.*` overrides to inject the palette above.
- Rounded corners via `style.visuals.widgets.*.rounding = egui::Rounding::same(6.0)`.
- Custom title bar requires `ViewportBuilder` decorations off and manual drag handling.

## Future (post-G14)

- Real macOS-style traffic-light window controls.
- Acrylic/mica backdrop via platform-specific blur (Windows Win32 `SetWindowCompositionAttribute`, macOS `NSVisualEffectView`).
- Dynamic theme switching (light / dark / system).
- Custom fonts (SF Pro / San Francisco equivalents).
