# Windows x64

[Installation and component selection](../../README.md#install-on-windows-x64)

## Build and test

Use Git Bash with stable MSVC Rust, Visual Studio C++ tools, Python 3 and PowerShell 7. Build with `bash package.sh --windows`. The build verifies the pinned Inno Setup download. The GUI shortcut runs the Rust executable directly. The console binary remains available for scripts.

On a clean Windows account without Buddy installed, run these checks from the repository root.

```sh
pwsh -NoProfile -File tests/test-setup.ps1
```

Setup tests cover viewer-only installation, rejection of a missing executable, combined installation in Unicode paths, shortcuts and uninstall. They use a placeholder game file. For a live check, launch **Ravenswatch with Buddy**, enter a solo run and verify the HUD and a new recording in Run History. Verify normal game launch and existing recordings after removing Setup. Only version tags build packages in CI.

### Live acceptance check

Use the Setup executable and its default components with a standard Windows account. Leave Steam launch options empty.

- [ ] From Start, launch **Ravenswatch with Buddy**. Confirm one game, one HUD and one recording. Launch the shortcut again and verify the original session continues.
- [ ] Close Desktop during play. Reopen it and confirm the same recording advances. Check that the selected PC shows recording status.
- [ ] Quit normally. Launch the game directly in Steam. In Desktop Settings select this PC, use the D-pad to reach **Start Buddy Bridge** and confirm with A. Check that the game stays open and the HUD appears. Earlier gameplay cannot be recovered.
- [ ] Check that controller focus skips the running Bridge action in both directions. Open and close Manage devices with the controller.
- [ ] With the game closed, use **Launch Ravenswatch** from Settings. Check that Steam starts the game with no additional terminal window.
- [ ] Move the game through Steam to another library, preferably a removable drive. Check the same shortcut again. Remove the drive only after closing the game and confirm that Buddy reports the missing installation without losing history.
