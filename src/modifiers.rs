use std::{
    collections::HashMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime},
};

use evdev::{AttributeSetRef, Device, Key};

use crate::settings::ModifierKey;

const INPUT_DIR: &str = "/dev/input";
const RETRY_COOLDOWN: Duration = Duration::from_secs(1);

const ALL_MODIFIER_KEYS: &[Key] = &[
    Key::KEY_LEFTCTRL,
    Key::KEY_RIGHTCTRL,
    Key::KEY_LEFTSHIFT,
    Key::KEY_RIGHTSHIFT,
    Key::KEY_LEFTALT,
    Key::KEY_RIGHTALT,
    Key::KEY_LEFTMETA,
    Key::KEY_RIGHTMETA,
];

static TRACKER: LazyLock<Mutex<KeyboardTracker>> = LazyLock::new(|| Mutex::new(KeyboardTracker::new()));

pub fn is_modifier_pressed(modifier: ModifierKey) -> bool {
    let keys = keys_for_modifier(modifier);
    let Ok(mut tracker) = TRACKER.lock() else {
        return false;
    };
    tracker.is_any_pressed(keys)
}

fn keys_for_modifier(modifier: ModifierKey) -> &'static [Key] {
    match modifier {
        ModifierKey::Ctrl => &[Key::KEY_LEFTCTRL, Key::KEY_RIGHTCTRL],
        ModifierKey::Shift => &[Key::KEY_LEFTSHIFT, Key::KEY_RIGHTSHIFT],
        ModifierKey::Alt => &[Key::KEY_LEFTALT, Key::KEY_RIGHTALT],
        ModifierKey::Super => &[Key::KEY_LEFTMETA, Key::KEY_RIGHTMETA],
    }
}

struct CachedDevice {
    ino: u64,
    device: Device,
}

/// Caches open `evdev::Device` handles for keyboard-capable input devices.
///
/// Closing an `evdev` file descriptor invokes `synchronize_rcu()` in the Linux kernel
/// (`evdev_release`), which blocks for ~4–24 ms per device. Calling `evdev::enumerate()`
/// on every button press therefore stalls the GTK main thread for hundreds of milliseconds
/// on systems with dozens of `/dev/input/event*` nodes. Keeping only keyboard handles open
/// reduces modifier checks to a few microseconds (`EVIOCGKEY` ioctl), while any stale
/// handles removed on hot-unplug are dropped on a background thread.
struct KeyboardTracker {
    devices: HashMap<PathBuf, CachedDevice>,
    initialized: bool,
    last_dir_mtime: Option<SystemTime>,
    retry_after: Option<Instant>,
}

impl KeyboardTracker {
    fn new() -> Self {
        Self {
            devices: HashMap::new(),
            initialized: false,
            last_dir_mtime: None,
            retry_after: None,
        }
    }

    fn is_any_pressed(&mut self, keys: &[Key]) -> bool {
        self.ensure_fresh();

        let mut pressed = false;
        let mut stale_paths = Vec::new();

        for (path, cached) in &self.devices {
            match cached.device.get_key_state() {
                Ok(key_state) => {
                    if keys.iter().any(|&key| key_state.contains(key)) {
                        pressed = true;
                        break;
                    }
                }
                Err(e) => {
                    tracing::debug!(?path, %e, "evdev keyboard query failed, dropping stale handle");
                    stale_paths.push(path.clone());
                }
            }
        }

        if !stale_paths.is_empty() {
            let stale_devices: Vec<Device> = stale_paths
                .into_iter()
                .filter_map(|p| self.devices.remove(&p).map(|c| c.device))
                .collect();
            drop_in_background(stale_devices);
        }

        pressed
    }

    fn ensure_fresh(&mut self) {
        let dir_mtime = fs::metadata(INPUT_DIR).and_then(|m| m.modified()).ok();
        let mtime_changed = dir_mtime.is_some() && dir_mtime != self.last_dir_mtime;
        let retry_due = self.retry_after.is_some_and(|deadline| Instant::now() >= deadline);

        if !self.initialized || mtime_changed || retry_due {
            self.refresh(dir_mtime);
        }
    }

    fn refresh(&mut self, dir_mtime: Option<SystemTime>) {
        let current_nodes = scan_event_nodes(Path::new(INPUT_DIR));
        let mut to_drop = Vec::new();

        // Remove handles whose device node disappeared or was replaced by a new inode.
        let removed_paths: Vec<PathBuf> = self
            .devices
            .iter()
            .filter(|(path, cached)| {
                current_nodes
                    .get(*path)
                    .is_none_or(|(_, ino)| *ino != cached.ino)
            })
            .map(|(path, _)| path.clone())
            .collect();

        for path in removed_paths {
            if let Some(cached) = self.devices.remove(&path) {
                to_drop.push(cached.device);
            }
        }

        let mut saw_permission_denied = false;

        for (path, (event_name, ino)) in current_nodes {
            if self.devices.contains_key(&path) {
                continue;
            }

            if sysfs_supports_any_modifier(&event_name) == Some(false) {
                continue;
            }

            match Device::open(&path) {
                Ok(device) => {
                    if device.supported_keys().is_some_and(supports_any_modifier) {
                        self.devices.insert(path, CachedDevice { ino, device });
                    } else {
                        to_drop.push(device);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                    saw_permission_denied = true;
                }
                Err(e) => {
                    tracing::debug!(?path, %e, "skipping unreadable input device");
                }
            }
        }

        drop_in_background(to_drop);

        self.initialized = true;
        self.last_dir_mtime = dir_mtime;
        // Retry once after a short cooldown if a hot-plugged device briefly failed with EACCES
        // before udev finished applying `input` group permissions. Skip retrying when no
        // keyboards could be opened at all (e.g., user is not in the `input` group).
        self.retry_after = if saw_permission_denied && !self.devices.is_empty() {
            Some(Instant::now() + RETRY_COOLDOWN)
        } else {
            None
        };
    }
}

fn scan_event_nodes(input_dir: &Path) -> HashMap<PathBuf, (String, u64)> {
    let Ok(entries) = fs::read_dir(input_dir) else {
        return HashMap::new();
    };

    let mut nodes = HashMap::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_event_node_name(name) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            nodes.insert(entry.path(), (name.to_owned(), meta.ino()));
        }
    }
    nodes
}

fn is_event_node_name(name: &str) -> bool {
    name.strip_prefix("event")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn supports_any_modifier(keys: &AttributeSetRef<Key>) -> bool {
    ALL_MODIFIER_KEYS.iter().any(|&key| keys.contains(key))
}

fn sysfs_supports_any_modifier(event_name: &str) -> Option<bool> {
    let sysfs_path = format!("/sys/class/input/{event_name}/device/capabilities/key");
    let content = fs::read_to_string(sysfs_path).ok()?;
    Some(bitmap_supports_any_modifier(&content, usize::BITS))
}

fn bitmap_supports_any_modifier(bitmap: &str, word_bits: u32) -> bool {
    ALL_MODIFIER_KEYS
        .iter()
        .any(|key| bitmap_has_key(bitmap, key.code(), word_bits))
}

/// Evaluates whether `key_code` is set in a Linux sysfs input capability bitmap.
///
/// The kernel formats capability bitmaps as space-separated hex `unsigned long` words,
/// most-significant word first (`drivers/input/input.c`).
fn bitmap_has_key(bitmap: &str, key_code: u16, word_bits: u32) -> bool {
    if word_bits == 0 || word_bits > 64 {
        return false;
    }
    let word_index = usize::from(key_code) / (word_bits as usize);
    let bit_index = u32::from(key_code) % word_bits;

    let Some(word) = bitmap.split_whitespace().rev().nth(word_index) else {
        return false;
    };
    let Ok(value) = u64::from_str_radix(word, 16) else {
        return false;
    };
    (value & (1u64 << bit_index)) != 0
}

fn drop_in_background(devices: Vec<Device>) {
    if devices.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("evdev-close".to_string())
        .spawn(move || drop(devices));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_node_name_validation() {
        assert!(is_event_node_name("event0"));
        assert!(is_event_node_name("event31"));
        assert!(!is_event_node_name("event"));
        assert!(!is_event_node_name("event-foo"));
        assert!(!is_event_node_name("mouse0"));
        assert!(!is_event_node_name("mice"));
    }

    #[test]
    fn bitmap_64bit_detects_low_and_high_modifiers() {
        // KEY_LEFTCTRL = 29 (word 0, bit 29 -> 0x2000_0000)
        assert!(bitmap_has_key("0 20000000", Key::KEY_LEFTCTRL.code(), 64));
        assert!(bitmap_supports_any_modifier("0 20000000", 64));

        // KEY_RIGHTCTRL = 97 (word 1, bit 33 -> 0x2_0000_0000)
        assert!(bitmap_has_key("200000000 0", Key::KEY_RIGHTCTRL.code(), 64));
        assert!(bitmap_supports_any_modifier("200000000 0", 64));

        // KEY_LEFTMETA = 125 (word 1, bit 61 -> 0x2000_0000_0000_0000)
        assert!(bitmap_has_key("2000000000000000 0", Key::KEY_LEFTMETA.code(), 64));
        assert!(bitmap_supports_any_modifier("2000000000000000 0", 64));
    }

    #[test]
    fn bitmap_32bit_detects_multi_word_modifiers() {
        // KEY_LEFTCTRL = 29 (word 0, bit 29)
        assert!(bitmap_has_key("20000000", Key::KEY_LEFTCTRL.code(), 32));
        // KEY_RIGHTCTRL = 97 (word 3, bit 1 -> 0x2)
        assert!(bitmap_has_key("2 0 0 0", Key::KEY_RIGHTCTRL.code(), 32));
        assert!(bitmap_supports_any_modifier("2 0 0 0", 32));
        // KEY_LEFTMETA = 125 (word 3, bit 29 -> 0x2000_0000)
        assert!(bitmap_has_key("20000000 0 0 0", Key::KEY_LEFTMETA.code(), 32));
    }

    #[test]
    fn bitmap_rejects_non_keyboard_and_malformed_inputs() {
        // Lid switch / audio jack / mouse button bitmaps have no modifier bits
        assert!(!bitmap_supports_any_modifier("0", 64));
        assert!(!bitmap_supports_any_modifier("70000 0 0 0 0", 64));
        assert!(!bitmap_supports_any_modifier("", 64));
        assert!(!bitmap_supports_any_modifier("not-hex", 64));
    }
}
