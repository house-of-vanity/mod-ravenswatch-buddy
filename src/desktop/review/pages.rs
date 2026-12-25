use super::*;
use std::{borrow::Cow, cell::RefCell};

// Only the timeline needs every timestamp. Keep the boundaries used for
// chapter matching hot and expand one small block for the selected time.
const BLOCK: usize = 32;
struct Block {
    compressed: Box<[u8]>,
    size: usize,
}
#[derive(Clone)]
pub(super) struct Entry(Arc<Block>, usize);

struct Page {
    block: Arc<Block>,
    rows: Vec<Arc<[Row]>>,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

impl Frame {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn expanded(&self) -> Cow<'_, Self> { Cow::Borrowed(self) }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn expanded(&self) -> Cow<'_, Self> {
        let Some(Entry(block, index)) = &self.page else {
            return Cow::Borrowed(self);
        };
        let party = PAGE.with_borrow_mut(|page| {
            if !page.as_ref().is_some_and(|p| Arc::ptr_eq(&p.block, block)) {
                // Both bytes and exact size come from compact() in this process.
                let bytes = zstd::bulk::decompress(&block.compressed, block.size)
                    .expect("internal frame block");
                let rows: Vec<Row> = serde_json::from_slice(&bytes).expect("internal frame rows");
                *page = Some(Page {
                    block: block.clone(),
                    rows: rows.into_iter().map(|row| Arc::from([row])).collect(),
                });
            }
            page.as_ref().unwrap().rows[*index].clone()
        });
        Cow::Owned(Frame {
            party,
            page: None,
            ..self.clone()
        })
    }
}

impl Run {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn compact(&mut self) {}
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn compact(&mut self) {
        if self.frames.len() < BLOCK * 2 {
            return;
        }
        let first = |keys: &[&str]| {
            self.frames.iter().position(|f| {
                f.party
                    .first()
                    .is_some_and(|r| keys.iter().any(|k| r.contains_key(*k)))
            })
        };
        let pinned = [
            Some(0),
            Some(self.frames.len() - 1),
            first(&["hero_name"]),
            first(&["recording_parent"]),
            first(&["checkpoint_play_ms", "checkpoint_damage"]),
        ];
        let empty: Arc<[Row]> = Arc::from([]);
        let mut compressor = None;
        for (i, frames) in self.frames.chunks_mut(BLOCK).enumerate() {
            if pinned.iter().flatten().any(|n| n / BLOCK == i)
                || frames.iter().any(|f| {
                    f.party.len() != 1 || crate::coach::party(&f.party[0]) || !f.offers.is_empty()
                })
            {
                continue;
            }
            if frames
                .iter()
                .all(|f| Arc::ptr_eq(&frames[0].party, &f.party))
            {
                continue;
            }
            let rows: Vec<_> = frames.iter().map(|f| &f.party[0]).collect();
            let Ok(bytes) = serde_json::to_vec(&rows) else {
                continue;
            };
            if bytes.len() > 1 << 20 {
                continue;
            }
            let Some(encoder) =
                compressor.get_or_insert_with(|| zstd::bulk::Compressor::new(1).ok())
            else {
                return;
            };
            let Ok(compressed) = encoder.compress(&bytes) else {
                continue;
            };
            let block = Arc::new(Block {
                compressed: compressed.into_boxed_slice(),
                size: bytes.len(),
            });
            for (index, f) in frames.iter_mut().enumerate() {
                f.page = Some(Entry(block.clone(), index));
                f.party = empty.clone();
            }
        }
    }
}
