//! One plugin-wide tag catalog. Project records retain only commit output/draft ownership.
use crate::domain::{ProjectState, validate_tag};
use openidea_plugin::{Error, host};
use serde::{Deserialize, Serialize};

pub const KEY: &str = "global-iteration-tags";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    version: u32,
    pub tags: Vec<String>,
    pub selected: String,
}

fn validate(tags: &[String], selected: &str) -> Result<(), Error> {
    let mut seen = std::collections::HashSet::new();
    for tag in tags {
        validate_tag(tag)?;
        if !seen.insert(tag.as_str()) {
            return Err("全局标签数据含有重复项，已保留原数据".into());
        }
    }
    if !selected.is_empty() && !seen.contains(selected) {
        return Err("全局选中标签无效，已保留原数据".into());
    }
    Ok(())
}

pub fn write(tags: &[String], selected: &str) -> Result<(), Error> {
    validate(tags, selected)?;
    let value = Tags {
        version: 1,
        tags: tags.to_vec(),
        selected: selected.into(),
    };
    let json =
        serde_json::to_string(&value).map_err(|_| Error::Invalid("无法保存全局标签".into()))?;
    // Catalog and selection become authoritative in one storage write, including an empty catalog.
    host::storage::set(KEY, &json)?;
    host::refresh_view("commit-tool");
    Ok(())
}

pub fn load(preferred_project: &str) -> Result<Tags, Error> {
    if let Some(raw) = host::storage::get(KEY)? {
        let value: Tags = serde_json::from_str(&raw)
            .map_err(|_| Error::Invalid("全局标签数据损坏，已保留原数据，请备份后修复".into()))?;
        if value.version != 1 {
            return Err("无法识别全局标签版本，未覆盖原数据".into());
        }
        validate(&value.tags, &value.selected)?;
        return Ok(value);
    }
    let mut keys = host::storage::keys("project-")?;
    keys.sort();
    // Preserve the selection of the first opened project when upgrading.
    if let Some(index) = keys.iter().position(|key| key == preferred_project) {
        let key = keys.remove(index);
        keys.insert(0, key);
    }
    let mut value = Tags {
        version: 1,
        tags: Vec::new(),
        selected: String::new(),
    };
    for key in keys {
        let Some(raw) = host::storage::get(&key)? else {
            continue;
        };
        let state = ProjectState::decode(&raw)?;
        if state.version != 1 {
            return Err("全局标签记录缺失，已保留项目数据，请从备份恢复".into());
        }
        for tag in state.tags {
            if !value.tags.contains(&tag) {
                value.tags.push(tag);
            }
        }
        if value.selected.is_empty() {
            value.selected = state.selected;
        }
    }
    // Do not truncate old catalogs or change old project records during migration.
    write(&value.tags, &value.selected)?;
    Ok(value)
}
