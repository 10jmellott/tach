# GPU Bench Studio

Local-first **Tauri v2 + Rust + Vue 3** desktop benchmarking platform powered by the **`@10jmellott/ayu-radix`** tri-mode (**Light**, **Mirage**, **Dark**) design system.

Built from the **GPU Upgrade Benchmark Suite PRD** to deliver repeatable, apples-to-apples A/B validation comparing:

- **Baseline (Card A):** XFX Speedster MERC 319 AMD Radeon RX 6950 XT (16 GB GDDR6, RDNA 2)
- **Challenger (Card B):** Zotac NVIDIA GeForce RTX 4080 Super (16 GB GDDR6X, Ada Lovelace)

---

## Architecture

| Layer | Technology | Responsibility |
| --- | --- | --- |
| **Desktop Shell** | Tauri v2 (`src-tauri/`) | Native windowing, offline-safe CSP, IPC commands & event streaming |
| **Backend Core** | Rust + Tokio | Deterministic PRD §5.2 state machine, 500ms telemetry engine, 3s thermal shutoff guardrail, local-only endpoint validator |
| **Persistence** | SQLite (`rusqlite`, WAL mode) | All 7 PRD §7 tables (`hardware_profiles`, `suite_presets`, `benchmark_runs`, `llm_samples`, `comfyui_samples`, `gaming_captures`, `telemetry_samples`) + settings & pre-swap checklist |
| **Adapters** | `reqwest` / `tokio-tungstenite` / `csv` | OpenAI SSE & Ollama NDJSON streaming LLM client, ComfyUI REST/WS + 300s `/history` fallback + `/free` flush, PresentMon CSV parser & importer |
| **Frontend UI** | Vue 3 + Vite + TypeScript | 6 workbench views wrapped in `<AyuTheme>`, `<AyuDesktopLayout>`, `<AyuHeader>`, `<AyuSidebarNav>`, `<AyuStatusBar>` |
| **Design System** | `@10jmellott/ayu-radix` | Tri-mode semantic CSS tokens & accessible `Ayu*` primitives (zero raw hex colors in `.vue` or app `.css`) |

---

## `@10jmellott/ayu-radix` Packaging Note

At kickoff time, release `v4` of `10jmellott/ayu-radix` (which added `AyuDesktopLayout`, `AyuSidebarNav`, `AyuHeader`, and `AyuStatusBar`) had not published to GitHub Packages because `package.json` stayed at `2.0.1` and collided with `v3`.

To use the exact `v4` components immediately and offline without needing a `read:packages` token, this repository vendors the package built with `ayu-radix`'s own `scripts/build-design-system-pkg.mjs`:

```text
vendor/10jmellott-ayu-radix-2.0.1-v4.tgz
```

All imports use `@10jmellott/ayu-radix` directly. Once `10jmellott/ayu-radix` bumps its version and publishes to GitHub Packages:

1. Copy `.npmrc.example` to `.npmrc` and add a GitHub PAT with `read:packages` to `~/.npmrc`.
2. Replace the `file:./vendor/...` specifier in `package.json` with the published version range (e.g. `"^2.1.0"`).
3. Run `pnpm install` and remove `vendor/`.

---

## Prerequisites

- **Node.js** `22+` and **pnpm** `10+`
- **Rust** (`rustc`/`cargo`)
- **Linux (Ubuntu 24.04) build libs:**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
  ```
- **Windows 11:** WebView2 Runtime, MSVC C++ Build Tools, plus optional Administrator elevation for `LibreHardwareMonitorLib` and Intel `PresentMon` ETW capture.

---

## Commands

```bash
pnpm install        # Install frontend & vendored ayu-radix dependencies
pnpm dev            # Run frontend preview server (with dual-runtime browser simulation)
pnpm typecheck      # Run strict vue-tsc check
pnpm test           # Run Vitest unit & design-system contract tests
pnpm build          # Typecheck + production Vite bundle
pnpm tauri dev      # Launch full Tauri v2 desktop shell
pnpm tauri build    # Package native desktop binary
```

Rust backend tests & checks:

```bash
cd src-tauri
cargo test --lib    # SQLite WAL/locking, stats/CV%, URL privacy guard, thermal shutoff, mock SSE/NDJSON, PresentMon CSV, exporters
cargo check         # Verify full Tauri v2 desktop compilation
```

---

## PRD Phase Status

- **Phase 1 (Foundation, Poller & LLM Module):** Implemented — Tauri v2 + Vue 3 + Ayu Radix shell, Windows UAC elevation detector & modal, SQLite WAL schema (all 7 tables + defaults + preset locking), 500ms telemetry engine with 3s consecutive thermal shutoff guardrail (`95°C` Core / `110°C` Hotspot), local-only URL guard, OpenAI SSE + Ollama NDJSON streaming clients, 5 prompt presets + 4-model matrix UI.
- **Phase 2 (ComfyUI Generative Service Engine):** Implemented — REST/WS client (`/system_stats`, `/prompt`, `/ws`, 300s `/history` fallback, `/view` PNG storage, `/free` flush), 6 modern 16 GB presets, RDNA 2 vs Ada FP8 parity notes, and interactive accessible Image Diff Slider.
- **Phase 3 (Gaming Integration & PresentMon):** CSV parser & Mode 3 importer implemented (`MsBetweenPresents`, `MsGpuActive`, 1%/0.1% lows, p50–p99.9, hitch count, GPU Busy %, FPS/W), 4-title evaluation matrix UI. Live Windows ETW process wrapper and global hotkey hook (`Ctrl+Shift+F10`) ready to wire on Windows 11 target hardware.
- **Phase 4 (A/B Studio & Report Exporters):** Implemented — Card A vs Card B pinned comparison engine, paired throughput & efficiency charts, context-scaling view, ComfyUI diff viewer, and standalone **HTML**, **CSV**, **JSON**, and **Markdown** exporters.

---

## Local-First Privacy (PRD §9.3)

- Zero external telemetry, zero cloud accounts, zero CDN fonts.
- Rust backend enforces loopback (`127.0.0.1`, `::1`, `localhost`) and private RFC1918/ULA LAN validation on all inference endpoints.
