//! Ravenswatch 1.06.02.03.27532 only. Layouts are relative to the verified image.
//! Validate entity membership, local ownership and health before accepting a frame.
use serde::Serialize;
use std::ops::Range;

pub(super) type Region = Range<u64>;
const HERO: u64 = 0xf37518;
const ENTITY: u64 = 0xf76108;
const CHARACTER: u64 = 0xf3a450;
const HIT_POINT: u64 = 0xf29fa8;
const LEVEL: u64 = 0xf24888;
const REPORT: u64 = 0x143dd28;

pub(super) trait Image {
    fn base(&self) -> u64;
    fn copy(&self, address: u64, buffer: &mut [u8]) -> bool;
    fn regions(&self) -> Vec<Region>;
    fn bytes<const N: usize>(&self, address: u64) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.copy(address, &mut bytes).then_some(bytes)
    }
    fn word(&self, p: u64) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(p)?))
    }
    fn float(&self, p: u64) -> Option<f32> {
        let value = f32::from_le_bytes(self.bytes(p)?);
        value.is_finite().then_some(value)
    }
    fn ptr(&self, p: u64) -> Option<u64> {
        let value = u64::from_le_bytes(self.bytes(p)?);
        (value % 8 == 0 && (0x10000..0x7fff_ffff_0000).contains(&value)).then_some(value)
    }
    fn typed(&self, p: u64, class: u64) -> bool {
        self.ptr(p) == Some(self.base() + class)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Hero {
    pub level: u32,
    pub hp: f32,
    pub max_hp: f32,
    pub shards: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hero_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<f32>,
    #[serde(flatten)]
    pub stats: Option<Stats>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Stats {
    vitality: f32,
    attack_power: f32,
    armor: f32,
}

fn report(game: &impl Image) -> Option<Stats> {
    let root = game.ptr(game.base() + REPORT)?;
    let owner = game.ptr(root + 0x20)?;
    let vitality = game.float(owner + 0x304)?;
    let attack_power = game.float(owner + 0x308)?;
    let armor = game.float(owner + 0x30c)?;
    ((0.01..=1000.).contains(&vitality)
        && (0.0..=1000.).contains(&attack_power)
        && (-10000.0..=10000.).contains(&armor))
    .then_some(Stats {
        vitality,
        attack_power,
        armor,
    })
}

fn resource(game: &impl Image, entity: u64) -> Option<String> {
    let template = game.ptr(entity + 0x28)?;
    let name = game.ptr(template + 8)?;
    let bytes = game.bytes::<200>(name)?;
    let end = bytes.iter().position(|&b| b == 0)?;
    let path = std::str::from_utf8(&bytes[..end]).ok()?;
    let leaf = path
        .rsplit(['/', '\\'])
        .next()?
        .strip_suffix(".entity.ot")?;
    leaf.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        .then(|| leaf.to_owned())
}

fn name(key: &str) -> Option<&'static str> {
    Some(match key.strip_prefix("Hero_")?.split('_').next()? {
        "Red" | "Scarlet" => "Scarlet",
        "Piper" | "PiedPiper" => "Pied Piper",
        "SnowQueen" | "IceQueen" => "The Snow Queen",
        "SunWukong" | "Wukong" => "Sun Wukong",
        "Melusine" => "Melusine",
        "Merlin" => "Merlin",
        "Beowulf" => "Beowulf",
        "Geppetto" => "Geppetto",
        "Aladdin" => "Aladdin",
        "Juliet" => "Juliet",
        "Romeo" => "Romeo",
        "Kintaro" => "Kintaro",
        "Carmilla" => "Carmilla",
        _ => return None,
    })
}

fn level(game: &impl Image, entity: u64, hero: u64) -> Option<u32> {
    let list = game.ptr(entity + 0x190)?;
    let count = game.word(entity + 0x198)?;
    if !(2..=1024).contains(&count) {
        return None;
    }
    let mut found = false;
    let mut level = None;
    for i in 0..count {
        let Some(component) = game.ptr(list + 8 * u64::from(i)) else {
            continue;
        };
        found |= component == hero;
        if game.typed(component, LEVEL) && game.ptr(component + 8) == Some(entity) {
            let next = game.word(game.ptr(component + 0x108)?)?;
            if level.is_some() || !(1..=32).contains(&next) {
                return None;
            }
            level = Some(next);
        }
    }
    found.then_some(level)?
}

fn owner(game: &impl Image, hero: u64) -> Option<u64> {
    if !game.typed(hero, HERO) || game.bytes::<1>(hero + 0x1dc8)? != [1] {
        return None;
    }
    let entity = game.ptr(hero + 8)?;
    let cc = game.ptr(hero + 0x2f8)?;
    if !game.typed(entity, ENTITY) || !game.typed(cc, CHARACTER) || game.ptr(cc + 8) != Some(entity)
    {
        return None;
    }
    Some(entity)
}

fn sample(game: &impl Image, hero: u64) -> Option<Hero> {
    let entity = owner(game, hero)?;
    let hp_obj = game.ptr(game.ptr(hero + 0x2f8)? + 0x78)?;
    if !game.typed(hp_obj, HIT_POINT) || game.ptr(hp_obj + 8) != Some(entity) {
        return None;
    }
    let hp = game.float(hp_obj + 0xe8)?;
    let max_hp = game.float(hp_obj + 0xec)?;
    let shards = game.float(hero + 0x15e8)?;
    if !(1.0..=1_000_000.).contains(&max_hp)
        || !(0.0..=max_hp).contains(&hp)
        || !(0.0..=1_000_000.).contains(&shards)
    {
        return None;
    }
    let level = level(game, entity, hero)?;
    let hero_name = resource(game, entity).as_deref().and_then(name);
    let damage = game
        .ptr(hero + 0x1df0)
        .and_then(|p| game.float(p + 0xa8))
        .filter(|n| (0.0..=1e10).contains(n));
    let frame = Hero {
        level,
        hp,
        max_hp,
        shards,
        hero_name,
        damage,
        stats: report(game),
    };
    (owner(game, hero) == Some(entity)).then_some(frame)
}

// No game calls. Search only for the local controller's exact class, in bounded
// increments at chapter entry. Keep only a validated controller between polls.
#[derive(Default)]
pub(super) struct Reader {
    local: Option<u64>,
    ranges: Vec<Region>,
    retry: u8,
}

impl Reader {
    pub fn poll(&mut self, game: &impl Image) -> Option<Hero> {
        if let Some(hero) = self.local {
            if let Some(result) = sample(game, hero) {
                return Some(result);
            }
            *self = Self::default();
        }
        if self.retry > 0 {
            self.retry -= 1;
            return None;
        }
        if self.ranges.is_empty() {
            self.ranges = game.regions();
            self.ranges.reverse();
        }
        let needle = (game.base() + HERO).to_le_bytes();
        let find = memchr::memmem::Finder::new(&needle);
        let mut block = vec![0; 256 * 1024];
        let mut budget: usize = 32 << 20;
        while budget > 0 {
            let Some(range) = self.ranges.last_mut() else {
                self.retry = 8;
                return None;
            };
            let start = range.start;
            let n = block.len().min((range.end - start) as usize);
            range.start += n as u64;
            if range.is_empty() {
                self.ranges.pop();
            }
            budget = budget.saturating_sub(n);
            if !game.copy(start, &mut block[..n]) {
                continue;
            }
            for offset in find.find_iter(&block[..n]) {
                let addr = start + offset as u64;
                if offset % 8 == 0
                    && let Some(hero) = sample(game, addr)
                {
                    self.local = Some(addr);
                    self.ranges.clear();
                    return Some(hero);
                }
            }
        }
        None
    }
}
