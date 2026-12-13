# Ravenswatch Buddy playtest notes

## Verified

* RSMM 6.2.1 captured hero stats, held talents, purchases, selected rewards and feather changes on familiaris. The recorded session replays offline.
* In that session, proposal events appeared at confirmation, sometimes after the corresponding selection. The HUD ignores them for live picks.
* The Python prototype was visible in Gaming Mode on Steam's Xwayland display :0 while the game used :1. The native Rust test mapped a click-through window with GAMESCOPE_EXTERNAL_OVERLAY on :0 and unmapped it on inactive telemetry.
* Mocked Lua tests exercise offer replacement, invalid records, unsupported builds and menu closure. The Rust fixture models a Virtuoso run after a reroll.

## Live results

The inspection, recording and replay goals are complete. A recorded session replayed byte for byte. The Rust HUD was visible during live play on familiaris. One reroll produced Grand Finale and Low Notes before confirmation. The player independently confirmed both cards. Reopening a selection can revert to general targets. The HUD deliberately suppresses advice on the map.

The save reader matched eight Pied Piper talents against telemetry, recovered six item stacks and six registered power-ups, and identified the pending pair of Explosive Blast and Leeching Charm. These are observations from one build. The class registry can change between saves.

The low-level reader in experiments/live.lua is excluded from distribution. The registration counter includes repeated registrations. Damage encoding and the boss timer remain unverified and are omitted from the native HUD. Exact item offers, consumable coverage and live stack counts remain open.

## Selection investigation on familiaris

During a live run the Rust HUD recognized Virtuoso and showed talent targets only while the menu was open. The green chest, red chest and Medium Grimoire each emitted all proposals at confirmation. One selection preceded the last proposal. A rerolled pair was missing entirely from analytics.

The installed RSMM 6.2.1 engine_gen.lua and function_patterns.json omit MagicalObjectsDrop_RollChoices, MagicalObjectsDrop_ClearAndReroll, HeroController_RollSkillChoices and SelectionMenuUiController_OpenChoiceList found in the broader symbol catalog. R.ui reports visibility. R.rewards describes possible reward pools. Neither identifies the actual rolled cards. The installed SDK does expose SkillController_SetTier. The diagnostic logs assignments on cached unheld local controllers for comparison with later skill_proposed events. It may miss early rolls, upgrades and repeated tiers, and provides no slot order. A single pair of distinct unheld tier assignments within one sample while the talent menu is open can drive a conditional hint. The HUD omits slot numbers for this inference. Test it against actual cards on the next launch.

## Pre-selection item probe

Upstream [symbol research](https://github.com/Ravenswatch-Modding/RavenswatchModManager/blob/efb8dbf2162e951eafd43d624d975dc5efa3e88e/data/symbols.json) confirms that the e04d build rolls items before confirmation. See MagicalObjectsDrop_RollChoices, MagicalObjectsDrop_BindChoiceViewer, SandmanMenuUi_Activate and SandmanMenuUi_PopulateObjectSlots. The [UI API](https://github.com/Ravenswatch-Modding/RavenswatchModManager/blob/efb8dbf2162e951eafd43d624d975dc5efa3e88e/src/loader/lua/rsmm/ui.lua) exposes the active controller. It does not enumerate cards.

The experimental offers.lua uses R.ui.open, R.debug.find_arrays and R.rtti.name to look for drop components directly referenced by the menu. It matches prototype identities against the R.give catalog. This is a hypothesis. A chest may reference its drop indirectly. Sandman's seven generators and six visible item slots differ, so generator order cannot be used as slot order. Prices, sold flags and skill upgrades are outside this probe.

For a new run inspect stock_probe before clicking, after rerolling, then compare against object_proposed or sandman_buy. A semicolon separates generators, a pipe separates candidate IDs, ? indicates an unresolved prototype and no_drop_link indicates no validated direct link. An absent field means the probe has no report. A shop may still include purchased stock. The HUD deliberately ignores this diagnostic.

## Selection coverage

| Evidence | Display or recorded behavior |
| --- | --- |
| MagicMirrorMenu | Duplication guidance based on health and feathers. No assumed duplicates or prices. |
| SandmanMenu | Shop targets. Purchases recorded separately from item grants. |
| SelectionMenu with skill flag or talent flow | Starter guidance, then Virtuoso targets or a general selection status. |
| SelectionMenu with item flag or chest flow | Item targets unless a recent encounter identifies a special reward. |
| Named reward context | Hints for Grimoire, Astral Shrine, Wishing Well, melody, altar, fountain and quest rewards when a matching name is available. |
| SelectionMenu with neither flag | General interaction guidance. In the recorded camp visits the resident was identified at confirmation. |
| Inventory, pause, loading and modals | Suppress recommendations while covered. Restore the parent selection after a nested menu closes. |

The collector associates an immediately preceding encounter with a shared selection for up to four seconds. This is a heuristic. Multiple rewards use the same menu flags. Some activities only emit an effect after confirmation. The history command keeps scenario identifiers so distinct inhabitants remain distinguishable. Events without a detected selection are still recorded when the SDK publishes them. Unverified stock data stays out of recommendations.
