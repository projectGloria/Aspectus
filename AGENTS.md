# AGENTS.md — Aspectus

Aspectus is a native YouTube desktop client for Windows 10/11 x64, built with Rust, GPUI, and libmpv.

## Commands

- Run locally with `cargo run --locked`.
- Build the release executable with `cargo build --release --locked`.
- Run the CI test suite with `cargo test --release --locked`. For a single test, use `cargo test --release --locked links::tests::scheme_links -- --exact`.
- Package the installer and portable ZIP by running `.github/workflows/windows.yml` with `package` enabled.

## Architecture

- `src/main.rs` starts GPUI and restores the window. `src/ui/app.rs` owns navigation, shortcuts, and the application shell.
- `src/api/` handles YouTube requests, authentication, and stream resolution. `src/downloads.rs` manages download jobs.
- `src/player/controller.rs` coordinates playback, `src/player/mpv.rs` binds libmpv at runtime, and `src/player/view.rs` renders the video surface and controls.
- `src/store.rs` persists settings in JSON and subscriptions, history, playlists, and caches in SQLite.

## Personal Rules (Brain)
- **Commit Format:** Write one plain sentence stating what changed and why; do not use `feat:`/`fix:`/`chore:` conventional-commit prefixes.
- **Commit & Push Policy:** Never run `git commit`, `git tag`, or `git push` unless explicitly asked; never force-push to `main`. When the user says "commit and push", verify the build and tests pass, commit on `main`, and push to `origin main`. Pushing never releases anything.
- **Releases:** Only through `/gloria-github-release` (`brain release`); never create release tags or releases by hand.
- **Path Privacy:** Always use `C:\Users\you` in documentation, comments, and examples—never hardcode the local machine's real username.
- **Release Workflow:** `.github/workflows/release.yml` is a copy of `GloriaSetup/templates/release.yml`; edit only its `build` job (see `.brain/github-actions.md`).
- **Git Branching:** Never create new branches or git worktrees. Always work directly on `main` until explicitly told otherwise.
- **Versioning:** Never bump versions during normal work. The user picks the version at release time and `/gloria-github-release` sets it in every version file at once; keep version files in sync with each other otherwise.

## Playbooks (Read Before Task)
- **Building & Packaging:** Read `.brain/building-the-project.md` before packaging, compiling release binaries, or building an installer.
- **GitHub Actions & Releases:** Read `.brain/github-actions.md` before creating/modifying `.github/workflows/*.yml`, setting up release automation, or debugging a failed release.

## Repo Guardrails & Gotchas

- **Playback and packaging.** Build and unit tests can run without libmpv. For packages, the Windows workflow verifies the pinned libmpv archive, builds the fallback Vulkan loader, and checks that the DLLs load together.
- **Vendored GPUI.** When updating `gpui-pre-windows`, preserve the right-to-left text layout and touchscreen scrolling fixes documented in `vendor/gpui-pre-windows/PATCHES.md`.
- **Release versions.** `Cargo.toml` supplies the installer version in CI. Keep the `aspectus` entry in `Cargo.lock` and the `AppVersion` default in `installer/aspectus.iss` aligned with it.

## Done Criteria

- For Rust changes, the locked release build and test commands above pass on Windows.
- For version changes, verify that the two Cargo files and the installer default agree. The release workflow requires the tag to be `v` followed by that version.

<!-- brain-sync: 5c5ab84327c4 repo: d505ec8456f0 -->
