# Ravenswatch Buddy

An offline SteamOS overlay for Ravenswatch. It shows hero stats, suggests items, and recommends talents for Pied Piper with Virtuoso.

## Install

1. Extract the Linux bundle. Keep `launch.sh` and `ravenswatch-buddy` together.
2. Close Ravenswatch. Import `mod/RavenswatchOverlay` into [Ravenswatch Mod Manager](https://github.com/Ravenswatch-Modding/RavenswatchModManager), enable it, and apply the profile.
3. In Steam, open **Ravenswatch → Properties → Launch Options** and enter `"/absolute/path/to/launch.sh" %command%`. Replace the path with the location of your launcher.
4. Launch Ravenswatch through the mod manager. The overlay appears during gameplay.

## Hero rank

The overlay reads hero ranks automatically when there is one save profile. To override a rank, prefix Steam launch options with `RW_BUDDY_PIPER_RANK=N` or `RW_BUDDY_ROMEO_RANK=N`. Replace `N` with the hero’s current rank and update it after ranking up. Without a rank, future targets use unlocks implied by owned talents.

## Optional recording

Prefix the Steam launch options with `RW_BUDDY_RECORD=1` to save run history. Recordings default to `~/.local/state/ravenswatch-overlay/recordings/`. Run `./ravenswatch-buddy --help` for available commands.

## Build from source

Install stable Rust, Python 3, and a linker for the Linux musl target. From the repository root, run

```sh
rustup target add x86_64-unknown-linux-musl
bash package.sh
```

Extract `target/ravenswatch-buddy-linux-x86_64.tar.gz` and follow the installation steps above.
