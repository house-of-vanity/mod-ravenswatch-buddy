use super::*;

fn values(row: &Row) -> Vec<(&'static str, String)> {
    let mut list = Vec::new();
    if let Some(n) = num(row, "chapter") {
        list.push((
            "Chapter",
            if n == 3 {
                "Epilogue".into()
            } else {
                n.saturating_add(1).to_string()
            },
        ));
    }
    let read = |key: &str| row.get(key)?.as_f64().filter(|n| n.is_finite());
    for (field, label) in [
        ("level", "Level"),
        ("hero_rank", "Rank"),
        ("hp", "Health"),
        ("armor", "Armor"),
        ("attack_power", "Damage"),
        ("crit_chance", "Crit Chance"),
        ("crit_damage", "Crit Damage"),
        ("shards", "Shards"),
        ("rerolls", "Stars"),
        ("revives", "Feathers"),
    ] {
        let Some(n) = read(field) else { continue };
        let value = match field {
            "rerolls" | "revives" | "shards" if n < 0. => continue,
            "hp" => match read("max_hp") {
                Some(max) => format!("{n:.0}/{max:.0}"),
                None => format!("{n:.0}"),
            },
            // Match the in-game stat strip. The cumulative total uses a separate field.
            "attack_power" => ((n as f32 * 100.) as i32).to_string(),
            "crit_chance" => format!(
                "{:.0}%",
                100. * (combat::BASE_CRIT_CHANCE + n).clamp(0., 1.)
            ),
            "crit_damage" => format!("{:.0}%", 100. * (combat::BASE_CRIT_DAMAGE + n)),
            _ => format!("{n:.0}"),
        };
        let label = if field == "revives" && crate::coach::party(row) {
            "Shared feathers"
        } else {
            label
        };
        list.push((label, value));
    }
    list
}

pub(super) fn show(ui: &mut Ui, row: &Row) {
    let width = ui.available_width();
    let label_size = if width < 670. { 11. } else { 11.5 };
    let number_size = if width < 670. { 16. } else { 17. };
    let entries: Vec<_> = values(row)
        .into_iter()
        .map(|(key, value)| {
            let measure = |text: &str, font| {
                ui.painter()
                    .layout_no_wrap(text.into(), font, PAPER)
                    .size()
                    .x
                    .ceil()
            };
            let size = measure(key, FontId::proportional(label_size))
                .max(measure(&value, face(number_size)));
            (key, value, size)
        })
        .collect();
    if entries.is_empty() {
        return;
    }
    // Balance rows on narrow panels and reserve enough room for both lines of each stat.
    let needed = |line: &[(&str, String, f32)]| {
        line.iter().map(|e| e.2).sum::<f32>() + (line.len() - 1) as f32 * 8.
    };
    let columns = (1..=entries.len())
        .map(|lines| entries.len().div_ceil(lines))
        .find(|&n| entries.chunks(n).all(|line| needed(line) <= width))
        .unwrap_or(1);
    for line in entries.chunks(columns) {
        let extra = (width - needed(line)).max(0.) / line.len() as f32;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            for (key, value, size) in line {
                ui.allocate_ui_with_layout(
                    vec2(size + extra, 0.),
                    Layout::top_down(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.label(small(*key).size(label_size));
                        ui.label(title(value, number_size).color(if *key == "Health" {
                            MINT
                        } else {
                            PAPER
                        }));
                    },
                );
            }
        });
    }
    ui.add_space(4.);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strip_shows_global_stats_only_when_recorded() {
        let read = |r: Value| values(r.as_object().unwrap());
        assert_eq!(
            read(
                json!({"attack_power":2.15,"crit_chance":0.26,"crit_damage":0.35,
           "crit_chance_primary":0.4,"attack_power_basic":0.5,"damage":317967})
            ),
            [
                ("Damage", "215".into()),
                ("Crit Chance", "31%".into()),
                ("Crit Damage", "85%".into())
            ]
        );
        assert_eq!(
            read(json!({"attack_power":0,"crit_chance":0,"crit_damage":0})),
            [
                ("Damage", "0".into()),
                ("Crit Chance", "5%".into()),
                ("Crit Damage", "50%".into())
            ]
        );
        assert_eq!(
            read(json!({"attack_power":3.426,"crit_chance":1.1})),
            [("Damage", "342".into()), ("Crit Chance", "100%".into())]
        );
        assert!(read(json!({"damage":100,"crit_chance":null})).is_empty());
    }

    #[test]
    fn full_stats_fit_the_build_panel() {
        let row = json!({"chapter":3,"level":15,"hero_rank":9,"hp":641,"max_hp":648,
            "armor":144,"attack_power":3.426,"crit_chance":0.66,"crit_damage":0.35,
            "shards":1350,"rerolls":10,"revives":2});
        for (width, lines) in [(372., 2), (624., 1), (816., 1)] {
            let ctx = Context::default();
            style(&ctx);
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    let strip = ui
                        .scope(|ui| show(ui, row.as_object().unwrap()))
                        .response
                        .rect;
                    assert!(strip.width() <= width + 1., "{width}: {strip:?}");
                    assert!(strip.height() <= 45. * lines as f32, "{width}: {strip:?}");
                });
            });
        }
    }
}
