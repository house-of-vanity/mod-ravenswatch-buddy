# Windows x64

[Installation and component selection](../../README.md#install-on-windows-x64)

## Build and test

Use Git Bash with stable MSVC Rust, Visual Studio C++ tools, Python 3 and PowerShell 7. Build with `bash package.sh --windows`. The build verifies the pinned Inno Setup download. The GUI shortcut runs the Rust executable directly. The console binary remains available for scripts.

On a clean Windows account without Buddy installed, run these checks from the repository root.

```sh
python -X utf8 tests/windows-portable.py
pwsh -NoProfile -File tests/test-setup.ps1
```

Setup tests cover viewer-only installation, rejection of a missing executable, combined installation in Unicode paths, shortcuts and uninstall. They use a placeholder game file. For a live check, launch **Ravenswatch with Buddy**, enter a solo run and verify the HUD and a new recording in Run History. Verify normal game launch and existing recordings after removing Setup. Only version tags build packages in CI.
