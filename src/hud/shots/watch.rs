use super::{companion, compose};
use crate::Result;
use image::RgbaImage;
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use std::{
    collections::HashMap,
    mem::MaybeUninit,
    os::fd::OwnedFd,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{SyncSender, sync_channel},
    },
};

type Frame = (Arc<RgbaImage>, (i32, i32));
struct Job {
    source: PathBuf,
    output: PathBuf,
    frame: Frame,
}

pub(in crate::hud) struct Watcher {
    fd: OwnedFd,
    dir: PathBuf,
    pending: HashMap<PathBuf, Frame>,
    queue: SyncSender<Job>,
    pub(in crate::hud) pixels: Option<Arc<RgbaImage>>,
}

impl Watcher {
    pub(in crate::hud) fn start(size: (u16, u16)) -> Option<Self> {
        let mode = crate::bridge::preferences::Preferences::launch().screenshots;
        if mode == Some(false) {
            return None;
        }
        let path = std::env::var_os("RW_BUDDY_SCREENSHOTS")
            .or_else(|| {
                let paths = crate::paths::current().ok()?;
                paths
                    .settings()
                    .ok()?
                    .overlay
                    .screenshots_directory
                    .map(PathBuf::into_os_string)
            })
            .filter(|p| !p.is_empty())
            .or_else(|| {
                super::steam::directory(std::path::Path::new(&std::env::var_os("HOME")?))
                    .map(PathBuf::into_os_string)
            })
            .or_else(|| {
                if mode == Some(true) {
                    std::env::var_os("HOME")
                        .map(|home| PathBuf::from(home).join(".screenshots").into_os_string())
                } else {
                    None
                }
            })?;
        Self::open(path.into(), size)
            .map_err(|e| eprintln!("Buddy screenshots disabled: {e}"))
            .ok()
    }

    fn open(dir: PathBuf, size: (u16, u16)) -> Result<Self> {
        let fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        inotify::add_watch(
            &fd,
            &dir,
            WatchFlags::ONLYDIR
                | WatchFlags::CREATE
                | WatchFlags::CLOSE_WRITE
                | WatchFlags::MOVED_TO,
        )?;
        let (queue, rx) = sync_channel::<Job>(4);
        std::thread::Builder::new()
            .name("screenshots".into())
            .spawn(move || {
                for Job {
                    source,
                    output,
                    frame: (hud, pos),
                } in rx
                {
                    let result = std::fs::create_dir_all(output.parent().unwrap())
                        .map_err(Into::into)
                        .and_then(|_| compose(&source, &output, &hud, pos, size));
                    match result {
                        Ok(()) => eprintln!("Buddy screenshot saved to {}", output.display()),
                        Err(e) => eprintln!("Buddy screenshot skipped: {e}"),
                    }
                }
            })?;
        Ok(Self {
            fd,
            dir,
            pending: HashMap::new(),
            queue,
            pixels: None,
        })
    }

    pub(in crate::hud) fn poll(&mut self, pos: (i32, i32)) {
        let mut buf = [MaybeUninit::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.fd, &mut buf);
        while let Ok(event) = reader.next() {
            let Some(name) = event.file_name().and_then(|n| n.to_str().ok()) else {
                continue;
            };
            let Some(output) = companion(&self.dir, name) else {
                continue;
            };
            let source = self.dir.join(name);
            let current = || self.pixels.clone().map(|pixels| (pixels, pos));
            // Pin the HUD at creation, then wait for Steam to finish writing.
            if event.events().contains(ReadFlags::CREATE) {
                self.pending.remove(&source);
                if self.pending.len() < 8
                    && let Some(frame) = current()
                {
                    self.pending.insert(source, frame);
                }
                continue;
            }
            let frame = if event.events().contains(ReadFlags::MOVED_TO) {
                current()
            } else {
                self.pending.remove(&source)
            };
            if let Some(frame) = frame
                && self
                    .queue
                    .try_send(Job {
                        source,
                        output,
                        frame,
                    })
                    .is_err()
            {
                eprintln!("Buddy screenshot skipped: encoder busy");
            }
        }
    }
}

#[test]
fn steam_write_keeps_initial_panel_and_ignores_old_shots() {
    use std::{fs, time::Duration};
    let dir = std::env::temp_dir().join(format!("buddy-watch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let old = dir.join("2071280_20261217000000_1.jpg");
    image::RgbImage::new(32, 32).save(&old).unwrap();
    let mut watcher = Watcher::open(dir.clone(), (32, 32)).unwrap();
    let white = image::Rgba([255, 255, 255, 255]);
    watcher.pixels = Some(RgbaImage::from_pixel(8, 8, white).into());
    let name = "2071280_20261217000001_1.png";
    let mut file = fs::File::create_new(dir.join(name)).unwrap();
    watcher.poll((4, 4));
    watcher.pixels = None;
    image::RgbImage::new(32, 32)
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    drop(file);
    watcher.poll((0, 0));
    let out = companion(&dir, name).unwrap();
    watcher.pixels = Some(RgbaImage::from_pixel(8, 8, white).into());
    let moved = "2071280_20261217000002_1.jpg";
    fs::rename(old, dir.join(moved)).unwrap();
    watcher.poll((0, 0));
    drop(watcher);
    for _ in 0..100 {
        if super::read(&companion(&dir, moved).unwrap()).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(super::read(&companion(&dir, moved).unwrap()).is_ok());
    assert_eq!(*super::read(&out).unwrap().get_pixel(4, 4), white);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
    fs::remove_dir_all(dir).unwrap();
}
