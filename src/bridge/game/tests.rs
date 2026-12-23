use super::*;
use serde_json::json;
const LOCAL: u64 = 0x11000;
const BODY: u64 = 0x14000;
const CC: u64 = 0x15000;
const HP: u64 = 0x16000;
const GROUP: u64 = 0x17000;
const SCORE: u64 = 0x19000;

struct Fixture(Vec<u8>);
impl Image for Fixture {
    fn base(&self) -> u64 {
        0x140000000
    }
    fn copy(&self, address: u64, dst: &mut [u8]) -> bool {
        let Some(src) = self
            .0
            .get(address as usize..)
            .and_then(|b| b.get(..dst.len()))
        else {
            return false;
        };
        dst.copy_from_slice(src);
        true
    }
    fn regions(&self) -> Vec<Region> {
        std::iter::once(0x10000..self.0.len() as u64).collect()
    }
}
impl Fixture {
    fn put(&mut self, addr: u64, data: &[u8]) {
        self.0[addr as usize..][..data.len()].copy_from_slice(data)
    }
    fn q(&mut self, addr: u64, n: u64) {
        self.put(addr, &n.to_le_bytes())
    }
    fn f(&mut self, addr: u64, n: f32) {
        self.put(addr, &n.to_le_bytes())
    }
    fn new() -> Self {
        let mut g = Self(vec![0; 0x30000]);
        for (addr, kind) in [
            (LOCAL, HERO),
            (BODY, ENTITY),
            (CC, CHARACTER),
            (HP, HIT_POINT),
            (GROUP, LEVEL),
        ] {
            g.q(addr, g.base() + kind);
        }
        for (at, value) in [
            (LOCAL + 8, BODY),
            (LOCAL + 0x1dc8, 1),
            (LOCAL + 0x2f8, CC),
            (LOCAL + 0x1dc0, 0x1a000),
            (LOCAL + 0x1df0, SCORE),
            (CC + 8, BODY),
            (HP + 8, BODY),
            (CC + 0x78, HP),
            (GROUP + 0x10, 0x18000),
            (GROUP + 0x70, 0x18000),
            (GROUP + 0x108, 0x18500),
            (0x18500, 3 + (65 << 32)),
            (BODY + 0x28, 0x1b000),
            (0x1b008, 0x1c001),
        ] {
            g.q(at, value)
        }
        g.put(0x1c001, b"Heroes/Hero_Piper.entity.ot\0");
        g.f(HP + 0xe8, 72.);
        g.f(HP + 0xec, 80.);
        g.f(LOCAL + 0x15e8, 500.);
        g.f(SCORE + 0xa8, 30.);
        g.f(SCORE + 0xb4, 20.);
        g.f(SCORE + 0xb8, 10.);
        g.f(SCORE + 0xcc, 15.);
        g
    }
}

#[test]
fn local_frame_is_revalidated_and_inconsistent_totals_are_omitted() {
    let mut g = Fixture::new();
    let mut reader = Reader::default();
    let hero = reader.poll(&g).unwrap();
    assert_eq!(
        (hero.hero_name, hero.level, hero.xp),
        (Some("Pied Piper"), 3, 65)
    );
    let mut row = serde_json::to_value(hero).unwrap();
    reader.enrich(&g, row.as_object_mut().unwrap());
    assert_eq!(row["dealt_power"], 10.);
    assert_eq!(row["engine_best_hit"], 15.);
    assert_eq!(row["dealt_attack"], 20.);
    assert_eq!(row["item_stacks"], json!({}));
    g.f(SCORE + 0xb4, 15.);
    assert_eq!(reader.poll(&g).unwrap().damage, None);
    g.q(LOCAL + 0x1dc8, 0);
    assert!(reader.poll(&g).is_none());
}
#[test]
fn ignore_menu_heroes_foreign_components_invalid_health_and_missing_progress() {
    for field in [
        LOCAL + 0x1df0,
        LOCAL + 0x1dc0,
        CC + 8,
        HP + 8,
        GROUP + 0x70,
        0x18500,
    ] {
        let mut g = Fixture::new();
        g.q(field, 0);
        assert!(Reader::default().poll(&g).is_none());
    }
    for value in [f32::NAN, -1., 81., f32::INFINITY] {
        let mut g = Fixture::new();
        g.f(HP + 0xe8, value);
        assert!(sample(&g, LOCAL, GROUP).is_none());
    }
}
#[test]
fn shaping_changes_the_existing_stack_without_a_second_controller() {
    let mut g = Fixture::new();
    g.q(LOCAL + 0xdb0, 0x20000);
    g.q(LOCAL + 0xdb8, 1 + (2 << 32));
    g.q(0x20000, 0x21000);
    g.q(0x21000, g.base() + 0xf0c638);
    g.q(0x21008, 0x22000);
    g.q(0x22000, g.base() + ENTITY);
    g.q(0x22028, 0x23000);
    g.q(0x23008, 0x24000);
    g.put(0x24000, b"Items/Primary_Gain_Charge.entity.ot\0");
    g.q(0x212a8, 0x25000);
    for n in [1, 2, 1] {
        g.q(0x25050, n);
        let row = json!(sample(&g, LOCAL, GROUP).unwrap());
        assert_eq!(row["item_stacks"], json!({"Primary_Gain_Charge":n}));
        assert_eq!(row["active_items"], "Primary_Gain_Charge");
    }
    g.q(LOCAL + 0xdb8, 2 + (2 << 32));
    g.q(0x20008, 0x21000);
    assert!(loadout::objects(&g, LOCAL).is_none());
    g.q(LOCAL + 0xdb8, 1 + (2 << 32));
    g.q(0x25050, 0);
    assert!(loadout::objects(&g, LOCAL).is_none());
}

#[test]
fn accept_only_owned_talents_and_preserve_tier_changes() {
    let mut g = Fixture::new();
    g.q(LOCAL + 0x1020, 0x21000);
    g.q(0x21008, BODY);
    g.q(0x21078, LOCAL);
    g.q(0x21068, 0x22000);
    g.q(0x21010, 0x23000);
    g.q(0x230e8, 0x24000);
    g.put(0x24000, b"Skill Controller Defensive Armor Quest\0");
    for tier in [1, 2] {
        g.q(0x22000, tier);
        let row = json!(loadout::talents(&g, LOCAL, BODY).unwrap());
        assert_eq!(row["talent_count"], 1);
        assert_eq!(
            row["talent_tiers"],
            format!("Skill Controller Defensive Armor Quest={tier}")
        );
    }
    g.q(0x21078, LOCAL + 8);
    assert!(loadout::talents(&g, LOCAL, BODY).is_none());
}

#[test]
fn all_hero_templates_match_the_catalog() {
    let names: std::collections::BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../../data/heroes.json")).unwrap();
    let mut keys = std::collections::BTreeSet::new();
    for hero in [
        "Aladdin",
        "Beowulf",
        "Carmilla",
        "Geppetto",
        "Juliet",
        "Kintaro",
        "Melusine",
        "Merlin",
        "Piper",
        "Red",
        "Romeo",
        "Snow_Queen",
        "SunWukong",
    ] {
        keys.insert(name(&format!("Hero_{hero}_Update6")).unwrap());
    }
    assert_eq!(keys, names.values().map(String::as_str).collect());
}

#[test]
fn scene_values_require_matching_chapter_type_and_stable_table() {
    let mut g = Fixture::new();
    g.q(0x20000, g.base() + scene::CLASS);
    g.q(0x20098, 0x21000);
    g.q(0x200a0, 0x22000);
    g.q(0x200b0, 31);
    g.q(0x25000, g.base() + 0xf128d0);
    for (i, key, n) in [
        (0, 0x181d17fd, 1.),
        (1, 0x189e4b06, 1.25),
        (2, 0x2bc7662e, 1.),
    ] {
        let entry = 0x23000 + i * 256;
        g.q(0x22000 + i * 8, entry);
        g.q(entry, key);
        g.q(entry + 8, 0x25000);
        g.q(entry + 0x40, 4);
        g.f(entry + 0x48, n);
    }
    let scene = scene::Scene::find(&g, 0x20000).unwrap();
    let mut row = crate::coach::Row::new();
    assert!(scene.read(&g, &mut row));
    assert_eq!(row["play_ms"], 1250);
    assert_eq!(row["run_modifiers"], "DashLowCooldown");
    row.insert("chapter".into(), 0.into());
    assert!(!scene.read(&g, &mut row));
    g.q(0x23040, 7);
    assert!(!scene.read(&g, &mut crate::coach::Row::new()));
    g.q(0x23040, 4);
    g.q(0x22000, 0x23500);
    assert!(!scene.read(&g, &mut crate::coach::Row::new()));
    g.q(0x22000, 0x23000);
    g.q(0x200a0, 0x26000);
    assert!(!scene.read(&g, &mut crate::coach::Row::new()));
}
#[test]
fn native_damage_never_adds_prior_score_twice() {
    let row = json!({"bridge_provider":"native","grant_history":"resumed","checkpoint_damage":{"total":100,"attack":100},"dealt_power":20,"dealt_attack":100,"damage":120});
    let totals = crate::combat::damage_totals(row.as_object().unwrap());
    assert_eq!(totals.combined, 120.);
    assert!(totals.saved.is_none());
}
