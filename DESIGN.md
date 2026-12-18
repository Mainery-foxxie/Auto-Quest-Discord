---
name: Auto Quest mobile
description: Touch controls and server-confirmed quest status in a compact utility screen.
colors:
  ground: "#f0f4f8"
  surface: "#ffffff"
  ink: "#192c42"
  muted: "#4c6076"
  line: "#8294a6"
  accent: "#175b93"
  accent-ink: "#ffffff"
  soft: "#e4eef7"
  success: "#176b4b"
  error: "#9b2929"
typography:
  title:
    fontFamily: '-apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
    fontSize: "1.875rem"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.025em"
  body:
    fontFamily: '-apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
    fontSize: "1rem"
    lineHeight: 1.5
  detail:
    fontSize: "0.875rem"
rounded:
  control: "0.375rem"
  surface: "0.75rem"
  state: "2rem"
spacing:
  compact: "0.5rem"
  control: "0.75rem"
  section: "1.25rem"
  group: "1.75rem"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    rounded: "{rounded.control}"
    padding: "0.625rem 1rem"
    height: "3rem minimum"
---

# Auto Quest mobile design

## Overview

The interface serves account setup and quest controls. This record describes the
implemented mobile WebView screen, not a new brand requirement or a claim of native
platform styling. The desktop terminal has no dependency on it.

## Colors

The blue accent identifies Start, selection, progress and focus. Green accompanies
running/completed text; red accompanies error text. Color always has a text cue.
The dark palette follows the device preference and is recorded in the sidecar.

## Typography

Use system type, readable form controls, sentence-case actions and tabular
progress numbers. Names and errors wrap. Labels remain visible above inputs.

## Layout

A single column has a maximum width of 48rem, with safe-area padding around the
screen. Setup changes to session controls after Start. Filters precede the quest
list. Quest actions wrap, and the page scrolls vertically down to 320 CSS pixels.

## Elevation & Depth

Setup and session areas use flat surface colors. Quest rows use separators.
There are no decorative shadows or floating overlays.

## Shapes

Controls have modest corner rounding; the state label is a pill. Tap targets
have a minimum height of 3rem. Avoid fixed text-container heights.

## Components

Start is a full-width primary button. Stop, Pause, Resume and Open Quest use
secondary buttons. The token is masked. Native checkbox/file controls retain
their semantics. Every control has a visible focus outline.

The running label changes color over 200ms when reduced motion is not requested.
Quest progress uses native progress elements with a textual value and unit.

## Do's and Don'ts

- Keep status, corrective errors and Stop visible while a session runs.
- Use text nodes for server-supplied names and rewards.
- Preserve focus when quest values refresh.
- Keep credentials out of rendered status, persistent browser storage and assets.
- Do not imply background operation or local progress means server completion.
