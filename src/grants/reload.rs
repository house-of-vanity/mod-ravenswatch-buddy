use super::{Row, parse, publish};
use crate::inventory::probe::{self, Probe};

// A resumed save omits previously consumed services. We cannot predict how
// many components the game will register when it loads the next chapter.
#[derive(Default)]
pub(crate) struct Reload(Option<Anchor>);

struct Anchor {
    identity: Row,
    grants: String,
    offset: Option<u64>,
    confirmed: bool,
}

impl Reload {
    pub fn observe(&mut self, row: &mut Row) {
        let previous = self.0.take();
        self.0 = Self::track(previous, row);
    }

    fn track(previous: Option<Anchor>, row: &mut Row) -> Option<Anchor> {
        let number = |k| row.get(k)?.as_u64();
        if row.get("grant_history")? != "resumed"
            || row.get("grant_observer")? != true
            || number("grant_unresolved")? != 0
            || number("combat_run")? == 0
            || number("hero_count")? != 1
            || number("game_session_size")? != 1
            || crate::coach::party(row)
            || [
                "hero_binding_lost",
                "transformed_hero",
                "hero_unresolved",
                "chapter_registrations",
            ]
            .iter()
            .any(|k| row.contains_key(*k))
            || number("item_registrations_unknown")? != 0
            || number("item_registrations_flagged")? != number("item_registrations")?
        {
            return None;
        }
        let chapter = number("chapter")?;
        let resumed = number("resume_chapter")?;
        let totals = row.get("grant_totals")?.as_str()?;
        let keys = [
            "combat_run",
            "hero_name",
            "resume_chapter",
            "resume_level",
            "resume_shards",
            "checkpoint_items",
        ];
        if chapter == resumed && row.get("inventory_status")? == "reconciled" {
            if let Some(anchor) = previous.as_ref()
                && anchor.grants == totals
                && anchor.offset.is_none()
                && keys.iter().all(|k| row.get(*k) == anchor.identity.get(*k))
            {
                return previous;
            }
            return Some(Anchor {
                identity: keys
                    .into_iter()
                    .map(|k| Some((k.into(), row.get(k)?.clone())))
                    .collect::<Option<Row>>()?,
                grants: totals.into(),
                offset: None,
                confirmed: false,
            });
        }
        let mut anchor = previous?;
        if resumed.checked_add(1)? != chapter
            || row.get("inventory_status")? != "registration_mismatch"
            || keys.iter().any(|k| row.get(*k) != anchor.identity.get(*k))
            || (anchor.offset.is_none() && anchor.grants != totals)
        {
            return None;
        }
        let grants = parse(row).ok()?;
        let extra = number("item_registrations")?.checked_sub(grants.total)?;
        if extra == 0
            || (anchor.offset.is_none() && extra < grants.stacks.len() as u64)
            || grants.stacks.contains_key("Destroy_Legendary_To_Damage")
            || *anchor.offset.get_or_insert(extra) != extra
        {
            return None;
        }
        match probe::read(row) {
            Some(sample)
                if sample.agrees(&grants.stacks) && grants.stacks.values().any(|&n| n > 1) =>
            {
                anchor.confirmed = true;
                publish(row, "reconciled", &grants.stacks);
            }
            None if !anchor.confirmed => (),
            None | Some(Probe::State("pending" | "changed")) => {
                row.insert("inventory_status".into(), "reload_pending".into());
            }
            _ => return None,
        }
        Some(anchor)
    }
}

#[cfg(test)]
mod tests {
    use crate::heroes::Player;
    use serde_json::{Value, json};

    fn resumed() -> Value {
        json!({"hero_name":"Geppetto","combat_run":2,"chapter":1,"level":7,
            "hero_count":1,"game_session_size":1,"grant_history":"resumed","grant_observer":true,
            "checkpoint_items":{"Damage_Attack":1},"resume_chapter":1,"resume_level":5,
            "resume_shards":80,"grant_unresolved":0,"grant_totals":"Damage_Attack=1|Damage_Power=1",
            "item_registrations":2,"item_registrations_flagged":2,"item_registrations_unknown":0,
            "inventory_probe_status":"sampled","inventory_probe":"Damage_Power=1|Damage_Attack=2"})
    }

    fn observe(player: &mut Player, mut row: Value) -> Value {
        player.reconcile(row.as_object_mut().unwrap());
        row
    }

    fn reload() -> Value {
        let mut row = resumed();
        row["chapter"] = 2.into();
        row["item_registrations"] = 5.into();
        row["item_registrations_flagged"] = 5.into();
        row
    }

    #[test]
    fn only_a_witnessed_reload_and_current_stacks_confirm_an_offset() {
        let mut player = Player::default();
        assert_eq!(
            observe(&mut player, reload())["inventory_status"],
            "registration_mismatch"
        );
        assert_eq!(
            observe(&mut player, resumed())["inventory_status"],
            "reconciled"
        );
        player.gap(&crate::Snapshot::Inactive);
        let mut pending = reload();
        pending["inventory_probe_status"] = "pending".into();
        let held = observe(&mut player, pending);
        assert!(held.get("item_stacks").is_none());
        assert_eq!(held["inventory_status"], "reload_pending");
        let restored = observe(&mut player, reload());
        assert_eq!(
            restored["item_stacks"],
            json!({"Damage_Attack":2,"Damage_Power":1})
        );
        assert_eq!(restored["item_registrations"], 5);
        let mut next = reload();
        next["grant_totals"] = "Damage_Attack=2|Damage_Power=1".into();
        next["inventory_probe"] = "Damage_Attack=3|Damage_Power=1".into();
        next["item_registrations"] = 6.into();
        next["item_registrations_flagged"] = 6.into();
        assert_eq!(
            observe(&mut player, next.clone())["item_stacks"]["Damage_Attack"],
            3
        );
        next["item_registrations"] = 7.into();
        next["item_registrations_flagged"] = 7.into();
        assert_eq!(
            observe(&mut player, next)["inventory_status"],
            "registration_mismatch"
        );
    }

    #[test]
    fn do_not_recover_changed_or_ambiguous_evidence() {
        for (key, value) in [
            ("game_session_size", json!(2)),
            ("combat_run", json!(3)),
            ("hero_name", json!("Merlin")),
            ("resume_level", json!(6)),
            ("grant_unresolved", json!(1)),
            ("transformed_hero", json!("Kintaro")),
            ("item_registrations_flagged", json!(4)),
            ("item_registrations_unknown", json!(1)),
            ("inventory_probe", json!("Damage_Attack=1|Damage_Power=1")),
            ("inventory_probe", json!("Damage_Attack=2|Damage_Power=?")),
            (
                "grant_totals",
                json!("Damage_Power=1|Damage_Attack=1|Power_Up_Critical_Chance=1"),
            ),
        ] {
            let mut player = Player::default();
            observe(&mut player, resumed());
            let mut row = reload();
            row[key] = value;
            let bad = observe(&mut player, row);
            assert!(bad.get("item_stacks").is_none(), "{key}");
            assert!(
                observe(&mut player, reload()).get("item_stacks").is_none(),
                "{key}"
            );
        }
    }
}
