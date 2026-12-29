//! Resolve the newest pack for each direction against the active Argos runtime.
use super::*;
use std::collections::BTreeMap;
use versions::number;

#[derive(Default, Clone, Debug, serde::Deserialize)]
pub struct Pack {
    pub from_code: String,
    pub to_code: String,
    pub from_name: String,
    pub to_name: String,
    #[serde(default)]
    pub package_version: String,
    #[serde(default)]
    pub argos_version: String,
    #[serde(default)]
    pub(super) links: Vec<String>,
    #[serde(skip)]
    pub installed: bool,
    #[serde(skip)]
    pub installed_version: Option<String>,
    #[serde(skip)]
    pub incompatible: bool,
}

impl Pack {
    pub fn id(&self) -> String {
        format!("{}-{}", self.from_code, self.to_code)
    }
    pub fn label(&self) -> String {
        format!("{} → {}", self.from_name, self.to_name)
    }
    // The index declares the intended runtime, not a formal compatibility range.
    // Treat it as a floor. Legacy packs without this field remain usable.
    pub(super) fn compatible_with(&self, version: &str) -> bool {
        self.argos_version.is_empty()
            || (number(&self.argos_version).is_some()
                && number(&self.argos_version) <= number(version))
    }
    pub fn version_key(&self) -> Option<[u32; 3]> {
        number(&self.package_version)
    }
    pub fn update_available(&self) -> bool {
        self.installed
            && !self.incompatible
            && !self.links.is_empty()
            && self
                .installed_version
                .as_deref()
                .and_then(number)
                .is_some_and(|v| number(&self.package_version).is_some_and(|new| new > v))
    }
    pub fn downloadable(&self) -> bool {
        !self.incompatible && (!self.installed || self.update_available())
    }
}

#[derive(Default, Clone)]
pub struct Catalog {
    pub ready: bool,
    pub uv_version: Option<String>,
    pub argos_version: Option<String>,
    pub packs: Vec<Pack>,
}

async fn installed(root: &Path, id: &str) -> Option<Pack> {
    let dir = root.join(id);
    if !pack_ready(&dir) {
        return None;
    }
    let data = tokio::fs::read(dir.join("metadata.json")).await.ok()?;
    let pack: Pack = serde_json::from_slice(&data).ok()?;
    (pack.id() == id).then_some(pack)
}

pub(super) async fn usable(root: &Path, id: &str, version: &str) -> bool {
    installed(root, id)
        .await
        .is_some_and(|p| p.compatible_with(version))
}

fn resolve(available: Vec<Pack>, local: Vec<Pack>, version: Option<&str>) -> Vec<Pack> {
    let compatible = |p: &Pack| version.is_none_or(|v| p.compatible_with(v));
    let mut pairs = BTreeMap::<String, Pack>::new();
    for mut pack in available {
        if !valid(&pack.from_code)
            || !valid(&pack.to_code)
            || !pack.links.iter().any(|u| u.starts_with("https://"))
        {
            continue;
        }
        pack.incompatible = !compatible(&pack);
        // Prefer a usable release over a newer one built for another runtime.
        let rank = |p: &Pack| (!p.incompatible, number(&p.package_version));
        let id = pack.id();
        if pairs.get(&id).is_none_or(|other| rank(&pack) > rank(other)) {
            pairs.insert(id, pack);
        }
    }
    for mut installed in local {
        let id = installed.id();
        installed.installed_version = Some(installed.package_version.clone());
        installed.incompatible = !compatible(&installed);
        installed.installed = !installed.incompatible;
        if let Some(candidate) = pairs.get_mut(&id)
            && !candidate.incompatible
            && (installed.incompatible
                || number(&candidate.package_version) > number(&installed.package_version))
        {
            candidate.installed_version = installed.installed_version;
            candidate.installed = installed.installed;
        } else {
            pairs.insert(id, installed);
        }
    }
    let mut packs: Vec<_> = pairs.into_values().collect();
    packs.sort_by_key(|p| (!p.installed, p.incompatible, p.label()));
    packs
}

pub async fn catalog(
    paths: &AppPaths,
    refresh: bool,
    progress: &Progress<'_>,
) -> Result<Catalog, String> {
    let path = paths.cache_dir.join("argos/index.json");
    let bytes = if refresh {
        download(INDEX, "Refreshing Argos language packs", progress).await?
    } else {
        match tokio::fs::read(&path).await {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => b"[]".to_vec(),
            Err(e) => return Err(err(e)),
        }
    };
    let available = match serde_json::from_slice::<Vec<Pack>>(&bytes) {
        Ok(packs) => packs,
        Err(e) if refresh => return Err(err(e)),
        Err(_) => Vec::new(),
    };
    if refresh {
        tokio::fs::create_dir_all(paths.cache_dir.join("argos"))
            .await
            .map_err(err)?;
        tokio::fs::write(&path, bytes).await.map_err(err)?;
    }
    let (uv_version, argos_version) = runtime::inspect(paths).await;
    let active = runtime::active_version(paths).await;
    let ready = active.is_some() && active == argos_version;
    let root = folder(paths);
    let mut local = Vec::new();
    if let Ok(mut dirs) = tokio::fs::read_dir(&root).await {
        while let Some(dir) = dirs.next_entry().await.map_err(err)? {
            let id = dir.file_name().to_string_lossy().into_owned();
            if id
                .split_once('-')
                .is_some_and(|(a, b)| valid(a) && valid(b))
                && let Some(pack) = installed(&root, &id).await
            {
                local.push(pack);
            }
        }
    }
    let packs = resolve(available, local, argos_version.as_deref());
    Ok(Catalog {
        ready,
        uv_version,
        argos_version,
        packs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(release: &str, target: &str) -> Pack {
        Pack {
            from_code: "en".into(),
            to_code: "sw".into(),
            argos_version: target.into(),
            package_version: release.into(),
            links: vec!["https://example.invalid".into()],
            ..Default::default()
        }
    }

    #[test]
    fn highest_compatible_pack_wins_and_can_update() {
        let available = vec![
            pack("1.10", "1.9.0"),
            pack("2.0", "1.11"),
            pack("1.9", "1.9"),
        ];
        let local = vec![pack("1.9", "")];
        let pairs = resolve(available.clone(), local, Some("1.10.0"));
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].package_version, "1.10");
        assert!(pairs[0].installed && pairs[0].update_available() && pairs[0].downloadable());
        let current = resolve(available, vec![pack("1.10", "1.9")], Some("1.10.0"));
        assert!(!current[0].downloadable());
    }

    #[test]
    fn installed_metadata_wins_when_the_index_lists_a_different_target() {
        // The published en-sw 1.11 archive targets 1.5 internally.
        let index = vec![pack("1.11", "1.11")];
        let before = resolve(index.clone(), vec![], Some("1.9.6"));
        assert!(before[0].incompatible);
        let after = resolve(index, vec![pack("1.11", "1.5")], Some("1.9.6"));
        assert!(after[0].installed && !after[0].incompatible);
        assert!(!after[0].downloadable());
    }

    #[test]
    fn runtime_switch_preserves_local_packs_and_offers_compatible_replacement() {
        let local = vec![pack("2.0", "1.11")];
        let disabled = resolve(vec![], local.clone(), Some("1.9.6"));
        assert!(disabled[0].incompatible);
        assert!(!disabled[0].installed && !disabled[0].downloadable());
        assert_eq!(disabled[0].installed_version.as_deref(), Some("2.0"));
        let replacement = resolve(vec![pack("1.0", "1.9")], local.clone(), Some("1.9.6"));
        assert!(replacement[0].downloadable() && !replacement[0].installed);
        assert_eq!(replacement[0].package_version, "1.0");
        let restored = resolve(vec![], local, Some("1.11.0"));
        assert!(restored[0].installed && !restored[0].incompatible);
        assert!(!pack("1.0", "bad").compatible_with("1.11.0"));
        assert!(pack("1.0", "").compatible_with("1.9.0"));
    }
}
