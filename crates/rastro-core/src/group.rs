//! Grouping source files into assets.
//!
//! One moment can produce several files: a Live Photo's still and motion, a RAW+JPEG pair, an
//! edited variant. They become one asset with several resources. Files are tied together by
//! the source's group hint when there is one, and otherwise by folder plus file stem
//! (`IMG_1234.HEIC` and `IMG_1234.MOV`). A hint found on any file of a stem applies to all of
//! them, so a still with a hint and its motion without one still end up together.

use std::collections::HashMap;

use crate::model::{MediaKind, SourceItem};

pub(crate) struct Group<'a> {
    /// Stable key for the group within its source.
    pub key: String,
    /// The file that represents the asset: the first photo by name, else the first video.
    pub primary: &'a SourceItem,
    pub members: Vec<&'a SourceItem>,
}

impl Group<'_> {
    pub fn has_photo(&self) -> bool {
        self.members
            .iter()
            .any(|item| item.kind == MediaKind::Photo)
    }

    pub fn has_video(&self) -> bool {
        self.members
            .iter()
            .any(|item| item.kind == MediaKind::Video)
    }
}

fn stem_key(item: &SourceItem) -> String {
    let path = item.source_path.to_lowercase();
    match path.rsplit_once('.') {
        Some((stem, _extension)) => format!("stem:{stem}"),
        None => format!("stem:{path}"),
    }
}

pub(crate) fn group_items(items: &[SourceItem]) -> Vec<Group<'_>> {
    let mut hint_for_stem: HashMap<String, &str> = HashMap::new();
    for item in items {
        if let Some(hint) = item.group_hint.as_deref().filter(|hint| !hint.is_empty()) {
            hint_for_stem.entry(stem_key(item)).or_insert(hint);
        }
    }

    let mut order: Vec<String> = Vec::new();
    let mut members: HashMap<String, Vec<&SourceItem>> = HashMap::new();
    for item in items {
        let stem = stem_key(item);
        let key = match item.group_hint.as_deref().filter(|hint| !hint.is_empty()) {
            Some(hint) => format!("group:{hint}"),
            None => match hint_for_stem.get(&stem) {
                Some(hint) => format!("group:{hint}"),
                None => stem,
            },
        };
        members
            .entry(key.clone())
            .or_insert_with(|| {
                order.push(key);
                Vec::new()
            })
            .push(item);
    }

    order
        .into_iter()
        .filter_map(|key| {
            let mut group = members.remove(&key)?;
            group.sort_by(|a, b| a.file_name.cmp(&b.file_name));
            let primary = group
                .iter()
                .find(|item| item.kind == MediaKind::Photo)
                .or_else(|| group.first())
                .copied()?;
            Some(Group {
                key,
                primary,
                members: group,
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::Camera;

    pub fn item(path: &str, kind: MediaKind, hint: Option<&str>) -> SourceItem {
        let file_name = path.rsplit('/').next().unwrap_or(path).to_string();
        SourceItem {
            source_item_id: format!("{path}|1000"),
            file_name,
            source_path: path.to_string(),
            kind,
            size: 1000,
            width: 3024,
            height: 4032,
            duration_seconds: (kind == MediaKind::Video).then_some(2.8),
            capture: None,
            location: None,
            camera: Camera::default(),
            group_hint: hint.map(str::to_string),
            thumbnail: None,
        }
    }

    #[test]
    fn live_photo_parts_group_by_hint_or_stem() {
        let items = vec![
            item("DCIM/100APPLE/IMG_0001.HEIC", MediaKind::Photo, Some("A")),
            item("DCIM/100APPLE/IMG_0001.MOV", MediaKind::Video, None),
            item("DCIM/100APPLE/IMG_0002.HEIC", MediaKind::Photo, None),
            item("DCIM/100APPLE/IMG_0002.MOV", MediaKind::Video, None),
            item("DCIM/100APPLE/IMG_0003.MOV", MediaKind::Video, None),
            item("DCIM/101APPLE/IMG_0001.HEIC", MediaKind::Photo, None),
        ];
        let groups = group_items(&items);
        let shape: Vec<(usize, &str)> = groups
            .iter()
            .map(|group| (group.members.len(), group.primary.source_path.as_str()))
            .collect();
        assert_eq!(
            shape,
            vec![
                (2, "DCIM/100APPLE/IMG_0001.HEIC"),
                (2, "DCIM/100APPLE/IMG_0002.HEIC"),
                (1, "DCIM/100APPLE/IMG_0003.MOV"),
                (1, "DCIM/101APPLE/IMG_0001.HEIC"),
            ]
        );
        assert!(groups[0].has_photo() && groups[0].has_video());
        assert_eq!(groups[0].key, "group:A");
    }
}
