# Ravenswatch Buddy

An unofficial SteamOS overlay and desktop run viewer for Ravenswatch. Get suggestions during choices, track damage, and revisit your build at any point in a recorded run.

## Install on SteamOS

1. Close Ravenswatch. Download the Linux x86-64 archive from [Releases](https://github.com/pegasd/mod-ravenswatch-buddy/releases) and extract it to a permanent folder.
2. In [Ravenswatch Mod Manager](https://github.com/Ravenswatch-Modding/RavenswatchModManager), import `mod/RavenswatchOverlay`, enable **Ravenswatch Buddy**, and apply the profile.
3. In Steam, open **Ravenswatch → Properties → Launch Options** and enter `"/absolute/path/to/launch.sh" %command%`. Replace the path with your extracted launcher. Keep it beside `ravenswatch-buddy`.
4. Launch through the mod manager the first time. Once the profile is installed, start Ravenswatch from Steam as usual.

The overlay appears above the minimap during gameplay. Buddy reads icons from the installed game. Recommendations are experimental, especially in co-op. The panel shows up to three damage sources during play and all eight on the results screen.

## Browse runs

- **Linux** — Open `ravenswatch-buddy`. On SteamOS you can add the executable as a non-Steam game for Game Mode.
- **Mac with Apple silicon** — Open the DMG from [Releases](https://github.com/pegasd/mod-ravenswatch-buddy/releases), drag **Ravenswatch Buddy** into **Applications**, then eject the disk image. The app is ad-hoc signed and has not been notarized.

The viewer can open existing libraries without the game or mod. New runs record automatically while you play through the launcher, even with the viewer closed. Completed recordings use Zstandard compression.

- In **Run History**, select a run and scrub the timeline or select a Chronicle event. Hover over a talent or item for details. A tilde marks an estimated duration.
- With a controller, change tabs with the triggers, browse runs and events with the D-pad, inspect items with the left stick, and scroll the Chronicle with the right stick.
- To browse another device, select **Add server** and enter an SSH alias or `user@host` with working key authentication. Remote access is read-only. Buddy caches recordings, save profiles and artwork locally and retries disconnected hosts every minute. Favorites are local to the viewer.

## Save and restore

Enable **Settings → Mods → Ravenswatch Buddy → Back up saves on Save & Quit** in the game. Use **Save & Quit** after a boss and wait at the menu for the backup. Buddy expects one local save profile.

**Restoring replaces the whole profile, including ranks and unlocks.** Close Ravenswatch and use **Saved Games → Restore** on the Linux gaming PC. Buddy verifies a recovery copy before switching. To undo, select the matching **Previous profile** by date and time. Progress from different profiles stays separate.

Run and backup retention default to **Unlimited**. In the mod settings, choose 5, 20 or 50 for either list. Older entries are removed as new ones are archived. Local favorites, manual backups and recovery copies are protected.

## Troubleshooting

- If the overlay is missing, verify the mod is enabled and check `~/.local/state/ravenswatch-overlay/launch.log`. Recordings and backups are in the same folder under `recordings/` and `checkpoints/`.
- If icons are missing, run `./ravenswatch-buddy icon-check "/path/to/Ravenswatch"`.
- For an extra copy of each screenshot with Buddy visible, put the absolute path to Steam’s Ravenswatch screenshot folder or an export folder in `~/.config/ravenswatch-buddy/screenshots-dir`. Steam lists only the original.
- Damage by source can differ slightly from the game. **Since resume** means earlier damage could not be verified. Higher-difficulty epilogue tracking still needs confirmation.

## Build from source

Use stable Rust, Python 3 and a C compiler. Run `bash package.sh` on x86-64 Linux or `bash package.sh --macos` on macOS with Xcode command line tools. The Mac build installs pinned DMG tools in a Python virtual environment under `target/`. Both builds write the package and SHA-256 checksum to `target/`. Run `ravenswatch-buddy --help` for recording and analysis commands.

Buddy includes Germania One and third-party dependency notices in the Linux archive’s `licenses/` folder and the Mac app’s `Contents/Resources/` folder.
