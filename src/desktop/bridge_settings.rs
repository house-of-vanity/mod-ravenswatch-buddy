use super::source::Source;
use crate::{Result, bridge::preferences::Preferences};

const CONFIG: &str = r#"set -eu
case "${RW_BUDDY_HOME:-}" in
 /*) dir="$RW_BUDDY_HOME/config";;
 *) case "${XDG_CONFIG_HOME:-}" in
    /*) dir="$XDG_CONFIG_HOME/ravenswatch-buddy";;
    *) dir="$HOME/.config/ravenswatch-buddy";;
    esac;;
esac
file="$dir/bridge.json"
"#;

fn script(change: Option<Preferences>) -> Result<String> {
    let mut command = CONFIG.to_string();
    if let Some(value) = change {
        let data = serde_json::to_string(&value)?;
        // Only numeric limits and boolean switches can be serialized here.
        if data.contains('\'') {
            return Err("Invalid Bridge settings".into());
        }
        command.push_str(&format!(
            r#"umask 077
mkdir -p "$dir"
tmp=$(mktemp "$dir/.bridge.XXXXXXXX")
trap 'rm -f -- "$tmp"' EXIT
printf '%s' '{data}' > "$tmp"
test ! -d "$file"
mv -f "$tmp" "$file"
"#
        ));
    }
    command.push_str(r#"if [ -f "$file" ]; then cat "$file"; elif [ ! -e "$file" ]; then printf missing; else exit 1; fi"#);
    Ok(command)
}

impl Source {
    pub(super) fn configurable(&self) -> bool {
        !self.all_devices && (self.host.is_some() || (self.local && !cfg!(target_os = "macos")))
    }
    pub(super) fn bridge_settings(&self, change: Option<Preferences>) -> Result<Preferences> {
        if !self.configurable() {
            return Err("Select a gaming device first".into());
        }
        let result = if let Some(host) = &self.host {
            let data = Self::ssh(host, &script(change)?, 4096)?;
            if data == b"missing" && change.is_none() {
                Preferences::default()
            } else {
                Preferences::decode(&data)?
            }
        } else {
            let dir = &crate::paths::current()?.config;
            if let Some(value) = change {
                value.write(dir)?
            }
            Preferences::read(dir)?
        };
        if change.is_some_and(|v| v != result) {
            return Err("Bridge settings could not be verified".into());
        }
        Ok(result)
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub devices: bool,
    pub saved: Option<Preferences>,
    pub draft: Preferences,
    pub busy: bool,
    pub error: Option<String>,
}

#[cfg(all(test, unix))]
#[test]
fn remote_apply_matches_local_and_leaves_desktop_configuration_alone() {
    let tmp = crate::library::tests::Temp::new();
    let dir = tmp.0.join("config");
    let run = |value| {
        let output = std::process::Command::new("sh")
            .env("RW_BUDDY_HOME", &tmp.0)
            .args(["-c", &script(value).unwrap()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    assert_eq!(run(None), b"missing");
    assert!(!dir.exists());
    let value = Preferences {
        backup_saves: true,
        keep_runs: 20,
        keep_saves: 50,
        hide_overlay: true,
        screenshots: Some(true),
    };
    assert_eq!(Preferences::decode(&run(Some(value))).unwrap(), value);
    assert_eq!(Preferences::read(&dir).unwrap(), value);
    std::fs::write(dir.join("settings.json"), "desktop").unwrap();
    Preferences::default().write(&dir).unwrap();
    assert_eq!(
        Preferences::decode(&run(None)).unwrap(),
        Preferences::default()
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("settings.json")).unwrap(),
        "desktop"
    );
}
