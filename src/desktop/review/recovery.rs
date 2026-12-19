use super::*;

// Display-only evidence from a confirmed solo hero. Never feed estimated
// stacks into scoring, checkpoint verification or the live inventory.
#[derive(Default)]
pub(super) struct Build {
    known: Row,
    serial: u64,
    pickups: pickups::Pickups,
    newest: Vec<String>,
}

impl Build {
    pub fn update(&mut self, row: &mut Row) {
        if num(row, "hero_count") != Some(1)
            || num(row, "game_session_size") != Some(1)
            || row.contains_key("party_rows")
            || row.contains_key("hero_unresolved")
        {
            *self = Self::default();
            return;
        }
        let lost = row.get("hero_binding_lost") == Some(&Value::Bool(true));
        // A chapter can start several samples before its first controller scan.
        let opening = !row.contains_key("hero_name")
            && num(row, "combat_run")
                .is_some_and(|run| run > 0 && Some(run) == num(&self.known, "combat_run"))
            && num(&self.known, "chapter")
                .is_some_and(|ch| ch.checked_add(1) == num(row, "chapter"));
        if opening {
            for key in ["hero_name", "hero_rank", "held_talents", "talent_tiers"] {
                if let Some(value) = self.known.get(key) {
                    row.insert(key.into(), value.clone());
                }
            }
        } else if !lost {
            self.known.clear();
            if !row.contains_key("hero_name") || !row.contains_key("hp") {
                return;
            }
            for key in [
                "chapter",
                "combat_run",
                "hero_name",
                "hero_rank",
                "held_talents",
                "talent_tiers",
                "checkpoint_damage",
                "checkpoint_play_ms",
            ] {
                if let Some(value) = row.get(key) {
                    self.known.insert(key.into(), value.clone());
                }
            }
        } else if self.known.is_empty() || self.known.get("hero_name") != row.get("hero_name") {
            return;
        }
        for i in 1..=12 {
            let Some(serial) = num(row, &format!("choice_{i}_serial")) else {
                continue;
            };
            if serial <= self.serial {
                continue;
            }
            self.serial = serial;
            let field = |key| text(row, &format!("choice_{i}_{key}"));
            match field("event") {
                "skill_selected" => {
                    let id = field("skill_name");
                    if let Some(name) = heroes::display(row, id)
                        && !self.newest.iter().any(|n| n == name)
                    {
                        self.newest.insert(0, name.to_owned());
                    }
                    if lost {
                        let rarity = if num(row, &format!("choice_{i}_skill_tier")) == Some(2) {
                            "Ultimate"
                        } else {
                            field("skill_rarity")
                        };
                        self.talent(row, id, rarity, true);
                    }
                }
                "object_selected" => self.pickups.choice(row, i, field("object_name")),
                "sandman_buy" => {
                    let id = field("article_name");
                    if lost && id.starts_with("SkillController") {
                        self.talent(row, id, field("article_rarity"), false);
                    } else {
                        self.pickups.choice(row, i, id);
                    }
                }
                "event_end"
                    if field("type") == "refugee"
                        && field("event_name") == "Refugee_Scenario_Old_Man_2"
                        && field("status") == "success" =>
                {
                    self.pickups.sale(row, i)
                }
                "gameplay:RESET_SKILLS" => {
                    self.newest.clear();
                    if lost {
                        self.known.remove("held_talents");
                        self.known.remove("talent_tiers");
                    }
                }
                event if event.starts_with("gameplay:REMOVE_") && event.contains("OBJECT") => {
                    self.pickups.removal();
                }
                _ => {}
            }
        }
        if lost {
            for key in [
                "held_talents",
                "talent_tiers",
                "checkpoint_damage",
                "checkpoint_play_ms",
            ] {
                if let Some(value) = self.known.get(key) {
                    row.entry(key).or_insert_with(|| value.clone());
                }
            }
        }
        self.pickups.update(row);
        // Scans are alphabetized. Preserve the order of an unknown opening
        // group and prepend newly seen talents when no selection was recorded.
        let mut added = Vec::new();
        for (name, _) in talents(row) {
            if !self.newest.contains(&name) {
                added.push(name);
            }
        }
        self.newest.splice(0..0, added);
        reorder(row, |name| {
            self.newest
                .iter()
                .position(|n| n == name)
                .unwrap_or(usize::MAX)
        });
    }

    fn talent(&mut self, row: &Row, id: &str, rarity: &str, selected: bool) {
        let Some(name) = heroes::display(row, id) else {
            return;
        };
        let Some(tier) = ["Common", "Rare", "Epic", "Legendary", "Ultimate"]
            .iter()
            .position(|&v| v == rarity)
        else {
            return;
        };
        let held = text(&self.known, "held_talents");
        // Sandman may use a numbered alias for an equipped controller.
        let key = if let Some(key) = held
            .split('|')
            .map(str::trim)
            .find(|s| heroes::display(row, s) == Some(name))
        {
            if selected {
                return;
            }
            key
        } else if selected {
            let next = if held.is_empty() {
                id.to_owned()
            } else {
                format!("{held} | {id}")
            };
            self.known.insert("held_talents".into(), next.into());
            id
        } else {
            return;
        };
        let mut tiers: Vec<_> = text(&self.known, "talent_tiers")
            .split('|')
            .map(str::trim)
            .filter(|s| s.split_once('=').is_some_and(|(k, _)| k != key))
            .collect();
        let upgraded = format!("{key}={tier}");
        tiers.push(&upgraded);
        self.known
            .insert("talent_tiers".into(), tiers.join(" | ").into());
    }
}

pub(super) fn resume_order(row: &mut Row, prior: &[(String, String)]) {
    reorder(row, |name| {
        prior
            .iter()
            .position(|(n, _)| n == name)
            .map_or(0, |i| i + 1)
    });
}

fn reorder(row: &mut Row, rank: impl Fn(&str) -> usize) {
    let held = text(row, "held_talents");
    if !held.contains('|') {
        return;
    }
    let mut ids: Vec<_> = held.split('|').map(str::trim).collect();
    ids.sort_by_cached_key(|id| rank(heroes::display(row, id).unwrap_or(id)));
    row.insert("held_talents".into(), ids.join(" | ").into());
}
