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
    pub(crate) fn recorder(&self) -> Option<&str> {
        let local = self.party.first()?;
        if local.get("local_confirmed")?.as_bool()? && crate::party::size(local).is_some() {
            let name = text(local, "recorder_name").trim();
            if !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control) {
                return Some(name);
            }
        }
        None
    }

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

// Update only the same map's observed counters, never a peer's build or the
// local run totals. The score page can arrive between two regular samples.
pub(super) fn finish(rows: &mut [Row], result: &Row) {
    let (local, peers) = rows.split_first_mut().unwrap();
    if num(local, "combat_run").is_none() || num(local, "combat_run") != num(result, "final_run") {
        return;
    }
    for (i, p) in peers.iter_mut().enumerate() {
        let prefix = format!("final_party_{}_", i + 1);
        if !p.contains_key("peer_partial")
            || !p.contains_key("slot")
            || ["slot", "epoch"]
                .iter()
                .any(|key| num(p, key) != num(result, &format!("{prefix}{key}")))
        {
            continue;
        }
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
    }
}
