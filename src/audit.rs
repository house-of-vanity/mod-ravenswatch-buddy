use crate::{Result, Snapshot, coach::Row, items, player_events};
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

// Price context is valid only for the next tier in the same event batch.
// Never reuse the previous stock probe to validate another purchase.
struct Upgrade<'a> {
    serial: u64,
    screen: u64,
    id: &'a str,
    next: &'static str,
}

impl<'a> Upgrade<'a> {
    fn after(
        choice: &crate::telemetry::Choice<'a>,
        prices: &Row,
        row: &Row,
        estimate: u16,
    ) -> Option<Self> {
        let id = choice.fields.text("article_name")?;
        let screen = choice.fields.number("screen_serial")?;
        if !id.starts_with("SkillController")
            || choice.fields.number("article_price")? != u64::from(estimate)
            || row.get("selection_serial")?.as_u64()? != screen
            || row.get("shop")?.as_u64()? != 1
            || row.get("selection_blocked").is_some_and(|s| s == true)
            || items::global_price_factor(prices)? != items::global_price_factor(row)?
            || prices.get("reduce_sandman_dream_shard_prices")?
                != row.get("reduce_sandman_dream_shard_prices")?
        {
            return None;
        }
        let next = match choice.fields.text("article_rarity")? {
            "Rare" => "Epic",
            "Epic" => "Legendary",
            _ => return None,
        };
        Some(Self {
            serial: choice.serial,
            screen,
            id,
            next,
        })
    }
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

    fn purchase<'a>(
        &mut self,
        out: &mut impl Write,
        row: &Row,
        choice: &crate::telemetry::Choice<'a>,
        chain: &mut Option<Upgrade<'a>>,
    ) -> Result<()> {
        let id = choice.fields.text("article_name").unwrap_or("?");
        let quality = choice.fields.text("article_rarity");
        let paid = choice.fields.number("article_price");
        let screen = choice.fields.number("screen_serial");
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
        let prior = chain.take().filter(|last| {
            last.serial.checked_add(1) == Some(choice.serial)
                && Some(last.screen) == screen
                && last.id == id
                && Some(last.next) == quality
        });
        let prices = self
            .before
            .as_ref()
            .or(prior.map(|_| row))
            .filter(|_| !self.gap);
        if let Some(base) = items::purchase_base(id, quality) {
            write!(out, "  base {base}")?;
            match prices.and_then(|r| Some((r, items::estimated_price(r, base)?))) {
                Some((prices, estimate)) => {
                    write!(out, "  estimated {estimate}")?;
                    *chain = Upgrade::after(choice, prices, row, estimate);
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
    for event in player_events(input) {
        let Snapshot::Fresh(row) = event?.snapshot else {
            if let Some(mut m) = menu.take() {
                m.gap = true;
                m.emit(&mut out)?
            }
            continue;
        };
        let latest = crate::telemetry::slots(&row)
            .filter_map(|s| s.number("serial"))
            .max();
        if latest.is_some_and(|n| n < last) {
            last = 0;
            menu = None
        }
        let mut chain = None;
        for choice in crate::telemetry::choices(&row) {
            let serial = choice.serial;
            let text = |key| choice.fields.text(key);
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
            // The collector stamps the open screen on events without buyer IDs.
            if crate::coach::party(&row) {
                menu = None;
                continue;
            }
            let class = text("class");
            let kind = choice.event;
            if kind == "ui:open" && matches!(class, Some("SelectionMenu" | "SandmanMenu")) {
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
            if choice
                .fields
                .number("screen_serial")
                .is_some_and(|s| s != m.serial)
            {
                continue;
            }
            match kind {
                "object_proposed" if !m.shop => m
                    .proposals
                    .push(text("object_name").unwrap_or("?").to_owned()),
                "object_selected" if !m.shop => m.pick = text("object_name").map(str::to_owned),
                "sandman_buy" if m.shop => {
                    m.purchase(&mut out, &row, &choice, &mut chain)?;
                }
                "ui:close"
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

#[test]
fn rapid_upgrades_need_consecutive_tiers_and_unchanged_prices() {
    use serde_json::json;
    let snapshot = |data: serde_json::Value| json!({"version":1,"elapsed_ms":1,"snapshot":{"status":"fresh","data":data}});
    let open = snapshot(json!({
        "choice_1_event":"ui:open","choice_1_class":"SandmanMenu","choice_1_serial":1,
        "selection_serial":1,"shop":1,"stock_probe":"Damage_Attack",
        "reduce_all_dream_shard_prices":0.9,"reduce_sandman_dream_shard_prices":1,
        "dream_shard_costs_modifier":1
    }));
    let purchases = json!({
        "selection_serial":1,"shop":1,
        "reduce_all_dream_shard_prices":0.9,"reduce_sandman_dream_shard_prices":1,
        "dream_shard_costs_modifier":1,
        "choice_1_event":"sandman_buy","choice_1_serial":2,"choice_1_screen_serial":1,
        "choice_1_article_name":"SkillControllerPrimaryWideSpread","choice_1_article_rarity":"Epic","choice_1_article_price":108,
        "choice_2_event":"sandman_buy","choice_2_serial":3,"choice_2_screen_serial":1,
        "choice_2_article_name":"SkillControllerPrimaryWideSpread","choice_2_article_rarity":"Legendary","choice_2_article_price":144
    });
    let audit = |data| {
        let mut out = vec![];
        run(format!("{open}\n{}", snapshot(data)).as_bytes(), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    };
    assert!(audit(purchases.clone()).contains("paid 144  base 160  estimated 144  [price match]"));
    for (key, value) in [
        (
            "choice_2_article_name",
            json!("SkillControllerBasicBigShots"),
        ),
        ("choice_2_article_rarity", json!("Epic")),
        ("choice_2_serial", json!(4)),
        ("choice_1_article_price", json!(120)),
        ("choice_1_screen_serial", json!(null)),
        ("reduce_sandman_dream_shard_prices", json!(0.9)),
        ("reduce_all_dream_shard_prices", json!(1.0)),
    ] {
        let mut changed = purchases.clone();
        changed[key] = value;
        assert!(audit(changed).ends_with("[no estimate]\n"), "{key}");
    }
    let mut item = purchases;
    item["choice_2_article_name"] = "Damage_Attack".into();
    let result = audit(item);
    assert!(result.contains("[no earlier snapshot]") && result.ends_with("[no estimate]\n"));
}
