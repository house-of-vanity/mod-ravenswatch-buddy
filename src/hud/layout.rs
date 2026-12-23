//! The Bridge only needs enabled block IDs. It never writes the editor document.
use super::{AdviceKind, Panel};
use std::time::{Duration, Instant};

#[cfg(feature = "desktop")]
pub const BLOCKS: &[(&str, &str)] = &[
    ("chapter", "Chapter"),
    ("advice", "Choices and recommendations"),
    ("bonuses", "Modifiers and party"),
    ("damage", "Damage by source"),
    ("results", "Results and menu banners"),
];

#[derive(Default)]
pub(super) struct Layout {
    checked: Option<Instant>,
    disabled: Vec<String>,
}

impl Layout {
    fn update(&mut self, data: &[u8]) {
        #[derive(serde::Deserialize)]
        struct Document {
            version: u32,
            blocks: Vec<Block>,
        }
        #[derive(serde::Deserialize)]
        struct Block {
            plugin: String,
            enabled: bool,
        }
        if let Ok(Document { version: 1, blocks }) = serde_json::from_slice(data) {
            self.disabled = blocks
                .into_iter()
                .filter(|b| !b.enabled)
                .map(|b| b.plugin)
                .collect();
        }
    }

    pub(super) fn apply(&mut self, panel: Option<Panel>) -> Option<Panel> {
        let mut panel = panel?;
        if self
            .checked
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.checked = Some(Instant::now());
            if let Ok(paths) = crate::paths::current()
                && let Ok(data) = std::fs::read(paths.config.join("hud.json"))
            {
                self.update(&data);
            }
        }
        for key in &self.disabled {
            match key.as_str() {
                "chapter" => panel.chapter = None,
                "damage" => panel.damage = None,
                "bonuses" => panel.bonuses.clear(),
                "results" if panel.banner => return None,
                "advice" if !panel.banner => {
                    panel.kind = AdviceKind::Info;
                    panel.title.clear();
                    panel.detail.clear();
                    panel.pair = None;
                    panel.rarities.clear();
                    panel.highlight = false;
                }
                _ => {}
            }
        }
        Some(panel)
    }
}

#[test]
fn hiding_advice_keeps_game_data_and_results() {
    let mut layout = Layout {
        checked: Some(Instant::now()),
        ..Default::default()
    };
    layout.update(br#"{"version":1,"blocks":[{"plugin":"advice","enabled":false}]}"#);
    let sample = |banner| {
        Some(Panel {
            title: "Demo".into(),
            chapter: Some(1),
            banner,
            ..Default::default()
        })
    };
    let live = layout.apply(sample(false)).unwrap();
    assert!(live.title.is_empty());
    assert_eq!(live.chapter, Some(1));
    assert_eq!(layout.apply(sample(true)).unwrap().title, "Demo");
}
