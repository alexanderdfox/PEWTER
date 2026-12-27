# PCP-3D Strato-Hopper: README

**PCP-3D Strato-Hopper** is a hybrid single-engine copter, pogo-stick, and 3D printer game inspired by the *PCP-3D Mk. IV "Strato-Hopper"* schematic and tri-axis Yo-Yo tilt control concept. Players bounce across a procedural sine-wave canyon, engage a turboshaft rotor to fly, stabilize pitch/roll/yaw with mechanical Yo-Yo gyros, collect filament spools, and extrude glowing vector bridge trusses.

This repository/package covers **two implementations**:
1. **HTML / WebGL Version** (`strato_hopper.html`) — Single-file browser edition using Three.js, Web Audio API synthesis, CRT scanline styling, and Gamepad API support.
2. **Rust / Raspberry Pi Version** (`strato_hopper` Cargo crate) — Native 3D wireframe vector edition using Macroquad, in-memory WAV PCM synthesis, and GLES/ALSA targets for Raspberry Pi (and desktop).

---

## Table of Contents

- [Project Architecture & Lore](#project-architecture--lore)
- [Directory Layout](#directory-layout)
- [Version 1: HTML / WebGL Edition](#version-1-html--webgl-edition)
  - [Features](#features-html)
  - [Setup & Running](#setup--running-html)
  - [Controls (Keyboard & PlayStation Gamepad)](#controls-html)
  - [Audio & Visual Pipeline](#audio--visual-pipeline-html)
  - [Known Limitations & Tuning](#known-limitations--tuning-html)
- [Version 2: Rust / Raspberry Pi Edition](#version-2-rust--raspberry-pi-edition)
  - [Features](#features-rust)
  - [System Dependencies](#system-dependencies-rust)
  - [Cargo Configuration & Source Fixes](#cargo-configuration--source-fixes-rust)
  - [Building & Running](#building--running-rust)
  - [Controls](#controls-rust)
  - [Audio & 3D Camera Notes](#audio--3d-camera-notes-rust)
- [Side-by-Side Comparison](#side-by-side-comparison)
- [Troubleshooting](#troubleshooting)

---

## Project Architecture & Lore

- **Vehicle Concept:** Vertical pogo shaft with a helical spring coil and impact tip, topped by a turboshaft cowling, collective main rotor, dual filament spools, and X/Y/Z-axis Yo-Yo gyro indicators.
- **Core Loop:**
  - **Bounce & Recover:** Impacting terrain converts downward velocity into a spring rebound and awards bounce points.
  - **Rotor Flight:** Throttling the rotor builds RPM and upward lift while draining altitude-management margin.
  - **Additive Bridge Printing:** Extruding filament while airborne or hopping lays down connected wireframe truss segments and sparks.
  - **Resource & Combo Loop:** Collecting spinning filament spools refills the filament meter, increments the multiplier, and extends flight/printing survivability.

---

## Directory Layout

```text
strato-hopper/
├── web/
│   └── strato_hopper.html          # Self-contained HTML/Three.js/Web Audio game
└── rust/
    ├── Cargo.toml                  # Macroquad crate manifest
    └── src/
        └── main.rs                   # 3D vector game, WAV synthesizer, HUD
