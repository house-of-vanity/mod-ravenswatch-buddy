# Ravenswatch Buddy

An offline SteamOS overlay for Ravenswatch. It shows hero stats and recommends talents, items, and shrine rewards. Talent matching is experimental across 13 heroes. Prices marked `~` are estimates.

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

Buddy reads the saved inventory automatically when a single profile matches your hero, chapter, level and starting shards. It adds new pickups as you play. If the inventory is uncertain, Buddy skips advice that depends on ownership. It never writes to the save.

## Optional recording

Prefix the Steam launch options with `RW_BUDDY_RECORD=1` to save run history. Recordings default to `~/.local/state/ravenswatch-overlay/recordings/`. Review a recording with these commands.

- `./ravenswatch-buddy history <recording.jsonl>` lists picks, purchases, and encounters.
- `./ravenswatch-buddy choices <recording.jsonl>` shows offers and rerolls. Add `--advice` to recalculate suggestions. For an older recording that starts at a checkpoint, add `--checkpoint <Profile_1.ob>` with the matching save. Shop pools may include hidden items.
- `./ravenswatch-buddy coverage <recording.jsonl>` lists menu openings, missing offers and later outcomes.
- `./ravenswatch-buddy damage <recording.jsonl>` shows damage by ability and each ability’s share of confirmed enemy damage. Hits can include multiple targets per cast. For resumed runs, Buddy also reports full-run enemy damage when the checkpoint and game totals agree. Use `--checkpoint <Profile_1.ob>` with a matching save for older recordings that include resume details.
- `./ravenswatch-buddy audit <recording.jsonl>` checks offers and estimated prices against recorded picks and purchases.

## Build from source

Install stable Rust, Python 3, and a linker for the Linux musl target. From the repository root, run

```sh
rustup target add x86_64-unknown-linux-musl
bash package.sh
```

Extract `target/ravenswatch-buddy-linux-x86_64.tar.gz` and follow the installation steps above.
