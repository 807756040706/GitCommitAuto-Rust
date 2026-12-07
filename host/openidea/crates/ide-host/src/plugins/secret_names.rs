//! Declared secret families keep a names-only journal so uninstall can remove every keychain item.
use super::{api::Shared, providers::SECRETS_POINT};
use ide_plugin::HostError;
use parking_lot::Mutex;
use std::collections::BTreeSet;
use std::path::Path;
static JOURNAL_LOCK: Mutex<()> = Mutex::new(());
const FILE: &str = "secret-names.json";

pub(super) fn matches(declaration: &str, name: &str) -> bool {
    if declaration == name && !name.contains('*') {
        return true;
    }
    let Some(prefix) = declaration.strip_suffix('*') else {
        return false;
    };
    !prefix.is_empty()
        && name.len() <= 128
        && name.strip_prefix(prefix).is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

pub(super) fn names(data_dir: &Path, id: &str) -> Result<BTreeSet<String>, HostError> {
    let path = data_dir.join(id).join(FILE);
    super::install::check_not_symlink(&path).map_err(|_| HostError::Failed("unsafe secret journal".into()))?;
    match std::fs::read(&path) {
        Ok(bytes) if bytes.len() <= 256 * 1024 => serde_json::from_slice(&bytes)
            .map_err(|_| HostError::Failed("invalid secret journal; retained original".into())),
        Ok(_) => Err(HostError::Failed("secret journal exceeds limit".into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(_) => Err(HostError::Failed("cannot read secret journal".into())),
    }
}

pub(super) fn set(shared: &Shared, id: &str, name: &str, value: Option<&str>) -> Result<(), HostError> {
    let blocked = shared.secret_uninstalling.lock();
    if blocked.contains(id) {
        return Err(HostError::Cancelled);
    }
    let declarations = shared.ui.items(SECRETS_POINT, Some(id));
    if !declarations.iter().any(|s| matches(&s.key, name)) {
        return Err(HostError::NotFound("undeclared secret".into()));
    }
    // Fixed declarations already participate in uninstall and keep their existing value semantics.
    if declarations.iter().any(|s| s.key == name) {
        return shared.secrets.read().set(id, name, value).map_err(HostError::Failed);
    }
    if value.is_some_and(|v| v.len() > 8192 || v.chars().any(char::is_control)) {
        return Err(HostError::Failed("invalid secret value".into()));
    }
    let _guard = JOURNAL_LOCK.lock();
    let mut registered = names(&shared.data_dir, id)?;
    if !registered.contains(name) {
        if registered.len() >= 1024 {
            return Err(HostError::Failed("secret count exceeds limit".into()));
        }
        registered.insert(name.to_owned());
        let dir = shared.data_dir.join(id);
        super::install::check_not_symlink(&dir).map_err(|_| HostError::Failed("unsafe secret directory".into()))?;
        std::fs::create_dir_all(&dir).map_err(|_| HostError::Failed("cannot create secret journal".into()))?;
        let tmp = dir.join("secret-names.tmp");
        super::install::check_not_symlink(&tmp).map_err(|_| HostError::Failed("unsafe secret journal".into()))?;
        let bytes =
            serde_json::to_vec(&registered).map_err(|_| HostError::Failed("cannot encode secret names".into()))?;
        std::fs::write(&tmp, bytes)
            .and_then(|_| std::fs::rename(&tmp, dir.join(FILE)))
            .map_err(|_| HostError::Failed("cannot save secret names; key unchanged".into()))?;
    }
    shared.secrets.read().set(id, name, value).map_err(HostError::Failed)
}

#[cfg(test)]
mod tests {
    use super::matches;
    #[test]
    fn family_is_narrow_and_cannot_escape_its_namespace() {
        assert!(matches("api-profile-*", "api-profile-abc-123"));
        assert!(matches("token", "token"));
        for name in [
            "api-profile-",
            "api-profile-*",
            "api-profile-../token",
            "other-token",
            "api-profile-a/b",
            "api-profile-a\n",
        ] {
            assert!(!matches("api-profile-*", name), "{name}");
        }
        assert!(!matches("*", "anything"));
        assert!(!matches("token", "token-1"));
    }
}

#[cfg(test)]
mod journal_tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn names_only_journal_and_uninstall_barrier_cover_dynamic_keys() {
        let dir = tempfile::tempdir().unwrap();
        let ui = ide_extension::UiStore::new();
        let _decl = ui.insert(ide_extension::UiContribution {
            plugin_id: "test".into(),
            point: SECRETS_POINT.into(),
            key: "api-profile-*".into(),
            decl: serde_json::json!({}),
        });
        let _fixed = ui.insert(ide_extension::UiContribution {
            plugin_id: "test".into(),
            point: SECRETS_POINT.into(),
            key: "existing-token".into(),
            decl: serde_json::json!({}),
        });
        let shared = Shared::new(
            Arc::new(|_: Option<&str>, _: super::super::PluginEvent| {}),
            dir.path().to_path_buf(),
            Arc::default(),
            ui,
            Arc::default(),
            Arc::new(ide_extension::ExtensionRegistry::new()),
        );
        set(&shared, "test", "existing-token", Some(&"synthetic\n".repeat(1024))).unwrap();
        assert!(names(dir.path(), "test").unwrap().is_empty());
        set(&shared, "test", "api-profile-first", Some("synthetic-key")).unwrap();
        assert!(names(dir.path(), "test").unwrap().contains("api-profile-first"));
        let journal = std::fs::read_to_string(dir.path().join("test").join(FILE)).unwrap();
        assert!(!journal.contains("synthetic-key"));
        assert!(set(&shared, "test", "unrelated", Some("synthetic-key")).is_err());
        shared.secret_uninstalling.lock().insert("test".into());
        assert!(matches!(set(&shared, "test", "api-profile-second", Some("synthetic-key")), Err(HostError::Cancelled)));
        assert!(!names(dir.path(), "test").unwrap().contains("api-profile-second"));
    }
}
