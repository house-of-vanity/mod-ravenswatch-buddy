// Build Maker uses display names for its rarity descriptions.
use std::{collections::HashMap, sync::LazyLock};

static DESCRIPTIONS: LazyLock<HashMap<String, Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/tooltips.json")).expect("embedded tooltip catalog")
});

pub fn talent(hero: &str, name: &str) -> Option<&'static [String]> {
    let hero = match hero {
        "Pied Piper" => "The Pied Piper",
        "Kintaro" => "Kintarō",
        other => other,
    };
    DESCRIPTIONS
        .get(&format!("{hero}/{name}"))
        .map(Vec::as_slice)
}

#[cfg(feature = "desktop")]
pub fn item(name: &str) -> Option<&'static [String]> {
    DESCRIPTIONS.get(name).map(Vec::as_slice)
}
