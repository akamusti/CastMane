# CastMane UI Roadmap

> Status: planning only. No code in this document, nothing implemented yet.

## Goal

Make the GTK4 interface feel like a broadcast studio, the way users of
**OBS Studio** and **Streamlabs** know it: dense dark chrome, a hero
preview canvas, docked panels with tiny uppercase headers, mixer strips,
monospaced timecode and one unmistakable red record accent.

**Direction (decided 2026-12-23):** the user explicitly wants the
OBS/Streamlabs look. This is inspiration, not imitation: CastMane keeps
its own name, mark and behaviour, and borrows the *grammar* (docks,
canvas, transport, mixer), not their branding.

This roadmap replaces the "brand-new interface" note in
[RUST_MIGRATION_ROADMAP.md](RUST_MIGRATION_ROADMAP.md) as the visual
plan; the Rust migration itself is tracked there.

## Design principles

- **The canvas is the hero.** The preview is the largest thing on screen;
  settings never compete with it.
- **Dock grammar everywhere.** Every panel has the same anatomy: 11px
  uppercase header, 1px hairline, 8px inner padding, compact rows.
- **One accent.** Red means recording (and nothing else). Selection,
  focus and active nav use neutral ink, not a second colour.
- **Dense but legible.** 12–13px body, 11px hints, mono for every number
  that ticks (timecode, gain %, disk space).
- **Same behaviour, new skin.** Every control keeps its current function
  and its en/tr strings; layout changes must not change what is saved.

## Phase A — Foundations

- [ ] `DESIGN.md` with the studio palette: surface ladder
      (`#141517` window, `#1B1D20` dock, `#23262A` card, `#2C3035` control),
      hairline `#34383E`, text `#E8EAED` / `#A6ACB4` / `#6C727A`,
      REC `#D9362B`, READY `#46A97B`, PAUSED `#D9A648`.
- [ ] Spacing scale 4/8/12/16/24 and radii 4 (controls) / 6 (cards) /
      8 (canvas); type scale 11/12/13/15/20 with mono numerals.
- [ ] One stylesheet module: all GTK primitives (button, entry, dropdown,
      spin, switch, scale, scrollbar, tooltip) restyled from tokens; the
      blue GTK accent removed.
- [ ] Component inventory: `DockHeader`, `SettingRow`, `ToggleRow`,
      `MixerStrip`, `TransportButton`, `Timecode`, `StatusLed`,
      `MarkTile` — each mapped to its current widget.

**Exit criteria:** every existing control renders from the token set; no
ad-hoc colours left in page code.

## Phase B — Shell

- [ ] Window chrome: slim top bar with the CastMane mark and a page
      switcher (Studio / Capture / Audio / Region / Output / Settings);
      the tall left sidebar retires.
- [ ] Bottom status bar: backend name, free disk, current page, version.
- [ ] Pages keep their state when switching; theme and language move to
      the Settings page only.

**Exit criteria:** navigation without the sidebar, at 820x540 and
maximized, in both themes.

## Phase C — Studio canvas (the OBS moment)

- [ ] Layout: 16:9 preview canvas (letterboxed black, legible placeholder,
      thin frame) on the left; right column with a **Controls** dock and a
      **Sources** dock.
- [ ] Controls dock: mono timecode, primary REC/Stop, Pause/Resume,
      Save Replay, status LED and one-line status message.
- [ ] Sources dock: Camera / Microphone / Desktop rows with LED, label
      and toggle; camera device picker, embed toggle, size slider and
      corner buttons live in a Camera sub-dock.
- [ ] Mixer strip under the canvas: Mic and Desktop faders with gain %
      and level meters.
- [ ] Recording states (idle, countdown, recording, paused, stopping)
      reflected in transport, LED, timecode and window title.
- [ ] Camera PiP stays draggable/resizable on the canvas with the same
      persisted geometry.

**Exit criteria:** a full record → pause → resume → stop → replay-save
cycle driven only from the Studio page.

## Phase D — Settings pages

- [ ] Capture / Audio / Region / Output / Settings share one dock
      grammar: section headers, compact rows (label left, control right),
      11px hints, primary Save in the dock footer.
- [ ] Consistent validation and empty states across pages.
- [ ] No duplicated labels (e.g. "Camera" header + "Camera" row).

**Exit criteria:** a page-by-page visual comparison shows one system,
not six.

## Phase E — Themes and accessibility

- [ ] Ship the studio palette as the default dark theme; map the existing
      themes (light, ocean, midnight, forest, dracula, nord) onto the same
      tokens or explicitly defer them.
- [ ] Contrast audit (WCAG AA for body text), visible focus rings,
      keyboard navigation, reduced-motion respect.
- [ ] Every new string goes into the en/tr tables with exact key parity.

**Exit criteria:** contrast report clean; keyboard-only walkthrough of
all six pages.

## Phase F — Verification and delivery

- [ ] Headless GTK tests for layout state and page switching; smoke run
      (`--version`, `--page <name>`).
- [ ] Refresh README screenshots (EN + TR) once the design lands.
- [ ] Behaviour parity checklist against the Python UI: record, pause,
      stop, replay, countdown, recovery, tray, shortcuts, themes, i18n.
- [ ] Real Wayland portal recording run (needs a human at the share
      dialog).

**Exit criteria:** the parity checklist is fully ticked and the README
shows the new UI.

## Sequencing

Each phase is its own branch and PR (`feat/gtk-<topic>`), small and
reviewable. A → B → C first (that is where the OBS feel comes from), then
D, then E, then F.

## Open questions

1. Keep the light theme? Recommendation: keep it via tokens, but default
   to the studio dark.
2. Resizable docks (drag splits) like OBS? Recommendation: not in v1;
   fixed layout first.
3. Live level meters on the mixer: real audio levels or decorative until
   the audio pipeline exposes peaks? Recommendation: real if cheap,
   otherwise a static meter with a TODO.
4. Tray/menu parity with OBS's menu bar, or keep the current tray only?
