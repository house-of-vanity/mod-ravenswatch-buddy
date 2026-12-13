# Ravenswatch Buddy

Experimental SteamOS companion for Ravenswatch. An RSMM Lua mod publishes local hero data. A Rust HUD displays stats and recommends talents offline without screenshots, a network service or an agent.

![Example HUD rendered from simulated Pied Piper data](docs/piper.png)

## Current coverage

* The HUD shows level, health, Dream Shards, rerolls and feathers. It hides when the collector stops or its heartbeat is eight seconds old.
* For Pied Piper with Virtuoso, the HUD ranks a pair when it detects two candidate talents during selection. This inference matched a live reroll. Otherwise it suggests build targets. The map and pause menu suppress suggestions.
* Item selections and Sandman show targets by rarity. Mirror and recognized reward screens have contextual hints. Exact item offers remain experimental and do not drive recommendations.
* The read-only inventory command reports recognized saved stacks, registered power-ups, two known melody effects and Pied Piper talents. It labels possible pending talents separately. The packaged Lua mod excludes the low-level reader in experiments/.
* History lists observed selections, Sandman purchases, camp interactions, melodies, selected gameplay effects and feather changes. Unknown IDs are preserved. Pickup requests alone cannot identify every consumable.

See the [playtest notes](docs/playtesting.md) for what has been verified.

## SteamOS trial

1. Unpack the Linux bundle into a separate directory. Keep the executable and launch.sh together. The bundle excludes Steam, RSMM, game files, fonts and recordings.
2. With the game closed, import the bundled mod/RavenswatchOverlay folder into RSMM, replacing the older copy in the active profile. Keep the mod ID RavenswatchOverlay. Enable it and apply the profile.
3. Set Steam launch options to `"/absolute/path/to/launch.sh" %command%`. Start the modded game through RSMM. Verify the current loader session in the game's mods/_log.txt and the HUD status in ~/.local/state/ravenswatch-overlay/launch.log.
4. To record snapshots, prefix the Steam launch options with `RW_BUDDY_RECORD=1`. Recordings remain under ~/.local/state/ravenswatch-overlay/recordings until you delete them. The launcher stops both helpers on game exit.

The native HUD uses X11, the Shape extension and /usr/share/fonts/TTF/DejaVuSans.ttf. Gaming Mode defaults to Steam's display :0. Override with RW_BUDDY_DISPLAY. RW_BUDDY_STATE selects a different .rsmm_state file for both Rust processes. The default is ~/.local/share/Steam/steamapps/common/Ravenswatch/mods/RavenswatchOverlay/.rsmm_state. The source launcher falls back to the older Python stats HUD if the Rust executable is absent.

## Offline tools

Build with stable Rust. The overlay command is Linux-only.

```sh
cargo build --locked
cargo run -- inspect
mkdir -p recordings
cargo run -- record recordings/chapter.jsonl --seconds 60
cargo run -- replay recordings/chapter.jsonl --instant
cargo run -- history recordings/chapter.jsonl
cargo run -- inventory /path/to/profile
cargo run -- rank --owned Virtuoso,Quintuplets --choices "Grand Finale" "Explosive Blast"
cargo run -- preview tests/piper.json target/example.png --font /path/to/font.ttf
```

Record polls every 250 ms and writes changed snapshots to a new JSON Lines file. Omit --seconds to run until interrupted. Replay validates timestamps and format versions. Omit --instant for original timing. History times show first observation in the recording. The rolling event buffer can miss events between snapshots. Rank uses base priorities with the starting talent first. The separate experimental advise command accepts a manually supplied PNG.

## Tests and packaging

```sh
cargo test --locked
bash tests/smoke.sh target/debug/ravenswatch-buddy
lua tests/choices.lua
lua tests/offers.lua
lua tests/screens.lua
lua tests/live.lua
python3 -B -m unittest
bash package.sh
```

Packaging needs the x86_64-unknown-linux-musl Rust target and a compatible linker. The archive is written under target/. For a Linux display test, stage tests/ next to the unpacked executable and run `DISPLAY=:0 bash tests/launcher.sh` with no other Buddy instance running.
