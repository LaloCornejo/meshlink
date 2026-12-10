# meshlink design

## World: the observatory

The Mac app is a quiet instrument table under a night sky. Screens are obsidian
plates, not cards. A link between two screens is a hairline of ion light. The
space around them is calm, dark, and mostly empty. The pairing particle cloud
is the origin of the world, not a wallpaper on every screen.

Mode: **Operate**. Precision and restraint outrank expression. One memorable
moment: an edge docks and the bridge lights.

## Palette

| Token | Value | Use |
|---|---|---|
| ink | `#06080C` | window ground |
| panel | `#0A0E14` | side panels |
| plate | `#0D131B` → `#090D12` | screen gradients |
| hairline | white 8% | dividers, plate strokes |
| text | `#E9EEF1` | primary |
| muted | `#8B99A4` | secondary |
| faint | `#55626C` | micro labels |
| ion | `#5FE3CE` | selection, live link |
| amber | `#E8B25C` | lease holder, warning |
| coral | `#F0716B` | failure only |

One accent in view at a time. Purple gradients, gradient text, and colored
side borders are banned. Amber appears only when a lease exists.

## Type

- **Display**: New York (`.serif`) for the wordmark, screen names, and section
  titles. Semibold. Negative tracking, no more than `-0.02em`.
- **Interface**: SF Pro for controls and prose.
- **Measurement**: SF Mono only for resolutions, fingerprints, and addresses.

Micro labels are 9 pt, semibold, uppercase, `1.4` tracking, faint. One per
section, never stacked with a heading.

## Composition

- 238 pt sidebar, fluid canvas, 264 pt inspector. Hairline separators only.
- 60 pt header with the orbital mark. Traffic lights keep their space.
- Canvas: world origin fixed, plates float in a mostly empty field.
- Plates: 10 pt radius, 1 px stroke, a single lit top edge, one soft shadow.
  Name and resolution only. No icons in boxes, no badges, no stats.
- Bridges: 1 px ion line on the shared segment, a 3 pt node, one `LINK` micro
  label. No arrows until direction is real.
- Inspector: micro label, value, hairline, next micro label. No cards.
- Empty canvas: one quiet sentence, no illustration.

## Motion

- One authored entrance: plates settle in with an 8 pt rise, staggered 40 ms.
- Ambient star field: 36 stars, 0.2 px/s drift, opacity ≤ 0.22, 20 fps.
  Static under Reduce Motion.
- Dragging: plate lifts 1.5%, shadow deepens. A candidate dock draws a dashed
  ion guide. On release, the plate settles with a spring.
- No looping glow, no pulsing rings, no fake traffic along bridges.
- Respect Reduce Motion everywhere.

## Copy

Direct, physical language: dock, bridge, edge, carry. Name the action, not the
concept. No exclamation marks. No "seamless", "effortless", "magic".

## Bans

- Glass panels as decoration, nested cards, badge rows.
- More than one accent per region.
- Fake latency, fake sessions, placeholder devices presented as paired.
- Fill every empty pixel. The canvas earns its calm by staying empty.
