# Changelog

## [Unreleased]

### Added

- **In-game** — Remind players to use the Hourglass of Dreams near Sandman after an early boss victory. The reminder clears on activation or when leaving the starting area.
- **CLI** — Compare host and guest telemetry with `party <recording>`. The report shows observed co-op signals without player names, account IDs or file paths.
- **Desktop** — Switch between your hero and observed allies in Run History. Review each ally’s damage at the selected moment and distinguish shared feather use from a revival.
- **In-game** — Show observed ally damage for the current chapter only while the map is open. Keep party-wide Death’s Door alerts visible during combat.
- **In-game** — Track observed teammate hits and enemy damage by chapter. Record co-op display names and lobby picks locally without account IDs. Only link them to combat slots when RSMM identifies their owner.
- **In-game** — Record map reveals and interactions separately from choice events. On supported builds, advanced telemetry also samples marker activity for the full map and minimap. These readings stay off the overlay.

### Changed

- **Desktop + In-game** — Move libraries, settings and logs to native per-user folders on Windows, macOS and Linux. Close the game and old viewer before upgrading. The first launch verifies the move before removing the old files. Portable Windows libraries stay beside the app.
- **Desktop** — Share one artwork cache across SSH devices. Forgetting a device removes its private library and keeps shared icons available offline.
- **Installer** — Add a Linux command in `~/.local/bin` when the name is free. Existing commands stay untouched.
- **CLI** — Show the resolved storage directories with `ravenswatch-buddy paths`.
- **Desktop** — Dock offers below the build so stepping through choices keeps damage and inventory in place. Match the panel headings, align the offered choices and separate the advice below them. Place the tabs directly beside the crest at every window size. Show the time source on hover instead of marking estimated durations in the run list.
- **Desktop** — Move the device picker and settings into the header. Replace the shortcut footer with page-specific help under **?** and click the end of the timeline to follow the latest event.
- **In-game** — Highlight Hourglass of Dreams reminders and reroll advice in Rare blue. Show the game’s hourglass illustration when available and keep the action visible without artwork. Shorten room hints and show a single unlocked ultimate by name.
- **In-game** — Label the overlay breakdown “Damage” throughout a run, including after a checkpoint.
- **Desktop** — Run History shows the difficulty and all recorded modifiers in one tooltip with game icons and full descriptions. Hover over the badges or select a run with the D-pad.
- **Desktop + In-game** — Read the same choice events during live play and replay. Flag incomplete event windows in new recordings while retaining support for older logs.
- **Desktop** — Resume parsing growing recordings after checking the previous bytes. Keep long solo timelines in compressed blocks and reduce idle redraws when no controller is connected.
- **Desktop + In-game** — Limit repeated talent matches, weigh rarity and specific interactions against competing offers, and account for nearby allies when ranking healing and shields.
- **Desktop + In-game** — Scale defensive item scores with missing health and feather reserves while retaining damage evidence. Shared feathers carry less weight in co-op.

### Fixed

- **Installer** — Launch the Windows viewer, Setup helpers and SSH refreshes without a console window. Distinguish the play shortcut from the viewer and keep script output available through the installed CLI.
- **In-game** — Recognize Windows game windows with title suffixes, check the selected installation before attaching and point failed launches to the log.

- **In-game** — Keep local ability icons on results when Gamescope changes resolution. Accept Steam screenshots with up to two extra scanlines when creating Buddy copies.
- **Desktop** — Center party labels and the switch hint alongside the player buttons.
- **In-game** — Show the game’s skill lock on the results screen for a still-locked Ultimate before level 5.

- **Desktop + In-game** — Recognize Scarlet’s Evisceration in Run History and restore talent suggestions when it appears in a choice.
- **Desktop + In-game** — Keep the saved inventory, damage and run link when a solo hero gains a level as the next chapter loads. Sandman can suggest purchases again without hiding the new level.
- **Desktop + In-game** — Recognize Kintarō’s Berserk in live choices and recorded runs. Buddy can rank both offers again and describes Berserk as an internal damage talent instead of a heal.
- **Desktop** — Use the same folders for local, remote and All Devices history. Archived copies stay out of the list, and moving a recording out of the active folder hides it after the next successful sync.
- **Desktop** — Show library and sync notices beside the device selector, with details in Settings. Profile backups without a playable chapter are listed separately from unreadable files.
- **CLI** — Recognize a Magic Mirror purchase after a solo transformation when a single matching grant and verified shard spend agree despite missing registration counters.
- **In-game** — Preserve solo Sun Wukong’s inventory, talent roster and verified shard balance when Transfiguration leaves the game tracking a temporary hero.
- **Desktop + In-game** — Keep a resumed run together when loading briefly shows level 32 or the player spends several minutes on the chapter results screen. Include checkpoint damage when the final score confirms it.
- **Desktop** — Keep checkpoint items in the build without listing them as fresh pickups when a resumed chapter loads. Extra copies picked up during loading still appear in the Chronicle.
- **Desktop + In-game** — Keep a verified solo Wukong inventory owner when the hero name briefly disappears. Treat missing counters during Transfiguration as unavailable instead of assuming zero.
- **Desktop + In-game** — Recover solo item stacks after advancing from a resumed chapter when the inventory sample confirms every checkpoint and pickup count.
- **Desktop** — Show talents in pick order across upgrades and resumes. Recover confirmed picks from older Wukong recordings after a stuck transformation and fill missing inventory at chapter load when independent counts agree, without logging carried items as new pickups.
- **Desktop** — Run History accounts for damage cards traded to Dodger when both the stack and ability bonus drop. A stale checkpoint no longer adds the traded card back to a linked run.
- **Desktop + In-game** — Recognize epilogue checkpoints and keep the House of Nightmares in the same run when the game briefly reports level 32. Preserve the final result, hero icons and verified full-run damage when the menu appears before the score screen.
- **Desktop** — Use the saved game clock to remove excess loading time between chapters in resumed runs.
- **Desktop + In-game** — Keep co-op safeguards active through temporary disconnects. Reject conflicting teammate identities when matching combat damage or checking partner-only talents.
- **In-game** — Keep a local reward or talent choice visible when another player interacts at the same time. Refresh Sandman stock without assigning unowned purchases, key use or stat gains to your hero.
- **Desktop** — Keep stale chest cards hidden when the map covers a reroll in Run History.
- **Desktop** — Match final ally damage by map and combat slot, including an ally whose first hit lands just before the results screen.
- **In-game** — Keep pending talent cards after spending a Star of Fate on Hua’s three map reveals.
- **CLI** — Report observed Star balances for gains and spends, and collapse duplicate melody starts in history.
- **CLI** — Estimate consecutive upgrades of the same Sandman talent in a single sample when the shop and discounts stay unchanged.
- **CLI** — Keep unattributed co-op events out of personal purchase and pick comparisons. Distinguish inventory readings that agree with a resumed checkpoint and subsequent grants despite a registration mismatch.

- **Desktop + In-game** — Recognize saved chapters above level 10 for automatic backups, restoration and inventory tracking after a resume.
- **In-game** — Keep the confirmed Light Feet bonus visible when a temporary Wukong form reports default cooldowns.
- **In-game** — Keep Sun Wukong’s solo talents and item grants with their owner when RSMM keeps reporting a temporary hero after Transfiguration. Use local combat and talent selections to detect his return.
- **Desktop + In-game** — Ignore unattributed Sandman spending when scoring Golden Egg in co-op, even when only one hero has spawned.
- **In-game** — Keep overlapping co-op interactions separate so another player’s request or cancellation cannot replace your pending reward context.
- **Desktop + In-game** — Keep solo checkpoints, restore markers, pickup recovery and reroll assumptions out of co-op. Party menus no longer pause the estimated clock when the game clock is missing.
- **Desktop** — Forgetting a server clears its local cache and removes it from All Devices. Combine artwork from available libraries so older caches cannot hide difficulty and modifier icons.
- **Desktop** — Show partial SSH refreshes and their limits while keeping reachable hosts online. Report malformed recordings and keep a readable live copy available when its archive is corrupt.
- **Desktop + In-game** — Check the telemetry version and event window before using live data. Preserve older recordings and report unknown item grants even when the collector cannot name them.
- **Desktop + In-game** — Flag unverified game builds in Run History and diagnostics. Reuse item and skill catalogs across checkpoint reads.
- **Desktop + In-game** — Show when an unrecognized item prevents Buddy from verifying the inventory against its catalog.
- **Desktop** — Bound SSH responses, per-refresh downloads, and the size of remote library and artwork caches.
- **Desktop** — Use the Windows system OpenSSH client for remote libraries.
- **Desktop** — Use Windows XInput for compatible controllers and load its DLL from the Windows system directory.
- **Desktop + In-game** — Ignore a single unreadable telemetry sample so a partial state-file write does not create a gap in a recording.
- **Desktop + In-game** — Lead ranked talent suggestions with the strongest specific interaction and keep item conflicts visible when completing a set.
- **Desktop + In-game** — Validate checkpoint profile filenames before verification or retention cleanup.
- **Desktop** — Run History reports unreadable library files and retries them after they change, while keeping readable runs available.
- **Desktop** — Limit decompressed recording size and individual line length while reading Run History files.
- **CLI** — `history` recovers missing map reveal counts from chapter totals when several events arrive together.
- **Desktop** — Switching to a controller or keyboard clears lingering mouse highlights and tooltips, including the Favorite hint.

## [0.2.0] - 2026-12-20

Windows x64 support debuts in this release with an experimental installer and a portable desktop viewer. Run History can now follow a run across devices, and Buddy weighs your recent damage, modifiers and Dream Shards when recommending picks.

### Added

- **Desktop** — Run History shows Damage, Crit Chance and Crit Damage at the selected moment when recorded. The stat strip uses smaller text and wraps on narrow screens.
- **Desktop + In-game** — Run History shows difficulty and modifier badges beside each run when recorded. Hover over the badges or browse with the D-pad to see modifier effects.
- **Desktop** — A portable Windows x64 ZIP lets you browse runs and saves without installing Buddy. Move the folder to take your library, preferences and favorites with you.
- **Desktop + In-game** — At Sandman, Buddy compares confirmed unsold items against your Dream Shards. It shows the estimated price and remaining balance, or how much more to save. Run History shows the available stock and advice for supported recordings.
- **In-game** — Weigh Chapter of Dreams against your purchasing power and Aladdin’s Dream Wish cost. Golden Egg estimates use observed Sandman spending in the current chapter.
- **Installer** — Windows x64 Setup offers the desktop viewer, in-game overlay with automatic recording, or both. Choose the active RSMM profile and start **Ravenswatch with Buddy** from the Start menu.
- **Desktop** — **All Devices** (`all://`) combines local runs and cached SSH recordings, skipping duplicate copies. Search by device, hero or date. Open each server to refresh its recordings. Favorites in this view stay separate.
- **In-game** — Record damage taken, incoming hit counts, confirmed enemy kills by ability and the game's best hit. Discarded hits stay separate when the SDK reports them.
- **CLI** — `damage` shows these combat counters when available and includes the final hit from new recordings.
- **Desktop + In-game** — New recordings can link consecutive chapters across devices when the save fingerprints and run details match. This works with automatic backups off. Restoring a backup in Buddy starts a separate run.
- **CLI** — `history` identifies Magic Mirror purchases in existing recordings when the item grant, registration and shard balance agree.
- **Desktop** — Use the D-pad or left stick in Settings to switch libraries and select saved servers.
- **CLI** — `choices` shows when talent or item offers change in the same menu, including the Stars of Fate balance before and after. Experimental reroll costs appear separately.
- **Desktop** — Item tooltips now show combined effects for stacked Raven objects, Dreamcatcher, Dragon Hide, Goldilocks' Porridge, Green Armor, Moonstone and Ogre Blood.
- **In-game** — With advanced telemetry enabled, Buddy can record Sandman’s six item slots and sold flags. The `choices` command shows these experimental readings separately from shop pools.
- **In-game** — Record chapter reports, hero forms, down and feather-loss signals. Compatible loaders can also report hero-targeted modifiers and resource gains.
- **CLI** — `project` explains talent comparisons from a snapshot. `inspect --diagnostics` reports which optional SDK observers are available.
- **In-game** — Record links between reveal and interaction events, and track teleporter activations separately. Compatible SDKs can also report map and minimap marker changes. Unexplored locations stay off the overlay.
- **CLI** — `regression` checks recorded offers, rerolls, inventory and damage offline. Use `--summary` to count duplicate recordings once or `--strict` to treat warnings as failures.
- **CLI** — `regression --summary` counts recordings with specific telemetry, including observed Star changes, six shop slots, shield amounts and marker transitions.

### Changed

- **Desktop** — Run History shares identical player snapshots and loads changed recordings in parallel, with at most three readers.
- **Desktop + In-game** — Talent, object and Sandman advice now accounts for active run modifiers. Buddy weighs Dash triggers with Light Feet, extra charges with Hyperactive, and shorter runs when saving shards. Rain of Stars can prompt you to reroll only if the game shows it as free.
- **Desktop + In-game** — Scarlet’s starting advice and damage projections respect Eternal Sun and Solar Eclipse. Healing, fountain and melody tips account for unavailable recovery options.
- **In-game** — Enhanced telemetry samples the solo hero’s magical objects and possible stack counts for diagnostics. These readings do not change recommendations or saved inventories.
- **CLI** — `inspect --diagnostics` shows experimental inventory readings. `regression` compares them with confirmed stacks and reports missing or conflicting values separately.
- **Desktop + In-game** — Sandman advice weighs guaranteed Shaping copies, talent upgrade value and Dreamcatcher purchase order. Buddy can suggest saving a small shortfall for a stronger purchase and checks Inflation against observed prices.
- **Desktop + In-game** — For regular talent picks at levels 7–9, Buddy weighs your remaining Stars against stronger unlocked options. Reroll advice includes a fallback from the current offer and reserves Stars for later picks.
- **Desktop** — Buddy opens a little taller on larger displays to give the footer more padding.
- **Installer** — On a fresh interactive Windows installation, Setup preselects Desktop Buddy and the overlay when it detects the RSMM CLI. Otherwise it selects Desktop Buddy alone.
- **Installer** — Releases include a single `SHA256SUMS` file covering all four downloads.
- **In-game** — Talent recommendations across all 13 heroes now weigh rarity and recent enemy damage. When enough data is available, the overlay estimates how much a talent could increase total damage and explains when its effect applies.
- **In-game** — When comparing Ace of Spades, King of Clubs and Jack of Diamonds, Buddy accounts for copies already held and how much damage each ability deals.
- **Desktop** — A more compact handheld layout leaves room for damage, talents, magical objects and the Chronicle together.

### Fixed

- **CLI** — Ignore stale or inconsistent end counters when reporting damage.
- **Desktop** — Run History counts the last hit between the final sample and the result screen when the combat counters agree. Earlier frames and verified damage from previous chapters stay intact.
- **Desktop** — All Devices now uses available pause logs and matching checkpoint clocks so duplicate caches and resumed chapters show the same play time as individual libraries.
- **Desktop** — Small and high-DPI windows fit the controls and footer. Resizing the Chronicle keeps the selected event in view, and off-screen rows skip text and icon rendering.
- **Desktop** — Chronicle combines simultaneous revival signals, skips unchanged cards during menu refreshes and stops treating sold shop slots as fresh rolls. New menus and rerolls stay visible.
- **In-game** — Talent rolls can still be recognized when the SDK briefly switches away from the solo hero. Buddy retries partial roster reads and refreshes held rarities after upgrades that leave the talent count unchanged.
- **CLI** — Coverage distinguishes verified Sandman slots from the hidden pool before a purchase. History and coverage resolve numbered talent upgrades using the recorded solo hero.
- **Desktop + In-game** — Run History counts both copies of a solo locked-chest pick when the key, two-Star cost, cards and opening agree. A single hero in a multiplayer session no longer implies double loot.
- **Desktop + In-game** — Recognize Beowulf’s Explosive Fire under its in-game controller name.
- **Desktop** — Early process-wide recordings split separate attempts after a confirmed restart. Complete starter menus and the equipped pick can identify heroes with shared starting talents.
- **Desktop + In-game** — A lost solo hero binding no longer substitutes projectile balances for Stars or shards. Buddy uses independently checked scene counters when available and keeps Armor from the game’s stat report.
- **CLI** — Recognize the remaining refugee scenario names in recorded dialogue outcomes.
- **Desktop + In-game** — Shylock trades invalidate stale inventory totals. Run History discounts sold Raven objects when the payment and cooldown change agree. Camp hints no longer suggest unrelated talent resets.
- **In-game** — Keep counting solo item grants and registrations when the SDK temporarily follows a projectile instead of the hero.
- **Desktop** — Run History recovers missing solo items from confirmed picks and purchases, orders talents newest first when recorded, and skips redundant “Learned” entries when rebuilding a hero.
- **Desktop + In-game** — Pied Piper's projectiles no longer cause Buddy to lose his identity and ability icons mid-chapter in solo runs.
- **In-game** — The overlay keeps the last confirmed Ultimate icon during a player tracking gap and shows verified item offers in menu order with icons when it can't rank them.
- **Desktop** — Run History hides outdated item offers and advice after a paid reroll until the recording shows the replacement cards.
- **CLI** — `choices` marks stale item offers in older recordings as `awaiting_reroll`. The regression audit still reports the original mismatch.
- **CLI** — Choice reports and regression checks now use the same solo hero recovery as Run History. Missing player data no longer looks like a Star spend or produces advice from unverified balances.
- **Desktop + In-game** — Match resumed chapters consistently in Run History and All Devices, even if a save finishes writing late. Conflicting checkpoints, restored saves and ambiguous retries stay separate.
- **Desktop + In-game** — Keep the confirmed solo hero when the game loses track of the player mid-chapter. Run History retains the last verified build and applies confirmed picks. Missing balances stay blank and matching Save & Quit checkpoints can still link to the run.
- **Installer** — Windows can remove the application and shortcuts if the original game, RSMM profile or CLI is missing. Buddy asks before leaving the mod in place.
- **Desktop** — The Windows viewer loads game icons from the folder selected during overlay setup.
- **In-game** — Windows records observed offer replacements and Star changes without requiring the experimental reroll cost probe.
- **Desktop + In-game** — Show level 10 Ultimate upgrades in offer order when the game mixes named and numbered IDs. Pied Piper no longer shows regular Virtuoso targets during upgrade selection.
- **Desktop + In-game** — Read party size and shard price modifiers from the scene. Solo locked chests can qualify for double rewards again, and the Chronicle distinguishes a party member going down from a solo down. Record shield amounts alongside the original status.
- **Desktop + In-game** — Recognize known Transfiguration forms from hero templates while waiting for the talent list. Existing inventory checks still apply.
- **Desktop + In-game** — Sun Wukong's verified inventory now carries through recognized Transfiguration forms without logging the same items as new pickups.
- **In-game** — Keep inventory tracking active through incomplete opening samples and clear stale item identities when the pool reloads. New recordings separate grant calls, distinct objects, copies and registrations.
- **CLI** — `inventory` reports saved object types and quantities separately. It only lists registered power-ups when the object IDs agree with the save.
- **Desktop** — Restored missing talent descriptions for Pied Piper and Kintarō.
- **In-game** — Match interaction outcomes to a recent target even when the game sends local success to the hero. Discard conflicting or expired requests.
- **Desktop** — Prevented chapter labels from overlapping or extending past the timeline.
- **Desktop** — Corrected oversized text and missing build details in Steam Deck Game Mode when X11 applies display scaling.

## [0.1.0] - 2026-12-18

### Added

- **In-game** — SteamOS overlay with hero stats, damage shares, and recommendations for talents, magical objects and other rewards.
- **Installer** — SteamOS installer for the viewer, Steam shortcut, library artwork and optional in-game overlay.
- **Installer** — Mod Manager ZIP and automatic discovery of Steam libraries, including games on SD cards.
- **In-game** — In-game icons from the local installation and optional screenshot copies with Buddy visible.
- **Desktop + In-game** — Automatic run recording, compressed history, and a timeline for exploring builds and combat events.
- **Desktop** — Linux and macOS viewers with controller support, favorites, SSH libraries and offline browsing.
- **Installer** — Drag-to-install disk image for Apple silicon Macs.
- **Desktop + In-game** — Opt-in chapter backups, local whole-profile recovery, and separate retention settings for runs and saves.

[Unreleased]: https://github.com/pegasd/mod-ravenswatch-buddy/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/pegasd/mod-ravenswatch-buddy/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/pegasd/mod-ravenswatch-buddy/releases/tag/v0.1.0
