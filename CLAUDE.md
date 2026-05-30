# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

`zed-bundt` is the Zed editor extension that downloads and launches [`bundt`](../bundt) — a proxy LSP that gives Bun scripts full TypeScript intelligence. This repo is a thin shim: it does not implement any LSP logic. Its only job is to resolve the correct `bundt` binary, register it as the language server for TypeScript/JavaScript files in Zed, and pass through any user-configured args.

The sibling repo at `../bundt` is the source of truth for LSP behaviour, architecture, and protocol contracts.

## Build commands

```bash
# Type-check on host (fast, no WASM toolchain needed)
cargo check

# Run tests (host target — extension logic is testable without WASM)
cargo test

# Lint
cargo clippy -- -D warnings

# Full WASM build (requires wasm32-wasip1 target)
cargo build --target wasm32-wasip1 --release
```

To install the WASM target: `rustup target add wasm32-wasip1`. Zed also provides a `zed: build-extension` task that wraps the WASM build; see the Zed extension docs for the current invocation — it evolves with the SDK.

## How Zed extensions work

Zed extensions are Rust crates compiled to `wasm32-wasip1`. Zed loads the WASM binary and calls into it via the `zed_extension_api::Extension` trait. The manifest (`extension.toml`) declares the extension's id, version, and which language servers it provides.

The extension registers as the language server for TypeScript, TSX, JavaScript, and JSX. When Zed needs to start the language server, it calls `language_server_command`, which returns a binary path and args. Zed then owns the process and the stdio pipe — the extension is not involved after that point.

## Code structure

Everything lives in `src/lib.rs`. There are two entry points Zed calls:

- **`language_server_command`** — the only trait method implemented. Calls `resolve_binary` to find the `bundt` binary, then reads `lsp.bundt.binary.arguments` from `LspSettings` for any user-configured args.
- **`resolve_binary`** — not a trait method; called by `language_server_command`. Tries four sources in order (see Binary resolution below). Delegates to `download_binary` only if the first three fail.

`LspSettings::for_worktree` is called twice intentionally: once inside `resolve_binary` to check for a path override, and again in `language_server_command` to read args. The two calls are independent — splitting them avoids threading `settings` through the call chain.

`asset_name_for_platform` is a pure function with its own unit test; it encodes the cross-repo contract with `bundt`'s release pipeline.

## Binary resolution order

`resolve_binary` tries these sources in order, returning on the first success:

1. **`lsp.bundt.binary.path`** in `~/.config/zed/settings.json` or `.zed/settings.json` — explicit user override
2. **System PATH** — `worktree.which("bundt")` picks up a user-installed bundt
3. **Cached download** — `self.cached_binary_path`, validated by checking the file still exists on disk
4. **GitHub release** — `latest_github_release("sleb/bundt")` downloads the platform binary on first use

## Platform binary asset naming

The `bundt` GitHub release must include assets with these exact names (this is a cross-repo contract):

| Platform    | Asset name                         |
| ----------- | ---------------------------------- |
| macOS arm64 | `bundt-aarch64-apple-darwin`       |
| macOS x64   | `bundt-x86_64-apple-darwin`        |
| Linux x64   | `bundt-x86_64-unknown-linux-gnu`   |
| Windows x64 | `bundt-x86_64-pc-windows-msvc.exe` |

Downloaded binaries are cached in `bundt-{version}/` inside the extension's working directory. Old version directories are deleted when a newer version is downloaded. x86 (32-bit) is not supported.

## LSP conflict with vtsls

Zed's built-in TypeScript support runs **`vtsls`** by default. When `bundt-zed` is installed without additional configuration, both `vtsls` and `bundt` (which internally runs `typescript-language-server`) run simultaneously, producing duplicate and contradictory diagnostics and completions.

This is the primary unresolved design question for v0.1. See `design/v0.1.0.md` for a full analysis of the options. The short version: there is no extension API to prevent `vtsls` from starting; the user must configure `language_servers` in their Zed settings to exclude it.

## Releasing

This repo follows the same GitHub flow as `bundt`: `main` is always the latest released state; work happens on `feat/<name>` or `fix/<name>` branches; merge to `main` and tag immediately when releasing. See `../bundt/RELEASING.md` for the full branch and versioning policy.

Each `bundt-zed` release declares a minimum required `bundt` version. Before tagging, confirm that version is published and that `BUNDT_GITHUB_REPO` in `src/lib.rs` points to the correct repo.

## Release roadmap

| Release | Status  | Scope |
| ------- | ------- | ----- |
| v0.1    | Planned | Install and go — resolve and launch `bundt`, register as TS/JS LSP |
| v0.2    | Planned | Bun test runner — gutter run controls for `bun:test` imports |
| v0.3    | Planned | Debug UX — command palette commands for `bundt/virtualConfig` and `bundt/detectionInfo` |

See `../bundt/ROADMAP.md` for story-level detail.
