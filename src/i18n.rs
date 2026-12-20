// The same catalogs are used by Windows startup dialogs and the local web UI.
use super::*;
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
type Strings = BTreeMap<String, String>;
type Catalogs = BTreeMap<String, Strings>;
const BUILTIN: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/languages.rs"));

fn tag_ok(s: &str) -> bool {
    let mut tags = s.split('-');
    let first = tags.next().unwrap_or_default();
    s.len() <= 35
        && (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && tags.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}
fn parse(raw: &str) -> Option<Strings> {
    let mut data: Strings = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    data.retain(|_, v| {
        !v.trim().is_empty()
            && v.len() <= 2048
            && !v.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
    });
    data.get("_name").filter(|s| s.chars().count() <= 48)?;
    Some(data)
}
fn add_external(all: &mut Catalogs, dir: PathBuf) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten().take(128) {
        if all.len() >= BUILTIN.len() + 32 {
            break;
        }
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json")
            || !entry.file_type().is_ok_and(|t| t.is_file())
            || !entry.metadata().is_ok_and(|m| m.len() <= 65536)
        {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|p| p.to_str()) else {
            continue;
        };
        if !tag_ok(id) || all.keys().any(|k| k.eq_ignore_ascii_case(id)) {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path.as_path()) else {
            continue;
        };
        let Some(mut map) = parse(&raw) else { continue };
        map.retain(|k, _| all["en"].contains_key(k));
        all.insert(id.to_owned(), map);
    }
}
fn catalogs() -> &'static Catalogs {
    static LANGUAGES: OnceLock<Catalogs> = OnceLock::new();
    LANGUAGES.get_or_init(|| {
        let mut all = Catalogs::new();
        for &(id, raw) in BUILTIN {
            if let Some(data) = parse(raw) {
                all.insert(id.to_owned(), data);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                add_external(&mut all, dir.join("locales"));
            }
        }
        all
    })
}
fn preference() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Svyaz")
            .join("language.txt"),
    )
}
pub fn save(code: &str) -> Result<()> {
    ensure!(catalogs().contains_key(code), "err.save");
    std::fs::write(preference().context("err.save")?, code).context("err.save")
}
#[cfg(windows)]
fn system_language() -> String {
    let mut name = [0u16; 85];
    // SAFETY: name is a writable buffer of the supplied length.
    let n = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultLocaleName(
            name.as_mut_ptr(),
            name.len() as i32,
        )
    };
    if n > 1 {
        String::from_utf16_lossy(&name[..n as usize - 1])
    } else {
        String::new()
    }
}
#[cfg(not(windows))]
fn system_language() -> String {
    std::env::var("LANG")
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or("")
        .replace('_', "-")
}
fn resolve(tag: &str) -> Option<String> {
    let all = catalogs();
    let mut tag = tag;
    loop {
        if let Some(c) = all.keys().find(|k| k.eq_ignore_ascii_case(tag)) {
            return Some(c.clone());
        }
        if tag.eq_ignore_ascii_case("zh") {
            return Some("zh-Hans".into());
        }
        tag = tag.rsplit_once('-')?.0;
    }
}
fn selected() -> Option<String> {
    preference()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| resolve(s.trim()))
        .or_else(|| resolve(&system_language()))
}
pub fn packet() -> Value {
    json!({"type":"languages","selected":selected(),"catalogs":catalogs()})
}
pub fn error_key(e: &anyhow::Error) -> String {
    let key = e.to_string();
    if key.starts_with("err.") && catalogs()["en"].contains_key(&key) {
        key
    } else {
        "err.generic".into()
    }
}
pub fn native_error(e: &anyhow::Error) -> String {
    let lang = selected().unwrap_or_else(|| "en".into());
    let key = error_key(e);
    let all = catalogs();
    let msg = all[&lang].get(&key).unwrap_or(&all["en"][&key]);
    match e.root_cause().downcast_ref::<std::io::Error>() {
        Some(detail) => format!("{msg}\n{detail}"),
        None => msg.clone(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_catalogs() {
        let all = catalogs();
        let keys = all["en"].keys().collect::<Vec<_>>();
        for &(id, _) in BUILTIN {
            assert!(tag_ok(id));
            assert_eq!(all[id].keys().collect::<Vec<_>>(), keys, "{id}");
        }
        assert_eq!(resolve("uk-UA").as_deref(), Some("uk"));
        assert_eq!(resolve("zh-CN").as_deref(), Some("zh-Hans"));
    }
    #[test]
    fn external_languages() -> Result<()> {
        let folder = std::env::temp_dir().join(random_id());
        std::fs::create_dir(&folder)?;
        let mut all = catalogs().clone();
        let partial = r#"{"_name":"Italiano","save":"Salva","extra":"ignored"}"#;
        std::fs::write(folder.join("it.json"), partial)?;
        std::fs::write(folder.join("en.json"), partial)?;
        std::fs::write(folder.join("xx.json"), "invalid")?;
        add_external(&mut all, folder.clone());
        assert_eq!(all["it"]["save"], "Salva");
        assert_eq!(all["it"].len(), 2);
        assert_eq!(all["en"]["save"], "Save");
        assert!(!all.contains_key("xx"));
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
}
