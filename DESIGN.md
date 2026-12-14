---
name: Airframes Installer
description: A receiver station at dusk with a working command line.
colors:
  mint: "#5df0d0"
  mint-hover: "#99ffe7"
  ink: "#032421"
  selected: "#0c282f"
  feedback: "#ffce92"
  night: "#080f20"
  command: "#050c1b"
  inset: "#0f1a31"
  edge: "#23324c"
  white: "#f5f8ff"
  soft: "#c3d0e6"
  muted: "#a0b1cc"
typography:
  display:
    fontFamily: "Space Grotesk, sans-serif"
    fontSize: "clamp(3.3rem, 5.7vw, 5rem)"
    fontWeight: 700
    lineHeight: 1.12
    letterSpacing: "-.04em"
  headline:
    fontFamily: "Space Grotesk, sans-serif"
    fontSize: "clamp(1.65rem, 2.5vw, 2.15rem)"
    fontWeight: 700
    lineHeight: 1.12
    letterSpacing: "-.035em"
  body:
    fontFamily: "DM Sans, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "DM Sans, sans-serif"
    fontSize: ".95rem"
    fontWeight: 600
    lineHeight: 1.6
  command:
    fontFamily: "SFMono-Regular, Consolas, Liberation Mono, monospace"
    fontSize: ".875rem"
    fontWeight: 400
    lineHeight: 1.65
rounded:
  control: "8px"
  command: "10px"
  signal: "12px"
  terminal: "14px"
spacing:
  gutter: "clamp(20px, 7.5vw, 130px)"
  section: "clamp(44px, 4.2vw, 68px)"
  gap: "1rem"
  column: "2rem"
components:
  copy:
    backgroundColor: "{colors.mint}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    width: "6.25rem"
  copy-hover:
    backgroundColor: "{colors.mint-hover}"
  command:
    backgroundColor: "{colors.command}"
    textColor: "{colors.white}"
    typography: "{typography.command}"
    padding: "1.2rem 1.3rem"
  mode:
    textColor: "{colors.muted}"
    typography: "{typography.label}"
  mode-selected:
    textColor: "{colors.mint}"
  signal:
    backgroundColor: "{colors.inset}"
    rounded: "{rounded.signal}"
    padding: "1.2rem .3rem"
  signal-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.mint}"
  guide:
    textColor: "{colors.white}"
    padding: "1.2rem 0"
  footer-link:
    textColor: "{colors.muted}"
---

# Design System — Airframes Installer

## Overview

**Creative North Star: "A radio operator’s pixel-art QSL postcard"**

A lit cabin, a mast and a passing jet place the receiver in the mountains at dusk. The Airframes wordmark anchors the scene.

The illustration carries the playful detail. Quiet navy surfaces keep the command easy to read and select.

**Key Characteristics**

- Pixel art for the station and signal types
- Mint controls against deep navy
- Selectable commands with a separate prompt

## Colors

Mint marks links, focus, selected tabs and the filled Copy button. Dark ink keeps the button legible. Amber flags a clipboard problem. Use white for commands and headings, soft blue for explanations and muted blue for secondary links.

## Typography

Space Grotesk sets the headings and signal names. DM Sans carries instructions and controls. Reserve monospace for commands, programs and flags.

## Layout

Center content within 1180px. Keep the terminal within 42rem and signal descriptions within 75ch. The guide switches from two columns to one at 960px. At 910px the landscape moves above the terminal. At 620px stack Copy below the command and keep the signal tabs in two rows of five.

## Elevation & Depth

Use flat surfaces without shadows. Thin borders separate sections. The darkest strip holds the command. Fade the landscape into navy behind text.

## Shapes

Use the largest radius on the terminal and tighter corners on its controls. Keep pixel icons crisp and utility icons outlined.

## Components

- **Modes** pair an icon with a label. Underline the selected mode in mint. Signal tabs use a tinted fill and border instead.
- **Copy** shows a check and “Copied” for four seconds. If the clipboard fails, select the command and explain how to copy manually.
- **Guide** uses native disclosures. Turn the chevron upward and highlight the question when open.
- **Focus** uses a 3px mint outline, inset on tabs. Respect reduced motion for color transitions and signal icon movement.

## Do's and Don'ts

- Do keep commands and signal descriptions readable without JavaScript.
- Do preserve keyboard navigation and visible focus in both tab groups.
- Don't include the decorative dollar sign in copied text.
- Don't crop the aircraft or mast out of the mobile landscape.
