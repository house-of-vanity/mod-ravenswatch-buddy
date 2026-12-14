use crate::{Result, Snapshot, coach::Row, events, items};
use std::io::{BufRead, Write};

#[derive(Default)]
struct Menu {
    serial: u64,
    shop: bool,
    before: Option<Row>,
    proposals: Vec<String>,
    pick: Option<String>,
    gap: bool,
}

impl Menu {
    fn status(&self) -> &'static str {
        if self.gap {
            return "gap";
        }
        let Some(row) = &self.before else {
            return "no earlier snapshot";
        };
        let Some(probe) = row.get("stock_probe").and_then(|v| v.as_str()) else {
            return "no probe";
        };
        match probe {
            "no_drop_link" => return "no drop link",
            "unavailable" => return "SDK unavailable",
            "catalog_unavailable" => return "catalog unavailable",
            _ => (),
        }
        let mut ids = probe.split([';', '|']).collect::<Vec<_>>();
        if ids.iter().any(|id| id.is_empty() || *id == "?") {
            return "incomplete probe";
        }
        if self.shop {
            return if self
                .pick
                .as_ref()
                .is_some_and(|s| ids.contains(&s.as_str()))
            {
                "purchase in pool"
            } else {
                "purchase absent"
            };
        }
        if probe.contains(';') {
            return "multiple pools";
        }
        if self.proposals.len() < 2
            || !self
                .pick
                .as_ref()
                .is_some_and(|s| self.proposals.contains(s))
        {
            return "incomplete events";
        }
        let mut actual = self
            .proposals
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        if ids == actual {
            return "match";
        }
        ids.sort_unstable();
        actual.sort_unstable();
        if ids == actual {
            "same items, different event order"
        } else {
            "mismatch"
        }
    }

    fn purchase(
        &mut self,
        out: &mut impl Write,
        row: &Row,
        id: &str,
        quality: Option<&str>,
        paid: Option<u64>,
    ) -> Result<()> {
        let talent = id.starts_with("SkillController");
        let label = crate::heroes::display(row, id).unwrap_or_else(|| items::name(id));
        write!(out, "#{:<5} Shop  {label}", self.serial)?;
        if talent {
            write!(out, "  [upgrade to {}]", quality.unwrap_or("unknown"))?;
        } else {
            self.pick = Some(id.to_owned());
            write!(out, "  [{}]", self.status())?;
            self.pick = None;
        }
        if let Some(price) = paid {
            write!(out, "  paid {price}")?;
        }
        if let Some(base) = items::purchase_base(id, quality) {
            write!(out, "  base {base}")?;
            match self
                .before
                .as_ref()
                .filter(|_| !self.gap)
                .and_then(|row| items::estimated_price(row, base))
            {
                Some(estimate) => {
                    write!(out, "  estimated {estimate}")?;
                    if let Some(actual) = paid {
                        let outcome = if actual == u64::from(estimate) {
                            "match"
                        } else {
                            "mismatch"
                        };
                        write!(out, "  [price {outcome}]")?;
                    }
                }
                None => write!(out, "  [no estimate]")?,
            }
        } else {
            write!(out, "  [unknown base price]")?;
        }
        writeln!(out)?;
        // Purchases can change both prices and stock before the next sample.
        self.before = None;
        Ok(())
    }

    fn emit(&self, out: &mut impl Write) -> Result<()> {
        let Some(id) = &self.pick else { return Ok(()) };
        let label = if self.shop { "Shop" } else { "Reward" };
        write!(
            out,
            "#{:<5} {label}  {}  [{}]",
            self.serial,
            items::name(id),
            self.status()
        )?;
        if !self.shop && !self.proposals.is_empty() {
            let cards = self
                .proposals
                .iter()
                .map(|s| items::name(s))
                .collect::<Vec<_>>();
            write!(out, "  offered: {}", cards.join(" / "))?;
            if !self.gap
                && self.proposals.contains(id)
                && let Some(row) = &self.before
                && let Ok(picks) = items::rank(row, &self.proposals)
                && let Some(best) = items::winner(&picks)
            {
                write!(out, "  offline pick: {}", items::name(best.id))?;
            }
        }
        writeln!(out)?;
        Ok(())
    }
}

pub fn run(input: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut last = 0;
    let mut menu: Option<Menu> = None;
    for event in events(input) {
        let Snapshot::Fresh(row) = event?.snapshot else {
            if let Some(mut m) = menu.take() {
                m.gap = true;
                m.emit(&mut out)?
            }
            continue;
        };
        let latest = (1..=12)
            .filter_map(|i| row.get(&format!("choice_{i}_serial"))?.as_u64())
            .max();
        if latest.is_some_and(|n| n < last) {
            last = 0;
            menu = None
        }
        for i in 1..=12 {
            let field = |key: &str| row.get(&format!("choice_{i}_{key}"));
            let text = |key: &str| field(key).and_then(|v| v.as_str());
            let Some(serial) = field("serial").and_then(|v| v.as_u64()) else {
                continue;
            };
            if serial <= last {
                continue;
            }
            if last != 0 && serial.saturating_sub(last) > 1 {
                writeln!(out, "Missing events {}–{}", last + 1, serial - 1)?;
                if let Some(m) = &mut menu {
                    m.gap = true
                }
            }
            last = serial;
            let class = text("class");
            let kind = text("event");
            if kind == Some("ui:open") && matches!(class, Some("SelectionMenu" | "SandmanMenu")) {
                if let Some(mut prior) = menu.take() {
                    prior.gap = true;
                    prior.emit(&mut out)?
                }
                menu = Some(Menu {
                    serial,
                    shop: class == Some("SandmanMenu"),
                    ..Menu::default()
                });
                continue;
            }
            let Some(m) = &mut menu else { continue };
            if field("screen_serial")
                .and_then(|v| v.as_u64())
                .is_some_and(|s| s != m.serial)
            {
                continue;
            }
            match kind {
                Some("object_proposed") if !m.shop => m
                    .proposals
                    .push(text("object_name").unwrap_or("?").to_owned()),
                Some("object_selected") if !m.shop => {
                    m.pick = text("object_name").map(str::to_owned)
                }
                Some("sandman_buy") if m.shop => {
                    m.purchase(
                        &mut out,
                        &row,
                        text("article_name").unwrap_or("?"),
                        text("article_rarity"),
                        field("article_price").and_then(|v| v.as_u64()),
                    )?;
                }
                Some("ui:close")
                    if class
                        == Some(if m.shop {
                            "SandmanMenu"
                        } else {
                            "SelectionMenu"
                        }) =>
                {
                    m.emit(&mut out)?;
                    menu = None
                }
                _ => (),
            }
        }
        // Never use a probe first seen in the confirmation snapshot.
        if let Some(m) = &mut menu
            && m.proposals.is_empty()
            && m.pick.is_none()
        {
            let same = row
                .get("selection_serial")
                .and_then(|v| v.as_u64())
                .is_none_or(|s| s == m.serial);
            let visible = row
                .get(if m.shop { "shop" } else { "item_menu" })
                .and_then(|v| v.as_u64())
                == Some(1);
            if same
                && visible
                && row.get("selection_blocked").and_then(|v| v.as_bool()) != Some(true)
            {
                m.before = Some(row);
            }
        }
    }
    if let Some(mut m) = menu {
        m.gap = true;
        m.emit(&mut out)?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pool_membership_never_proves_the_visible_shop_list() {
        let mut menu = Menu {
            shop: true,
            pick: Some("Damage_Attack".into()),
            ..Menu::default()
        };
        let mut row = Row::new();
        for (probe, status) in [
            ("Damage_Attack;Reduce_Primary_CD", "purchase in pool"),
            ("Damage_Attack|?", "incomplete probe"),
            ("Reduce_Primary_CD", "purchase absent"),
            ("no_drop_link", "no drop link"),
        ] {
            row.insert("stock_probe".into(), json!(probe));
            menu.before = Some(row.clone());
            assert_eq!(menu.status(), status);
        }
        menu.gap = true;
        assert_eq!(menu.status(), "gap");
    }

    #[test]
    fn skip_comparisons_across_missing_serials() {
        let row = json!({"version":1,"elapsed_ms":1,"snapshot":{"status":"fresh","data":{
            "choice_1_event":"ui:open","choice_1_class":"SelectionMenu","choice_1_serial":20,
            "choice_2_event":"object_selected","choice_2_serial":23,"choice_2_object_name":"Damage_Attack",
            "choice_3_event":"ui:close","choice_3_class":"SelectionMenu","choice_3_serial":24
        }}});
        let mut out = vec![];
        run(row.to_string().as_bytes(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Missing events 21–22") && text.contains("[gap]"));
        assert!(!text.contains("offline pick"));
    }
    #[test]
    fn comparison_uses_only_pre_click_data() {
        let open = json!({"version":1,"elapsed_ms":1,"snapshot":{"status":"fresh","data":{
            "item_menu":1,"choice_1_event":"ui:open","choice_1_class":"SelectionMenu","choice_1_serial":1,
            "stock_probe":"Reduce_Primary_CD|Damage_Attack"}}});
        let close = json!({"version":1,"elapsed_ms":2,"snapshot":{"status":"fresh","data":{
            "choice_1_event":"ui:open","choice_1_class":"SelectionMenu","choice_1_serial":1,
            "choice_2_event":"object_proposed","choice_2_serial":2,"choice_2_object_name":"Damage_Attack",
            "choice_3_event":"object_selected","choice_3_serial":3,"choice_3_object_name":"Reduce_Primary_CD",
            "choice_4_event":"object_proposed","choice_4_serial":4,"choice_4_object_name":"Reduce_Primary_CD",
            "choice_5_event":"ui:close","choice_5_class":"SelectionMenu","choice_5_serial":5,
            "stock_probe":"Reduce_Primary_CD|Damage_Attack"}}});
        let check = |input: String| {
            let mut out = vec![];
            run(input.as_bytes(), &mut out).unwrap();
            String::from_utf8(out).unwrap()
        };
        let result = check(format!("{open}\n{close}\n{close}"));
        assert!(result.contains("[same items, different event order]"));
        let ordered = open.to_string().replace(
            "Reduce_Primary_CD|Damage_Attack",
            "Damage_Attack|Reduce_Primary_CD",
        );
        assert!(check(format!("{ordered}\n{close}")).contains("[match]"));
        assert_eq!(result.lines().count(), 1);
        assert!(check(close.to_string()).contains("[no earlier snapshot]"));
        let reroll = open.to_string().replace("Damage_Attack", "Reduce_Dash_CD");
        assert!(check(format!("{open}\n{reroll}\n{close}")).contains("[mismatch]"));
    }
}

#[test]
fn purchase_audit_never_uses_changed_or_stale_prices() {
    use serde_json::json;
    let snapshot = |data: serde_json::Value| {
        json!({"version":1,"elapsed_ms":1,
        "snapshot":{"status":"fresh","data":data}})
    };
    let open = snapshot(json!({
        "choice_1_event":"ui:open","choice_1_class":"SandmanMenu","choice_1_serial":1,
        "selection_serial":1,"shop":1,"stock_probe":"Reduce_All_DS_Price",
        "reduce_all_dream_shard_prices":1,"reduce_sandman_dream_shard_prices":1,
        "dream_shard_costs_modifier":0
    }));
    let purchases = snapshot(json!({
        "selection_serial":1,"shop":1,
        "choice_1_event":"sandman_buy","choice_1_serial":2,
        "choice_1_article_name":"Reduce_All_DS_Price","choice_1_article_price":100,
        "choice_2_event":"sandman_buy","choice_2_serial":3,
        "choice_2_article_name":"SkillControllerPrimaryWideSpread","choice_2_article_rarity":"Rare",
        "choice_2_article_price":63,
        "reduce_all_dream_shard_prices":0.9,"reduce_sandman_dream_shard_prices":1,
        "dream_shard_costs_modifier":0
    }));
    let next = snapshot(json!({
        "shop":1,"selection_serial":1,"choice_1_event":"sandman_buy","choice_1_serial":4,
        "choice_1_article_name":"Power_Up_Sandman_Minor_Reroll","choice_1_article_price":42
    }));
    let mut out = vec![];
    run(
        format!("{open}\n{purchases}\n{purchases}\n{next}").as_bytes(),
        &mut out,
    )
    .unwrap();
    let result = String::from_utf8(out).unwrap();
    let lines: Vec<_> = result.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("estimated 100  [price match]"));
    assert!(lines[1].contains("Quintuplets  [upgrade to Rare]  paid 63  base 70  [no estimate]"));
    assert!(lines[2].contains("estimated 45  [price mismatch]"));
}
