# Ravenswatch Buddy

A SteamOS overlay and standalone run history viewer for Ravenswatch. It shows hero stats and recommends talents, items, and shrine rewards. Talent matching is experimental across 13 heroes. Prices marked `~` are estimates.

## Install

1. Extract the Linux bundle. Keep `launch.sh` and `ravenswatch-buddy` together.
2. Close Ravenswatch. Import `mod/RavenswatchOverlay` into [Ravenswatch Mod Manager](https://github.com/Ravenswatch-Modding/RavenswatchModManager), enable it, and apply the profile.
3. In Steam, open **Ravenswatch → Properties → Launch Options** and enter `"/absolute/path/to/launch.sh" %command%`. Replace the path with the location of your launcher.
4. Launch Ravenswatch through the mod manager. The overlay appears during gameplay.

## Overlay

The overlay sits above the minimap and shifts up as needed. In Game Mode, clicks pass through to the game. On desktop, left-drag to move the panel or right-click to reset its position. Desktop positions are saved per resolution.

Buddy loads icons from your local game files when available. Run `./ravenswatch-buddy icon-check "/path/to/Ravenswatch"` to check icon support.

The panel shows the top three sources of enemy damage. It shows only the leader during selections. “Since resume” means earlier damage could not be verified.

The overlay uses [Germania One](data/germania-one/OFL.txt). To customize the font for suggestion explanations, prefix Steam launch options with `RW_BUDDY_FONT="/path/to/font.otf"`.

After at least 40 enemy hits and 1,000 damage, Buddy can favor talents and items that support your strongest recent ability. Suggestion explanations use up to 100 recent enemy hits. Buddy also adjusts collection sizes when it observes Lucky Hans complete.

## Hero rank

The overlay reads hero ranks automatically when there is one save profile. To override a rank, prefix Steam launch options with `RW_BUDDY_<HERO>_RANK=N`, for example `RW_BUDDY_SCARLET_RANK=5`. Use uppercase names with underscores, `PIPER` for Pied Piper, and `KINTARO` for Kintarō. Use hero rank, independent of the current run level.

## Resuming a run

Buddy reads the saved inventory automatically when a single profile matches your hero, chapter, level and starting shards. It adds new pickups as you play. If the inventory is uncertain, Buddy skips advice that depends on ownership. Recording and inventory checks leave the save untouched.

## Screenshots

To keep a second copy with the overlay, prefix Steam launch options with `RW_BUDDY_SCREENSHOTS="/absolute/path/to/2071280/screenshots"`. Use the existing Ravenswatch screenshot folder under Steam’s `userdata/<account>/760/remote/`, or a Steam export folder with filenames starting with `2071280_`.

Alternatively, put the absolute folder path on one line in `~/.config/ravenswatch-buddy/screenshots-dir`. The launch option takes precedence.

Take a screenshot as usual while the panel is visible. Buddy saves a `-buddy` copy beside the original in export folders or under `Buddy/` in Steam’s per-game folder. Only the original appears in Steam’s library. The panel reflects the moment the file appears, so a fast menu change can affect the result.

To combine a saved image and matching JSON snapshot offline, run `./ravenswatch-buddy screenshot game.jpg snapshot.json result.png`. Optionally add `--at X Y` to position the panel in pixels.

## Desktop app

Open `ravenswatch-buddy` on Linux or **Ravenswatch Buddy.app** on macOS. You can browse existing recordings and backups without Ravenswatch or the mod installed. Recording new runs and creating automatic backups require the mod and Steam launcher. Both work with the viewer closed. Buddy compresses completed recordings with Zstandard and reads older JSONL files.

- **Run History** lets you drag the timeline, jump between events and review hero stats, talents, items and damage. Party controls appear when teammates are recorded. The timeline uses game time when available. A tilde marks estimates from pause events. Recorded times include idle time. Hover over the duration for the original length.
- **Saved Games** lists chapter backups. Enable **Back up saves on Save & Quit** under **Mods → Ravenswatch Buddy** in the game. With one local profile, use **Save & Quit** and wait at the menu for the save to finish.
- **Restore** requires Ravenswatch to be closed on the Linux gaming PC. It rolls back the entire profile, including permanent progression. Buddy saves and verifies a recovery copy first. To undo a restore, select the newest **Previous profile** in **Saved Games**.
- **Retention** is configured in-game under **Settings → Mods → Ravenswatch Buddy**. Choose **Unlimited** (default), **5**, **20** or **50** separately for run recordings and chapter backups. When Buddy archives a new entry, it deletes older entries of that type beyond the limit. Local favorites, manual backups and recovery copies are protected. Previous desktop limits no longer apply.

Inspect talents and magical objects with the left stick, WASD or mouse hover. Use the D-pad to browse runs, events and saves, triggers or shoulder buttons to switch pages and the right stick to scroll the Chronicle in Run History. On Saved Games, use X (Xbox), Square (PlayStation) or R (keyboard) to review a restore before confirming. Keyboard shortcuts appear when you press a key. macOS uses Apple’s Game Controller framework. Linux uses SDL2 when available.

Select **Add server** at the bottom right and enter a trusted SSH alias or `user@host`. Buddy uses OpenSSH and your SSH config with key authentication. The `ssh://` prefix is optional. Switch libraries from the same menu and manage saved servers in **Settings**. Buddy caches recordings, profiles and icon files locally for offline viewing. Remote access is read-only. If a sync fails, Buddy keeps the cached library open and retries quietly every minute. It reconnects automatically. Use **Refresh** to retry immediately. Clear the address and connect to return to the local library.

## Recording tools

Recordings live under `~/.local/state/ravenswatch-overlay/recordings/` by default. These commands accept `.jsonl` and `.jsonl.zst` files.

- `./ravenswatch-buddy history <recording.jsonl>` lists picks, purchases, and encounters.
- `./ravenswatch-buddy choices <recording.jsonl>` shows offers and rerolls. Add `--advice` to recalculate suggestions. For an older recording that starts at a checkpoint, add `--checkpoint <Profile_1.ob>` with the matching save. Shop pools may include hidden items.
- `./ravenswatch-buddy coverage <recording.jsonl>` lists menu openings, missing offers and later outcomes.
- `./ravenswatch-buddy damage <recording.jsonl>` shows damage by ability and each ability’s share of confirmed enemy damage. Hits can include multiple targets per cast. For resumed runs, Buddy also reports full-run enemy damage when the checkpoint and game totals agree. Use `--checkpoint <Profile_1.ob>` with a matching save for older recordings that include resume details.
- `./ravenswatch-buddy audit <recording.jsonl>` checks offers and estimated prices against recorded picks and purchases.

## Build from source

Use stable Rust, Python 3 and a C compiler. On Linux, run `bash package.sh` to build `target/ravenswatch-buddy-linux-x86_64.tar.gz`. Cross-compilation requires the `x86_64-unknown-linux-gnu` Rust target and a matching C toolchain and linker.

On macOS, run `bash package.sh --macos` to build `target/Ravenswatch Buddy.app`.
