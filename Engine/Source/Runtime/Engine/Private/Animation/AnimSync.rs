use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FAnimSyncMarker {
    pub name: String,
    pub time: f64,
    pub track: usize,
}

#[derive(Debug)]
pub struct FMarkerSyncAnimPosition<'a> {
    pub previous: &'a str,
    pub next: &'a str,
    pub fraction: f64,
    interval: usize,
}

#[derive(Default)]
pub struct FMarkerSyncData {
    pub markers: Vec<FAnimSyncMarker>,
}

impl FMarkerSyncData {
    /// Decode marker names and source seconds from editor sequence properties.
    pub fn read(pkg: &FPackage, fields: &[FPropertyTag<'_>], length: f64) -> Result<Self, String> {
        let Some(tag) = fields.iter().find(|f| f.name == "AuthoredSyncMarkers") else {
            return Ok(Self::default());
        };
        let rows = tag
            .structures(&pkg.names, pkg.summary.ue5, "AnimSyncMarker")
            .map_err(|e| format!("Marker array: {e}"))?;
        let mut markers = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let mut time = 0.;
            let mut track = 0;
            let mut name = None;
            for field in row {
                let mut ar = FArchive::new(field.data);
                match field.name.as_str() {
                    "MarkerName" => {
                        name = Some(
                            pkg.names
                                .resolve(&mut ar)
                                .map_err(|e| format!("Marker {index} name: {e}"))?,
                        )
                    }
                    "Time" => {
                        time = f64::from(f32::from_le_bytes(
                            field
                                .data
                                .try_into()
                                .map_err(|e| format!("Marker {index} time: {e}"))?,
                        ))
                    }
                    "TrackIndex" => {
                        track = ar
                            .count("track index")
                            .map_err(|e| format!("Marker {index} track: {e}"))?
                    }
                    _ => {}
                }
            }
            if !time.is_finite() || time < 0. || time > length + 1e-5 {
                return Err(format!("Marker {index} outside animation: {time}"));
            }
            let name = name.ok_or_else(|| format!("Marker {index} has no name"))?;
            markers.push(FAnimSyncMarker {
                name,
                time: time.min(length),
                track,
            })
        }
        markers.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(Self { markers })
    }

    /// Locate the bracketing pair on the cyclic sequence including the end-to-start interval.
    pub fn position(&self, phase: f64, length: f64) -> Option<FMarkerSyncAnimPosition<'_>> {
        let count = self.markers.len();
        if count == 0 || length <= 0. || !phase.is_finite() {
            return None;
        }
        let time = phase.clamp(0., 1.) * length;
        let interval = self.markers.partition_point(|m| m.time <= time);
        let a = &self.markers[(interval + count - 1) % count];
        let b = &self.markers[interval % count];
        let from = if interval == 0 {
            a.time - length
        } else {
            a.time
        };
        let to = if interval == count {
            b.time + length
        } else {
            b.time
        };
        if to <= from {
            return None;
        }
        Some(FMarkerSyncAnimPosition {
            previous: &a.name,
            next: &b.name,
            fraction: ((time - from) / (to - from)).clamp(0., 1.),
            interval,
        })
    }

    /// Find the matching marker pair nearest the follower's starting position.
    fn initial_interval(
        &self,
        initial: &FMarkerSyncAnimPosition<'_>,
        length: f64,
    ) -> Option<usize> {
        let n = self.markers.len();
        let mut nearest = None;
        let mut best = f64::INFINITY;
        for (i, a) in self.markers.iter().enumerate() {
            let j = (i + 1) % n;
            let b = &self.markers[j];
            if !a.name.eq_ignore_ascii_case(initial.previous)
                || !b.name.eq_ignore_ascii_case(initial.next)
            {
                continue;
            }
            let end = if j == 0 { b.time + length } else { b.time };
            let target = a.time + (end - a.time) * initial.fraction;
            let distance = target.min((length - target).abs());
            if distance < best {
                best = distance;
                nearest = Some(j);
            }
        }
        nearest
    }

    /// Advance through repeated marker names in order instead of choosing by normalized clip time.
    pub fn follow(
        &self,
        length: f64,
        leader: &Self,
        leader_length: f64,
        phase: f64,
    ) -> Option<f64> {
        let initial = leader.position(0., leader_length)?;
        let now = leader.position(phase, leader_length)?;
        let mut next = self.initial_interval(&initial, length)?;
        let n = self.markers.len();
        for marker in &leader.markers[initial.interval..now.interval] {
            if !self.markers[next].name.eq_ignore_ascii_case(&marker.name) {
                return None;
            }
            next = (next + 1) % n;
        }
        let a = &self.markers[(next + n - 1) % n];
        let b = &self.markers[next];
        if !a.name.eq_ignore_ascii_case(now.previous) || !b.name.eq_ignore_ascii_case(now.next) {
            return None;
        }
        let end = if next == 0 { b.time + length } else { b.time };
        let time = a.time + (end - a.time) * now.fraction;
        Some((time / length).rem_euclid(1.))
    }
}
