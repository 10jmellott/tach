# Tach

**Tach** (short for *Tachometer*) is a local-first **Tauri v2 + Rust + Vue 3** desktop GPU benchmarking and hardware telemetry instrument powered by the **`@10jmellott/ayu-radix`** tri-mode (**Light**, **Mirage**, **Dark**) design system.

Designed around running repeatable benchmarks and measuring the performance, efficiency, and thermal stability of the **active card and platform**, with an embedded catalog of GPUs, CPUs, chipsets, and memory kits plus optional side-by-side profile comparison.

---

## Architecture

| Layer | Technology | Responsibility |
| --- | --- | --- |
| **Desktop Shell** | Tauri v2 (`src-tauri/`) | Native windowing, offline-safe CSP, IPC commands & event streaming |
| **Backend Core** | Rust + Tokio | Deterministic state machine, 500ms telemetry engine, 3s thermal shutoff guardrail, local-only endpoint validator |
| **Persistence** | SQLite (`rusqlite`, WAL mode) | Hardware profiles, embedded catalog tables, suite presets, benchmark runs, LLM/ComfyUI/gaming samples, telemetry & settings |
| **Catalog** | `shared/hardware-catalog.json` | Single-source-of-truth catalog (74 GPUs, 49 CPUs, 28 chipsets, 34 memory kits, platform presets) |
| **Adapters** | `reqwest` / `tokio-tungstenite` / `csv` | OpenAI SSE & Ollama NDJSON streaming LLM client, ComfyUI REST/WS + 300s `/history` fallback + `/free` flush, PresentMon CSV parser & importer |
| **Frontend UI** | Vue 3 + Vite + TypeScript | 7 views (**Overview**, **Run**, **Suites**, **Results**, **Hardware**, **Compare**, **Settings**) wrapped in `<AyuTheme>` and `<AyuDesktopLayout>` |
| **Design System** | `@10jmellott/ayu-radix` | Tri-mode semantic CSS tokens & accessible `Ayu*` primitives (zero raw hex colors in `src/`) |

---

## `@10jmellott/ayu-radix` Packaging Note

At kickoff time, release `v4` of `10jmellott/ayu-radix` (which added `AyuDesktopLayout`, `AyuSidebarNav`, `AyuHeader`, and `AyuStatusBar`) had not published to GitHub Packages because `package.json` stayed at `2.0.1` and collided with `v3`.

To use the exact `v4` components offline without needing a `read:packages` token, this repository vendors the package built with `ayu-radix`'s own `scripts/build-design-system-pkg.mjs`:

```text
vendor/10jmellott-ayu-radix-2.0.1-v4.tgz
```

All imports use `@10jmellott/ayu-radix` directly. Once `10jmellott/ayu-radix` publishes a bumped version to GitHub Packages:

1. Copy `.npmrc.example` to `.npmrc` and add a GitHub PAT with `read:packages` to `~/.npmrc`.
2. Replace the `file:./vendor/...` specifier in `package.json` with the published version range.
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
cargo test --lib    # SQLite WAL/locking, catalog seeding, migrations, stats/CV%, URL guard, thermal shutoff, exporters
cargo check         # Verify full Tauri v2 desktop compilation
```

---

## Automated Releases

Pushing a commit to `main` that increments `"version"` in `package.json` (strict SemVer 2.0.0) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. **Detect version upgrade**: Compares `package.json` against the previous commit using SemVer precedence and skips if unchanged, downgraded, or the `v<version>` tag already exists.
2. **Create tag & draft release**: Creates annotated tag `v<version>` on the target commit and opens a draft GitHub Release with generated release notes (marking SemVer prereleases such as `0.2.0-beta.1` automatically).
3. **Build installers**: Uses `tauri-apps/tauri-action@v1` to build and attach installers for:
   - **Windows x64** (`windows-latest`; ships NSIS `.exe` + WiX `.msi` for stable releases, and NSIS `.exe` for SemVer prereleases since WiX requires numeric-only versions)
   - **Linux x64** (`ubuntu-22.04`)
   - **macOS Apple Silicon** (`aarch64-apple-darwin`)
   - **macOS Intel** (`x86_64-apple-darwin`)
4. **Publish release**: Publishes the draft only after all four platform builds succeed.

To verify cross-platform installer bundling without tagging or publishing a release, run the **Release** workflow manually (`workflow_dispatch`) with `mode: dry-run` (works on any branch); installers are uploaded as workflow artifacts instead. Manual `mode: release` dispatches are restricted to `main`.

---

## Local-First Privacy

- Zero external telemetry, zero cloud accounts, zero CDN fonts.
- Rust backend enforces loopback (`127.0.0.1`, `::1`, `localhost`) and private RFC1918/ULA LAN validation on all inference endpoints.

