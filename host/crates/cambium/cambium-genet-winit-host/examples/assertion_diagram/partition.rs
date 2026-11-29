// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use sceno::{
    Arrangement, AxisValue, Footprint, Partition, PartitionForm, Rect, Representation, Scene,
    Score, ScoreItem, Size2, SourceRef, Vec2,
};

use super::sources::{RECORDS, Record, source};

const PASSAGE_ADAPTER: &str = "assertion_diagram.passage";
pub const WIDTH: f32 = 330.0;

pub struct GroupTile {
    pub source_id: &'static str,
    pub title: &'static str,
    pub bounds: Rect,
    pub members: Vec<RecordTile>,
}

pub struct RecordTile {
    pub record_id: &'static str,
    pub bounds: Rect,
}

pub fn tiles(width: f32, height: f32) -> Result<Vec<GroupTile>, String> {
    passage_tiles(&RECORDS, width, height)
}

fn passage_tiles(records: &[Record], width: f32, height: f32) -> Result<Vec<GroupTile>, String> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("Partition needs a positive, finite viewport".into());
    }
    let mut score = Score::new(Arrangement::Partition(Partition {
        bounds: Rect::new(Vec2::ZERO, Size2::new(width, height)),
        whole: None,
        form: PartitionForm::Tiles,
        gap: 20.0,
    }));
    score.items = records
        .iter()
        .enumerate()
        .map(|(ordinal, record)| ScoreItem {
            source: SourceRef::new(PASSAGE_ADAPTER, record.id),
            ordinal: ordinal as u32,
            footprint: Footprint::Point,
            representation: Representation::Card,
            placement: Default::default(),
            layer: 0,
            visible: true,
            axis: Some(AxisValue::Categorical(record.source.into())),
            embedding: None,
            weight: Some(1.0),
        })
        .collect();

    let scene = scenomise::solve(&score);
    scene
        .regions
        .iter()
        .map(|region| {
            let label = region
                .label
                .as_deref()
                .ok_or("Partition group has no label")?;
            let bounds = region
                .contour
                .as_ref()
                .and_then(Footprint::bounds)
                .ok_or("Partition group has no tile contour")?;
            let owner = source(label).ok_or("Unknown Partition source")?;
            let members = region
                .members
                .iter()
                .map(|member| {
                    let item = scene
                        .items
                        .get(member.0 as usize)
                        .filter(|item| item.space == Scene::WORLD)
                        .ok_or("Partition group member has no world-space item")?;
                    let provenance = scene
                        .sources
                        .get(item.source.0 as usize)
                        .filter(|reference| reference.adapter == PASSAGE_ADAPTER)
                        .ok_or("Partition item has no passage provenance")?;
                    let record = records
                        .iter()
                        .find(|record| record.id == provenance.id && record.source == label)
                        .ok_or("Partition passage provenance does not match its group")?;
                    let local = item
                        .footprint
                        .bounds()
                        .ok_or("Partition item has no tile")?;
                    let bounds = Rect::new(item.transform.apply(local.origin), local.size);
                    Ok::<_, String>(RecordTile {
                        record_id: record.id,
                        bounds,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(GroupTile {
                source_id: owner.id,
                title: owner.title,
                bounds,
                members,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_area_follows_passage_count_and_members_keep_their_source_ids() {
        let (width, height) = (480.0, 340.0);
        let reordered = [RECORDS[2], RECORDS[0], RECORDS[1]];
        let groups = passage_tiles(&reordered, width, height).unwrap();
        assert_eq!(groups.len(), 2);
        for group in groups {
            let mut expected = RECORDS
                .iter()
                .filter(|record| record.source == group.source_id)
                .map(|record| record.id)
                .collect::<Vec<_>>();
            let mut placed = group
                .members
                .iter()
                .map(|member| member.record_id)
                .collect::<Vec<_>>();
            expected.sort_unstable();
            placed.sort_unstable();
            assert_eq!(placed, expected);
            let share = group.bounds.size.w * group.bounds.size.h / (width * height);
            assert!((share - expected.len() as f32 / RECORDS.len() as f32).abs() < 1e-5);
        }
    }
}
