use super::*;

// Never carry a selection by damage rank or across a controller reset.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Member {
    chapter: Option<u64>,
    epoch: Option<u64>,
    slot: Option<u64>,
    identity: String,
}

impl Frame {
    pub(crate) fn member(&self, index: usize) -> Option<Member> {
        if index == 0 {
            return None;
        }
        let p = self.row(index)?;
        let slot = num(p, "slot");
        Some(Member {
            chapter: num(&self.party[0], "chapter"),
            epoch: num(p, "epoch"),
            slot,
            identity: if slot.is_some() {
                String::new()
            } else {
                hero(p).to_owned()
            },
        })
    }

    pub(crate) fn selected(&self, selected: Option<&Member>) -> usize {
        let Some(key) = selected else { return 0 };
        let mut matches = (1..self.party.len()).filter(|&i| self.member(i).as_ref() == Some(key));
        match (matches.next(), matches.next()) {
            (Some(i), None) => i,
            _ => 0,
        }
    }
}

pub(super) fn observations(rows: &mut Vec<Row>) {
    if !rows[0].contains_key("party_1_label") {
        return;
    }
    for i in 1..=3 {
        let prefix = format!("party_{i}_");
        let mut peer: Row = rows[0]
            .iter()
            .filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_owned(), v.clone())))
            .collect();
        if peer.remove("label").is_none() {
            continue;
        }
        // Older files stored the SDK's guessed player label here.
        let name = crate::party::matched_pick(&rows[0], i)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Ally {i}"));
        peer.insert("hero_name".into(), name.into());
        peer.insert("peer_partial".into(), true.into());
        rows.push(peer);
    }
}

// A teammate's first hit can fall between the last sample and the score page.
// Slots are valid only within one map. Never join these rows by damage rank.
pub(super) fn finish(rows: &mut Arc<[Row]>, result: &Row) {
    let local = &rows[0];
    let Some(run) = num(local, "combat_run").filter(|&n| n > 0) else {
        return;
    };
    let Some(epoch) =
        num(local, "party_epoch").or_else(|| rows.get(1).and_then(|p| num(p, "epoch")))
    else {
        return;
    };
    if num(result, "final_run") != Some(run)
        || (result.contains_key("final_party_epoch")
            && num(result, "final_party_epoch") != Some(epoch))
        || rows[1..].iter().any(|p| {
            p.get("peer_partial") != Some(&Value::Bool(true)) || num(p, "epoch") != Some(epoch)
        })
    {
        return;
    }
    let limit = crate::party::size(local).unwrap_or(rows.len());
    for i in 1..=3 {
        let prefix = format!("final_party_{i}_");
        let Some(slot) = num(result, &format!("{prefix}slot")).filter(|s| (1..=4).contains(s))
        else {
            continue;
        };
        if num(result, &format!("{prefix}epoch")) != Some(epoch)
            || (1..=3)
                .any(|j| i != j && num(result, &format!("final_party_{j}_slot")) == Some(slot))
        {
            continue;
        }
        let mut matches = (1..rows.len()).filter(|&j| num(&rows[j], "slot") == Some(slot));
        let existing = matches.next();
        if matches.next().is_some() || (existing.is_none() && rows.len() >= limit) {
            continue;
        }
        let mut fresh = Row::new();
        let p = match existing {
            Some(j) => &mut Arc::make_mut(rows)[j],
            None => &mut fresh,
        };
        let mut marker = Row::new();
        marker.insert("final_run".into(), result["final_run"].clone());
        p.insert("combat_run".into(), result["final_run"].clone());
        for (k, v) in result {
            if let Some(key) = k.strip_prefix(&prefix) {
                let key = key
                    .strip_prefix("enemy_")
                    .filter(|k| k.starts_with("damage_"))
                    .unwrap_or(key);
                marker.insert(format!("final_{key}"), v.clone());
            }
        }
        combat::apply_final(p, &marker);
        for key in ["enemy_hits", "enemy_kills"] {
            if let Some(n) = num(&marker, &format!("final_{key}"))
                && n >= num(p, key).unwrap_or_default()
            {
                p.insert(key.into(), n.into());
            }
        }

        if existing.is_none()
            && combat::KINDS.iter().any(|kind| {
                fresh
                    .get(&format!("enemy_damage_{kind}"))
                    .and_then(Value::as_f64)
                    .is_some_and(|v| v > 0.)
            })
        {
            fresh.insert("peer_partial".into(), true.into());
            fresh.insert("hero_name".into(), format!("Ally {}", rows.len()).into());
            fresh.insert("epoch".into(), epoch.into());
            fresh.insert("slot".into(), slot.into());
            let mut players = rows.to_vec();
            players.push(fresh);
            *rows = players.into();
        }
    }
}
