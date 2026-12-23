// Reviewed against Build Maker 1.06. A pair scores once in either acquisition order.
// Keep reasons independent of which talent was just offered.
#[rustfmt::skip]
const PAIRS: &[(&str, &str, &str, &str)] = &[
    ("Aladdin", "Acrobatics", "Leaping Strike", "Vault through foes, then Dash and Attack twice"),
    ("Aladdin", "Major Enchantment", "Spinning Strikes", "Pause Attacks to recharge before catching blades"),
    ("Aladdin", "Aerial Catch", "Healing Blades", "Catch blades in midair to heal nearby heroes"),
    ("Aladdin", "Acrobatics", "Dream Scimitars", "Fuel shard-earning attacks with Defense"),
    ("Aladdin", "Acrobatics", "Enchanted Jinn", "Pass through enemies to fuel Power crits"),
    ("Aladdin", "Acrobatics", "Shard Blades", "Jump through foes to empower blades"),
    ("Aladdin", "Acrobatics", "Spinning Strikes", "Build Enchantment for twice as many spins"),
    ("Aladdin", "Aerial Catch", "Spectral Blades", "Catch blades in the air for a flurry"),
    ("Aladdin", "Aerial Catch", "Spinning Strikes", "Catch the blades and spin on landing"),
    ("Aladdin", "Jinn's Might", "Jinn's Fury", "Land three strikes with charged Power"),
    ("Aladdin", "Leaping Strike", "Major Enchantment", "Charge between double strikes after Dash"),
    ("Aladdin", "Major Enchantment", "Dream Scimitars", "Recharge between shard-earning attacks"),
    ("Aladdin", "Major Enchantment", "Enchanted Jinn", "Charge Enchantment between Power strikes"),
    ("Aladdin", "Major Enchantment", "Shard Blades", "Recharge between empowered attacks"),
    ("Beowulf", "Breath of Fire", "Furnace", "Keep finisher burns ticking longer"),
    ("Beowulf", "Fire Wings", "Furnace", "Extend the burn from Trait"),
    ("Beowulf", "Draconic Binds", "Blademaster", "Finish the quest for more frequent Attack crits"),
    ("Beowulf", "Blazing Runes", "Breath of Fire", "Ignite with finishers for more crits"),
    ("Beowulf", "Double Shock", "Eruption", "Two shockwaves with explosive ends"),
    ("Beowulf", "Explosive Fire", "Breath of Fire", "Ignite with Attack finishers to set up explosions"),
    ("Beowulf", "Explosive Fire", "Fire Wings", "Ignite nearby targets for chain explosions"),
    ("Beowulf", "Explosive Fire", "Furnace", "Keep Ignite burning longer for more explosions"),
    ("Beowulf", "Fiery Slash", "Blazing Runes", "Dash into an Ignite opener for crits"),
    ("Beowulf", "Fiery Slash", "Explosive Fire", "Dash then Attack to start chain explosions"),
    ("Beowulf", "Fiery Slash", "Furnace", "Keep Dash attack burns ticking longer"),
    ("Beowulf", "Fire Wings", "Blazing Runes", "Trait sets up Attack and Special crits"),
    ("Beowulf", "Rampart", "Sparkling Shield", "Blocking builds armor and returns damage"),
    ("Beowulf", "Shield Charge", "Runes of War", "Charge through enemies to spawn runes"),
    ("Carmilla", "Furious Tempest", "Puncture", "Dash through foes to fuel a longer Power"),
    ("Carmilla", "Injection", "Victimization", "Mark the bite target before the blast"),
    ("Carmilla", "Puncture", "Cruel Strike", "Dash through foes for Blood and a finisher"),
    ("Carmilla", "Bat Master", "Aggressive Flock", "Deal damage while holding Defense"),
    ("Carmilla", "Blood Rage", "Furious Tempest", "Hold Power to build damage before detonation"),
    ("Carmilla", "Blood Reserve", "Furious Tempest", "More Blood to sustain a long Power channel"),
    ("Carmilla", "Dispersion", "Flesh Rip", "Follow Defense with Power on bleeding foes"),
    ("Carmilla", "Dispersion", "Sadism", "Bats apply Bleed for stronger crits"),
    ("Carmilla", "Flesh Rip", "Sadism", "Power crits harder and more often on Bleed"),
    ("Carmilla", "Life Essence", "Go for the Throat", "Start bites farther away to secure quest kills"),
    ("Carmilla", "Razor Claws", "Flesh Rip", "Attack first for Power crits on Bleed"),
    ("Carmilla", "Razor Claws", "Sadism", "Attack applies Bleed for stronger crits"),
    ("Geppetto", "Twin Dummies", "Explosive Builds", "Twin dummies can trigger two blasts"),
    ("Geppetto", "Unstable Cores", "Flux Capacitor", "With Shield, hit several unstable cores at once"),
    ("Geppetto", "Large Family", "Explosive Builds", "Faster Trait cooldown for more build blasts"),
    ("Geppetto", "Clockwork Medicine", "Fireworks", "Dummy regeneration fuels missiles"),
    ("Geppetto", "Dummyball", "Large Family", "Make room for another active dummy"),
    ("Geppetto", "Large Family", "Family Meeting", "Keep three dummies up for attack speed"),
    ("Geppetto", "Large Family", "Heart Ties", "More active dummies grant more armor"),
    ("Geppetto", "Twin Dummies", "Family Meeting", "Reach three dummies faster for attack speed"),
    ("Geppetto", "Twin Dummies", "Large Family", "Make room for another active dummy"),
    ("Geppetto", "Unstable Cores", "Mourning Rage", "Destroyed dummies grant Strength"),
    ("Juliet", "Double Tap", "Longshot", "Hold Power at range to boost both shots"),
    ("Juliet", "Hot Shots", "Shadow Round", "Follow a perfect shot with burning attacks"),
    ("Juliet", "Kiss the Groom", "Overflowing Passion", "Land Special to heal and progress the quest"),
    ("Juliet", "Blind Shots", "Bullet Ballet", "Extra Defense shots can ricochet"),
    ("Juliet", "Volcanic Shots", "Defensive Reload", "Use Defense to reload your next burst"),
    ("Juliet", "Volcanic Shots", "Hot Shots", "Power → Dash → burning Attack burst"),
    ("Juliet", "Volcanic Shots", "Large Chambers", "More ammo for three-ammo bursts"),
    ("Juliet", "Volcanic Shots", "Lucky Shot", "More shots give more chances to fire Power"),
    ("Kintaro", "Bold Strike", "Forest Spirits", "Block with the finisher to summon spirits"),
    ("Kintaro", "Power Charge", "Skewer", "Charge Power for crits through packed enemies"),
    ("Kintaro", "Crushing Combo", "Energy Discharge", "On foot, discharge with Power then Special"),
    ("Kintaro", "Bold Strike", "Deafening Cry", "On foot, apply Vulnerable before the finisher"),
    ("Kintaro", "Bold Strike", "Energy Discharge", "On foot, discharge on Defense then Attack"),
    ("Kintaro", "Raijin Axe", "Bold Strike", "Cancel Defense into a finisher after the quest"),
    ("Kintaro", "Raijin Axe", "Frenzy", "Faster attacks reach lightning finishers sooner"),
    ("Kintaro", "Strong-Willed", "Berserk", "Turn internal damage into extra DMG"),
    ("Kintaro", "Unchained Beast", "Targeted Bite", "More Kuma attacks give more chances to bite"),
    ("Melusine", "Submerging Attack", "Wisp Surge", "Special speeds up Attack stacks in Sing Stance"),
    ("Melusine", "Underwater Predation", "Water Communion", "Dive through foes, then cast Special again"),
    ("Melusine", "Sea Dance", "Submerging Attack", "Dodge by teleporting to preserve Attack stacks"),
    ("Melusine", "Backwash", "Waterlogging", "Aim returning waves through the wisp"),
    ("Melusine", "Deep Beat", "Wisp Surge", "Use Special to trigger Deep Beat faster"),
    ("Melusine", "Enduring Wisp", "Wisp Surge", "Special speeds up autonomous wisp attacks"),
    ("Melusine", "Power Dive", "Aftershock", "Dive to trigger Power and a delayed repeat"),
    ("Melusine", "Power Dive", "Freezing Splash", "Dive to trigger a chilling Power"),
    ("Melusine", "Power Dive", "Geyser", "Dive at close range for center damage"),
    ("Melusine", "Spring Water", "Backwash", "Returning waves give more chances to heal"),
    ("Melusine", "Spring Water", "Tidal Wave", "Wider waves make healing hits easier"),
    ("Melusine", "Water Communion", "Backwash", "Reset Special for more returning waves"),
    ("Melusine", "Water Communion", "Wisp Surge", "Reset Special to refresh attack speed"),
    ("Melusine", "Waterlogging", "Wisp Surge", "Fire charged wisp attacks faster"),
    ("Merlin", "Arcanic Rune", "Holy Fire", "Arcane hits fuel a stronger Light Nova"),
    ("Merlin", "Sacred Strike", "Fire Barrage", "Land the finisher before Fireball for extra missiles"),
    ("Merlin", "Wild Magic", "Sacred Strike", "Nature → Sacred → Attack for a thorn finisher"),
    ("Merlin", "Arcanic Rune", "Fire Barrage", "Arcane hits fuel extra Fireball missiles"),
    ("Merlin", "Freezing Stones", "Elemental Affinity", "Gain critical chance against affected enemies"),
    ("Merlin", "Grace of Heaven", "Celestial Wrath", "Sacred spells recharge Trait lightning"),
    ("Merlin", "Holy Fire", "Elemental Affinity", "Gain critical chance against affected enemies"),
    ("Merlin", "Runic Might", "Arcanic Rune", "Special hits supply Potency for the quest"),
    ("Merlin", "Sacred Strike", "Grace of Heaven", "Sacred spells ready finishers and Trait"),
    ("Pied Piper", "Horde", "Explosive Rats", "A larger swarm can trigger more death blasts"),
    ("Pied Piper", "Invasive Blast", "Leeching Charm", "Defense spawns rats to build healing hits"),
    ("Pied Piper", "Extra Measure", "Ghost Notes", "Extra Power waves feed Ghost Notes"),
    ("Pied Piper", "Chorus", "Low Notes", "Special fires larger Attack notes"),
    ("Pied Piper", "Extra Measure", "Quintuplets", "Defense sets up extra five-note waves"),
    ("Pied Piper", "Freezing Trap", "Acoustic Pulses", "Deal damage inside the Chill zone"),
    ("Pied Piper", "Freezing Trap", "Sforzando", "Pull enemies into the Chill zone"),
    ("Pied Piper", "Horde", "Giant Rats", "Your larger swarm can weaken more enemies"),
    ("Pied Piper", "Horde", "Leeching Charm", "More rats can reach the healing hit count"),
    ("Pied Piper", "Horde", "Stimulant Vibes", "Send the larger swarm into Special"),
    ("Pied Piper", "Invasive Blast", "Explosive Rats", "Defense spawns rats that explode on death"),
    ("Pied Piper", "Invasive Blast", "Stimulant Vibes", "Spawn rats inside Special for extra damage"),
    ("Pied Piper", "Sforzando", "Explosive Blast", "Special pulls foes into a damaging Defense"),
    ("Pied Piper", "Sforzando", "Invasive Blast", "Special pulls foes in and spawns rats"),
    ("Pied Piper", "Sforzando", "Perfect Harmony", "Pull enemies together for Defense healing"),
    ("Romeo", "Panache", "Broad Stroke", "Dash then Attack to build Panache"),
    ("Romeo", "Floral Dodge", "Bursting Bloom", "Defense plants another Rose for petal bursts"),
    ("Romeo", "Secret Weapon", "Selfless Defender", "Block to gain Shield and advance the quest"),
    ("Romeo", "Floral Dodge", "Healing Rose", "Defense creates another healing Rose"),
    ("Romeo", "Floral Dodge", "Thorny Rose", "Defense creates another Rose for thorns"),
    ("Romeo", "Kiss the Bride", "Burning Kiss", "A wider Special helps land quest hits"),
    ("Romeo", "Panache", "Relentless Assaults", "Follow Power with Ripost to build Panache"),
    ("Scarlet", "Double Strike", "Fan of Spikes", "Dash then Attack to fuel the next volley"),
    ("Scarlet", "Murderous Intent", "Fan of Spikes", "Defense supplies points for spike volleys"),
    ("Scarlet", "Murderous Intent", "On the Hunt", "Defense marks a target and fills Combo Points"),
    ("Scarlet", "Devourer", "Energy", "Store more combo points for Power finishers"),
    ("Scarlet", "Distant Explosions", "Pulverize", "Spend a combo point on a stronger blast"),
    ("Scarlet", "Distant Explosions", "Pyromania", "Ignite enemies with your long-range Special"),
    ("Scarlet", "Double Strike", "Savagery", "Dash then Attack to refresh Savagery"),
    ("Scarlet", "Energy", "Adrenaline", "Spend more points for healing or speed"),
    ("Scarlet", "Energy", "Evisceration", "Spend more combo points for more Bleed"),
    ("Scarlet", "Murderous Intent", "Evisceration", "Defense fuels a three-point Bleed finisher"),
    ("Scarlet", "Murderous Intent", "Explosive Rush", "Defense supplies the three points for Power"),
    ("Scarlet", "Murderous Intent", "Pulverize", "Spend a Defense combo point on Special"),
    ("Scarlet", "Murderous Intent", "Savagery", "Gain three combo points to build Savagery"),
    ("Sun Wukong", "Resonance", "Fiery Dragon", "End Special in Yang to ignite nearby foes"),
    ("Sun Wukong", "Resonance", "Frost Tiger", "End Special in Yin to chill nearby foes"),
    ("Sun Wukong", "Way of Awakening", "Divine Palm", "Time blocks for stance effects while charging Awakening"),
    ("Sun Wukong", "Airbender", "Focused Strikes", "Direct extra Power hits at one target"),
    ("Sun Wukong", "Airbender", "Thundercloud", "Extra Power hits trigger lightning"),
    ("Sun Wukong", "Ringing Beads", "Stick Twirl", "Dash then strike rapidly during Special"),
    ("Sun Wukong", "Stone Monkey", "Divine Palm", "Perfect blocks add healing or area damage"),
    ("Sun Wukong", "Stone Monkey", "One-Inch Punch", "Follow successful blocks with an Attack"),
    ("Sun Wukong", "Supreme Polarity", "Resonance", "Special refreshes stance activation effects"),
    ("The Snow Queen", "Flurry of Shards", "Ice Spray", "Hold Special for more sprays on chilled foes"),
    ("The Snow Queen", "Frostbite", "Ice Spray", "Boost Special against chilled foes"),
    ("The Snow Queen", "Frostbite", "Pirouette", "Spin through chilled foes for extra damage"),
    ("The Snow Queen", "Dual Lances", "Strafe", "Defense fires successive double lances"),
    ("The Snow Queen", "Dual Lances", "Windy Lances", "Guide both short-range lances toward targets"),
    ("The Snow Queen", "Lance Burst", "Windy Lances", "Trait fires homing lances"),
    ("The Snow Queen", "Rupture", "Radiant Crown", "Extra Trait charge for more Shatters"),
    ("The Snow Queen", "Rupture", "Shattering Blast", "Boost Shatter damage after building Chill"),
    ("The Snow Queen", "Shattering Blast", "Radiant Crown", "Power Shatters hit harder"),
    ("The Snow Queen", "Windy Lances", "Strafe", "Guide the lances fired during Defense"),
];

pub(super) fn find(hero: &str, held: &str, card: &str) -> Option<&'static str> {
    PAIRS.iter().find_map(|&(h, a, b, reason)| {
        (h == hero && ((a == held && b == card) || (b == held && a == card))).then_some(reason)
    })
}

#[test]
fn pairs_use_real_hero_scoped_talents() {
    let mut seen = std::collections::HashSet::new();
    for &(hero, a, b, _) in PAIRS {
        let roster = &super::HEROES
            .iter()
            .find(|h| h.name == hero)
            .unwrap()
            .talents;
        for name in [a, b] {
            assert!(
                roster
                    .iter()
                    .any(|t| t.name == name && t.stage <= 1 && t.partner.is_none()),
                "{hero} {name}"
            );
        }
        assert!(
            roster
                .iter()
                .any(|t| (t.name == a || t.name == b) && t.stage == 1)
        );
        assert!(a != b && seen.insert((hero, a.min(b), a.max(b))));
    }
}

#[test]
fn each_legal_order_reaches_the_live_talent_scorer() {
    use serde_json::json;
    for &(hero, a, b, reason) in PAIRS {
        let h = super::HEROES.iter().find(|h| h.name == hero).unwrap();
        let talent = |name| h.talents.iter().find(|t| t.name == name).unwrap();
        for (held, offered) in [(talent(a), talent(b)), (talent(b), talent(a))] {
            if offered.stage == 0 {
                continue;
            }
            let other = h
                .talents
                .iter()
                .find(|t| {
                    t.stage == 1 && t.rank == 1 && t.partner.is_none() && t.name != a && t.name != b
                })
                .unwrap();
            let mut row = json!({"hero_name":hero,"hero_rank":held.rank.max(offered.rank),"skill_menu":1,
                "held_talents":held.key,"offer_count":2,"offer_1":offered.key,"offer_2":other.key,
                "offer_tier_1":0,"offer_tier_2":0});
            let cards = super::ranked_offers(h, row.as_object().unwrap())
                .unwrap()
                .cards;
            assert!(
                cards
                    .iter()
                    .any(|(_, t, why)| t.name == offered.name && why == reason),
                "{hero} {a} {b}"
            );
            if offered.rank > held.rank {
                row["hero_rank"] = json!(offered.rank - 1);
                assert!(
                    super::ranked_offers(h, row.as_object().unwrap()).is_none(),
                    "{hero} {} is locked",
                    offered.name
                );
            }
        }
    }
}

#[test]
fn wukong_chain_respects_unlocks_and_duplicate_signals() {
    use serde_json::json;
    let mut r = json!({"hero_name":"Sun Wukong","hero_rank":7,"skill_menu":1,
        "held_talents":"PowerExtraTargets","offer_count":2,
        "offer_1":"PowerHold","offer_2":"PowerLightning","offer_tier_1":1,"offer_tier_2":0});
    let advise = |r: &serde_json::Value| crate::coach::recommend(r.as_object().unwrap());
    let pick = advise(&r).unwrap();
    assert!(pick.title.contains("Focused Strikes"));
    r["held_talents"] = json!("PowerExtraTargets|PowerExtraTargets");
    assert_eq!(advise(&r), Some(pick));
    r["hero_rank"] = json!(6);
    assert!(advise(&r).is_none());
}

#[test]
fn moonstone_breaks_a_tie_without_using_partial_inventory() {
    use serde_json::json;
    let mut r = json!({"hero_name":"Juliet","hero_rank":9,"skill_menu":1,
        "held_talents":"AttackBurst","offer_count":2,"offer_1":"DefenseRicochet",
        "offer_2":"AttackCloseCombat","offer_tier_1":0,"offer_tier_2":0});
    let advise = |r: &serde_json::Value| crate::coach::recommend(r.as_object().unwrap());
    assert!(advise(&r).is_none());
    r["active_items"] = json!("Defense_To_Damage");
    let pick = advise(&r).unwrap();
    assert!(pick.title.contains("Bullet Ballet") && pick.detail.contains("Moonstone"));
    r["grant_totals"] = json!("Defense_To_Damage=1");
    crate::grants::annotate(r.as_object_mut().unwrap());
    assert!(advise(&r).is_none());
}

#[test]
fn explicit_roles_and_statuses_use_known_values() {
    for h in super::HEROES.iter() {
        for t in &h.talents {
            for list in [&t.casts, &t.damage].into_iter().flatten() {
                for role in list {
                    assert!(
                        matches!(
                            role.as_str(),
                            "Power"
                                | "Attack"
                                | "Special"
                                | "Defense"
                                | "Dash"
                                | "Trait"
                                | "Ultimate"
                        ),
                        "{} {role}",
                        t.name
                    );
                }
            }
            for status in &t.applies {
                assert!(
                    matches!(
                        status.as_str(),
                        "Bleed" | "Chill" | "Ignite" | "Vulnerable" | "Weak"
                    ),
                    "{} {status}",
                    t.name
                );
            }
        }
    }
}

#[test]
fn pearl_values_new_statuses_only_after_the_set_is_complete() {
    use serde_json::json;
    let mut r = json!({"hero_name":"Juliet","hero_rank":9,"skill_menu":1,
        "offer_count":2,"offer_1":"PowerVulnerable","offer_2":"AttackCloseCombat",
        "offer_tier_1":0,"offer_tier_2":1,"item_stacks":{"Primary_Gain_Charge":2}});
    let pick = |r: &serde_json::Value| crate::coach::recommend(r.as_object().unwrap()).unwrap();
    assert!(pick(&r).title.contains("Knockout"));
    r["completed_melodies"] = json!("Lucky_Hans_Melody");
    assert!(pick(&r).detail.contains("Flaming Pearl"));
    r["active_items"] = json!("Dash_Apply_Vulnerable");
    assert!(pick(&r).title.contains("Knockout"));
}

#[test]
fn casts_and_scaling_change_inventory_support_for_offers() {
    use serde_json::json;
    let mut r = json!({"hero_name":"Melusine","hero_rank":9,"offer_count":2,
        "offer_1":"DefensePower","offer_2":"PowerCore","offer_tier_1":0,"offer_tier_2":0});
    let cards = |r: &serde_json::Value| {
        let row = r.as_object().unwrap();
        super::ranked_offers(super::identify(row).unwrap(), row)
            .unwrap()
            .cards
    };
    r["active_items"] = json!("Damage_Power");
    let scored = cards(&r);
    assert_eq!(scored[0].0, scored[1].0);
    r["active_items"] = json!("Reduce_Primary_CD");
    assert_eq!(cards(&r)[0].1.name, "Aftershock");
    r["active_items"] = json!("Reduce_Defensive_CD");
    assert_eq!(cards(&r)[0].1.name, "Power Dive");
}
