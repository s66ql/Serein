# Serein Windows cleanup — 2027-01-01

## Pre-removal record
User requested uninstall and cleanup after discontinuing the project. No further live Discord testing is planned. The experimental branch remains unmerged.

- Final source: `4e5a329c725481136c5cb1723dcea34deccb854d`.
- Windows rebuild: `FMT_CHECK_EXIT=0`, `BUILD_EXIT=0`, completed 05:42:34 MYT, 1m 14s. Original executable PE stack reserve verified 16 MiB. Diagnostic copy previously opened a responsive sign-in window; the final rebuilt binary was not launched.
- 88 distinct automated tests passed (84 Gateway, 2 soundboard model, 1 desktop panel, 1 standalone microphone fence). Targeted Gateway tests are included in 84 and not double-counted. Actual concurrent same-account calls and live soundboard audio were never verified.
- Final worktree clean, exact GitHub head. An older same-account worktree matches published formatted source except for the two subsequently corrected egui/fixture test files.
- Local-only commit 501f810 and superseded 615ca06 review working-tree changes preserved as source-only patches on this archive branch; direct push of the original historical commit returned exit 128, so the patches were stored via GitHub API and read back byte-for-byte. No account credentials, test destinations, or raw logs included.
- Initial C: free space: 15,914,455,040 bytes.

## Planned local removal
- Uninstall the registered Serein installation using its silent uninstaller.
- Remove associated old audio-fix installation and verified shortcuts, test executable, three temporary Serein source/build worktrees, dedicated NASM/CMake extraction directories and Serein-named temporary build/log/patch artifacts.
- Remove Serein-specific application data (local caches and login files) if safe; do not upload any private app data. Preserve unrelated apps, global Rust/Cargo caches, shared toolchains, and user-created extension files if any.
- Record actual outcomes, free-space change and exceptions after completion. This pre-removal record is not a claim of removal.
