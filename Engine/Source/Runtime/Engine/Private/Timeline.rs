use crate::curve_float::UCurveFloat;
use core_uobject::{
    frame::{FGeneratedClassData, Value},
    package::FPackage,
    property::FPropertyTag,
};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

#[derive(Clone, Debug)]
pub struct FScriptDelegate {
    pub target: i32,
    pub method: String,
}

#[derive(Clone, Debug)]
enum FTimelineCurve {
    Float(UCurveFloat),
    Vector([Option<UCurveFloat>; 3]),
    LinearColor([Option<UCurveFloat>; 4]),
}

impl FTimelineCurve {
    /// Link the native curve subobject using its generated class export.
    fn load(class: &FGeneratedClassData, name: &str, kind: &str) -> Result<Self, String> {
        match kind {
            "FloatCurve" | "CurveFloat" => UCurveFloat::load(class, name).map(Self::Float),
            "VectorCurve" | "CurveVector" => {
                UCurveFloat::channels(class, name, "CurveVector").map(Self::Vector)
            }
            "LinearColorCurve" | "CurveLinearColor" => {
                UCurveFloat::channels(class, name, "CurveLinearColor").map(Self::LinearColor)
            }
            _ => Err(format!("Unknown timeline curve type {kind}")),
        }
        .map_err(|e| format!("Load {kind} {name}: {e}"))
    }

    /// Use the last authored key among all populated channels.
    fn end(&self) -> f32 {
        let channels: &[Option<UCurveFloat>] = match self {
            Self::Float(curve) => return curve.end(),
            Self::Vector(c) => c,
            Self::LinearColor(c) => c,
        };
        channels
            .iter()
            .flatten()
            .map(UCurveFloat::end)
            .fold(0., f32::max)
    }

    /// Write native property values before firing update delegates.
    fn sample(&self, time: f32) -> Value {
        let channel = |c: &Option<UCurveFloat>| c.as_ref().map_or(0., |curve| curve.eval(time));
        match self {
            Self::Float(curve) => Value::Float(curve.eval(time)),
            Self::Vector(c) => Value::Vector(std::array::from_fn(|i| f64::from(channel(&c[i])))),
            Self::LinearColor(c) => Value::Struct(
                "LinearColor".into(),
                c.iter()
                    .enumerate()
                    .map(|(i, v)| {
                        Value::Float(if i == 3 && v.is_none() {
                            1.
                        } else {
                            channel(v)
                        })
                    })
                    .collect(),
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct FTimelinePropertyTrack {
    curve: FTimelineCurve,
    property: Option<String>,
    delegate: Option<FScriptDelegate>,
}

#[derive(Clone, Debug)]
pub struct FTimeline {
    length: f32,
    rate: f32,
    position: f32,
    reverse: bool,
    playing: bool,
    looping: bool,
    owner: i32,
    direction: Option<String>,
    tracks: Vec<FTimelinePropertyTrack>,
    events: Vec<FTimelineEvent>,
    update: Option<FScriptDelegate>,
    finished: Option<FScriptDelegate>,
}

#[derive(Clone, Debug)]
struct FTimelineEvent {
    time: f32,
    callback: FScriptDelegate,
}

impl FTimelineEvent {
    /// Decode a placed event key and its dynamic function binding.
    fn read(map: &FPackage, row: &[FPropertyTag<'_>]) -> Result<Option<Self>, String> {
        let mut time = 0.;
        let mut callback = None;
        for field in row {
            match field.name.as_str() {
                "Time" => time = scalar(field).map_err(|e| format!("Event time: {e}"))?,
                "EventFunc" => {
                    callback = FScriptDelegate::read(map, field)
                        .map_err(|e| format!("Timeline event delegate: {e}"))?
                }
                _ => {}
            }
        }
        Ok(callback.map(|callback| Self { time, callback }))
    }
}

/// Read a finite scalar in serialized timeline units.
fn scalar(field: &FPropertyTag<'_>) -> Result<f32, String> {
    let value = f32::from_le_bytes(
        field
            .data
            .try_into()
            .map_err(|e| format!("Timeline {}: {e}", field.name))?,
    );
    if !value.is_finite() {
        return Err(format!("Invalid {}", field.name));
    }
    Ok(value)
}

/// Resolve optional FNames without treating NAME_None as a property.
fn field_name(map: &FPackage, field: &FPropertyTag<'_>) -> Result<Option<String>, String> {
    let name = map
        .names
        .resolve(&mut FArchive::new(field.data))
        .map_err(|e| format!("Name {}: {e}", field.name))?;
    Ok((name != "None").then_some(name))
}

impl FScriptDelegate {
    /// Decode an instance's serialized invocation list without retaining unbound entries.
    pub(crate) fn multicast(map: &FPackage, field: &FPropertyTag<'_>) -> Result<Vec<Self>, String> {
        let mut ar = FArchive::new(field.data);
        let count = ar
            .count("invocations")
            .map_err(|e| format!("Delegate count: {e}"))?;
        if count > (field.data.len() - ar.position) / 12 {
            return Err("Truncated invocation list".into());
        }
        let mut bindings = Vec::with_capacity(count);
        for i in 0..count {
            let target = ar.i32("target").map_err(|e| format!("Delegate {i}: {e}"))?;
            let method = map
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Listener {i}: {e}"))?;
            if target != 0 && method != "None" {
                map.object(target)
                    .map_err(|e| format!("Listener {method}: {e}"))?;
                bindings.push(Self { target, method });
            }
        }
        if ar.position != field.data.len() {
            return Err("Trailing multicast data".into());
        }
        Ok(bindings)
    }

    /// Recover an object and its event name from a serialized dynamic delegate.
    fn read(map: &FPackage, field: &FPropertyTag<'_>) -> Result<Option<Self>, String> {
        let mut ar = FArchive::new(field.data);
        let target = ar
            .i32("target")
            .map_err(|e| format!("Delegate {}: {e}", field.name))?;
        let method = map
            .names
            .resolve(&mut ar)
            .map_err(|e| format!("Delegate function: {e}"))?;
        if target == 0 || method == "None" {
            return Ok(None);
        }
        map.object(target)
            .map_err(|e| format!("Delegate {method}: {e}"))?;
        Ok(Some(Self { target, method }))
    }
}

impl FTimelinePropertyTrack {
    /// Link an imported track curve through its generated class package.
    fn read(
        map: &FPackage,
        row: &[FPropertyTag<'_>],
        classes: &[FGeneratedClassData],
    ) -> Result<Self, String> {
        let mut property = None;
        let mut delegate = None;
        let mut curve = None;
        for field in row {
            match field.name.as_str() {
                "FloatCurve" | "VectorCurve" | "LinearColorCurve" => {
                    let index = field
                        .object_index()
                        .map_err(|e| format!("Curve object: {e}"))?;
                    let name = map.object(index).map_err(|e| format!("Curve name: {e}"))?;
                    let mut outer = index;
                    for _ in 0..=map.imports.len() {
                        if outer >= 0 {
                            break;
                        }
                        outer = map
                            .imports
                            .get(outer.unsigned_abs() as usize - 1)
                            .ok_or("Missing curve import")?
                            .outer;
                        if outer < 0
                            && classes
                                .iter()
                                .any(|class| map.object(outer) == Ok(class.package_name.as_str()))
                        {
                            break;
                        }
                    }
                    let class = classes
                        .iter()
                        .find(|class| map.object(outer) == Ok(class.package_name.as_str()))
                        .ok_or_else(|| format!("External timeline curve {name}"))?;
                    curve = Some(
                        FTimelineCurve::load(class, name, &field.name)
                            .map_err(|e| format!("Load timeline track {name}: {e}"))?,
                    );
                }
                "FloatPropertyName" | "VectorPropertyName" | "LinearColorPropertyName" => {
                    property =
                        field_name(map, field).map_err(|e| format!("Track destination: {e}"))?
                }
                "InterpFunc" => {
                    delegate = FScriptDelegate::read(map, field)
                        .map_err(|e| format!("Track binding: {e}"))?
                }
                _ => {}
            }
        }
        Ok(Self {
            property,
            delegate,
            curve: curve.ok_or("Missing property track curve")?,
        })
    }
}

impl FTimeline {
    /// Instantiate an authored timeline on a newly spawned Blueprint object.
    pub fn template(
        class: &FGeneratedClassData,
        fields: &[FPropertyTag<'_>],
    ) -> Result<(String, Self), String> {
        let package = &class.package;
        let mut timeline = Self {
            length: 5.,
            rate: 1.,
            position: 0.,
            reverse: false,
            playing: false,
            looping: false,
            owner: class.owner,
            direction: None,
            tracks: Vec::new(),
            events: Vec::new(),
            update: None,
            finished: None,
        };
        let mut variable = None;
        for field in fields {
            match field.name.as_str() {
                "VariableName" => {
                    variable =
                        field_name(package, field).map_err(|e| format!("Template variable: {e}"))?
                }
                "TimelineLength" => {
                    timeline.length = scalar(field).map_err(|e| format!("Playback length: {e}"))?
                }
                "bLoop" => timeline.looping = field.flags & 16 != 0,
                "bAutoPlay" => timeline.playing = field.flags & 16 != 0,
                "DirectionPropertyName" => {
                    timeline.direction = field_name(package, field)
                        .map_err(|e| format!("Template direction: {e}"))?
                }
                "UpdateFunctionName" | "FinishedFunctionName" => {
                    let callback = field_name(package, field)
                        .map_err(|e| format!("Template callback: {e}"))?
                        .map(|method| FScriptDelegate {
                            target: class.owner,
                            method,
                        });
                    if field.name == "UpdateFunctionName" {
                        timeline.update = callback
                    } else {
                        timeline.finished = callback
                    }
                }
                "FloatTracks" | "VectorTracks" | "LinearColorTracks" => {
                    let (row_type, key) = match field.name.as_str() {
                        "VectorTracks" => ("TTVectorTrack", "CurveVector"),
                        "LinearColorTracks" => ("TTLinearColorTrack", "CurveLinearColor"),
                        _ => ("TTFloatTrack", "CurveFloat"),
                    };
                    for row in field
                        .structures(&package.names, package.summary.property_version(), row_type)
                        .map_err(|e| format!("Template tracks: {e}"))?
                    {
                        let curve = row
                            .iter()
                            .find(|t| t.name == key)
                            .ok_or("No timeline curve")?
                            .object_index()
                            .map_err(|e| format!("Track curve: {e}"))?;
                        let property = row
                            .iter()
                            .find(|t| t.name == "PropertyName")
                            .ok_or("Missing track destination")?;
                        let name = package
                            .object(curve)
                            .map_err(|e| format!("Curve name: {e}"))?;
                        timeline.tracks.push(FTimelinePropertyTrack {
                            curve: FTimelineCurve::load(class, name, key)
                                .map_err(|e| format!("Timeline {name}: {e}"))?,
                            property: field_name(package, property)
                                .map_err(|e| format!("Timeline output: {e}"))?,
                            delegate: None,
                        });
                    }
                }
                _ => {}
            }
        }
        if timeline.length < 0. {
            return Err("Invalid timeline length".into());
        }
        Ok((variable.ok_or("Unnamed timeline")?, timeline))
    }

    /// Restore an instance's tracks and multicast targets from TheTimeline.
    pub(crate) fn read(
        map: &FPackage,
        field: &FPropertyTag<'_>,
        classes: &[FGeneratedClassData],
        owner: i32,
    ) -> Result<Self, String> {
        let version = map.summary.property_version();
        let fields = FPropertyTag::fields(&mut FArchive::new(field.data), &map.names, version)
            .map_err(|e| format!("Timeline struct: {e}"))?;
        let mut timeline = Self {
            length: 5.,
            rate: 1.,
            position: 0.,
            reverse: false,
            playing: false,
            looping: false,
            owner,
            direction: None,
            tracks: Vec::new(),
            events: Vec::new(),
            update: None,
            finished: None,
        };
        let mut last_key = false;
        for tag in &fields {
            match tag.name.as_str() {
                "Length" => timeline.length = scalar(tag).map_err(|e| format!("Length: {e}"))?,
                "Position" => {
                    timeline.position = scalar(tag).map_err(|e| format!("Position: {e}"))?
                }
                "PlayRate" => timeline.rate = scalar(tag).map_err(|e| format!("Rate: {e}"))?,
                "bLooping" => timeline.looping = tag.flags & 16 != 0,
                "PlayingStateTracker" => match tag.data {
                    [state] => timeline.playing = state & 1 != 0,
                    data => return Err(format!("Invalid timeline state {data:?}")),
                },
                "bPlaying" => timeline.playing = tag.flags & 16 != 0,
                "bReversePlayback" => timeline.reverse = tag.flags & 16 != 0,
                "LengthMode" => {
                    last_key = field_name(map, tag)
                        .map_err(|e| format!("Length mode: {e}"))?
                        .as_deref()
                        == Some("TL_LastKeyFrame")
                }
                "PropertySetObject" => {
                    timeline.owner = tag
                        .object_index()
                        .map_err(|e| format!("Property target: {e}"))?
                }
                "DirectionPropertyName" => {
                    timeline.direction =
                        field_name(map, tag).map_err(|e| format!("Direction: {e}"))?
                }
                "TimelinePostUpdateFunc" => {
                    timeline.update =
                        FScriptDelegate::read(map, tag).map_err(|e| format!("Update: {e}"))?
                }
                "TimelineFinishedFunc" => {
                    timeline.finished =
                        FScriptDelegate::read(map, tag).map_err(|e| format!("Finish: {e}"))?
                }
                "InterpFloats" | "InterpVectors" | "InterpLinearColors" => {
                    let kind = match tag.name.as_str() {
                        "InterpVectors" => "TimelineVectorTrack",
                        "InterpLinearColors" => "TimelineLinearColorTrack",
                        _ => "TimelineFloatTrack",
                    };
                    for row in tag
                        .structures(&map.names, version, kind)
                        .map_err(|e| format!("Timeline tracks: {e}"))?
                    {
                        timeline.tracks.push(
                            FTimelinePropertyTrack::read(map, &row, classes)
                                .map_err(|e| format!("Timeline track: {e}"))?,
                        );
                    }
                }
                "Events" => {
                    for fields in tag
                        .structures(&map.names, version, "TimelineEventEntry")
                        .map_err(|e| format!("Event tracks: {e}"))?
                    {
                        if let Some(event) = FTimelineEvent::read(map, &fields)
                            .map_err(|e| format!("Event key: {e}"))?
                        {
                            timeline.events.push(event)
                        }
                    }
                }

                _ => {}
            }
        }
        if last_key {
            timeline.length = timeline
                .tracks
                .iter()
                .map(|t| t.curve.end())
                .chain(timeline.events.iter().map(|event| event.time))
                .fold(0., f32::max)
        }
        if timeline.length < 0. || timeline.owner != owner {
            return Err(format!("Invalid timeline for actor {owner}"));
        }
        Ok(timeline)
    }

    /// Seek a timeline immediately, including paused tracks and legacy two-argument calls.
    pub(crate) fn seek(
        &mut self,
        name: &str,
        args: &[Value],
        fields: &mut BTreeMap<String, Value>,
        calls: &mut Vec<(FScriptDelegate, Vec<Value>)>,
    ) -> Result<(), String> {
        let (position, events, update) = match (name, args) {
            ("SetPlaybackPosition", [Value::Float(position), Value::Bool(events)]) => {
                (*position, *events, true)
            }
            (
                "SetPlaybackPosition",
                [
                    Value::Float(position),
                    Value::Bool(events),
                    Value::Bool(update),
                ],
            ) => (*position, *events, *update),
            ("SetNewTime", [Value::Float(position)]) => {
                (position.clamp(0., self.length), false, true)
            }
            _ => return Err(format!("Invalid timeline seek {name} {args:?}")),
        };
        if !position.is_finite() {
            return Err("Invalid playback position".into());
        }
        let old = self.position;
        self.sample(position, fields, calls);
        if events {
            self.events_between(old, position, calls)
        }
        if update && let Some(binding) = &self.update {
            calls.push((binding.clone(), Vec::new()))
        }
        Ok(())
    }

    /// Sample the interpolated tracks before any event consumers inspect their fields.
    fn sample(
        &mut self,
        next: f32,
        fields: &mut BTreeMap<String, Value>,
        calls: &mut Vec<(FScriptDelegate, Vec<Value>)>,
    ) {
        self.position = next;
        for track in &self.tracks {
            let sample = track.curve.sample(next);
            if let Some(binding) = &track.delegate {
                calls.push((binding.clone(), vec![sample.clone()]))
            }
            if let Some(property) = &track.property {
                fields.insert(property.clone(), sample);
            }
        }
        if let Some(property) = &self.direction {
            fields.insert(property.clone(), Value::Int(i32::from(self.reverse)));
        }
    }

    /// Dispatch UTimelineComponent playback and query functions.
    pub fn invoke(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        match (name, args) {
            ("Play" | "PlayFromStart" | "Reverse" | "ReverseFromEnd", []) => {
                self.reverse = name.starts_with("Reverse");
                if name == "PlayFromStart" {
                    self.position = 0.
                }
                if name == "ReverseFromEnd" {
                    self.position = self.length
                }
                self.playing = true;
            }
            ("Stop", []) => self.playing = false,
            ("IsPlaying", []) => return Ok(Value::Bool(self.playing)),
            ("IsReversing", []) => return Ok(Value::Bool(self.reverse)),
            ("GetPlaybackPosition", []) => return Ok(Value::Float(self.position)),
            ("GetTimelineLength", []) => return Ok(Value::Float(self.length)),
            ("GetPlayRate", []) => return Ok(Value::Float(self.rate)),
            ("SetPlayRate", [Value::Float(value)]) if value.is_finite() => self.rate = *value,
            ("SetLooping", [Value::Bool(value)]) => self.looping = *value,
            ("IsLooping", []) => return Ok(Value::Bool(self.looping)),
            _ => return Err(format!("Unsupported timeline call {name} {args:?}")),
        }
        Ok(Value::Void)
    }

    /// Queue keys in stored order with a closed boundary at either end of playback.
    fn events_between(&self, old: f32, next: f32, calls: &mut Vec<(FScriptDelegate, Vec<Value>)>) {
        for event in &self.events {
            let fired = if self.reverse {
                event.time <= old && (event.time > next || (next == 0. && event.time == 0.))
            } else {
                event.time >= old
                    && (event.time < next || (next == self.length && event.time == self.length))
            };
            if fired {
                calls.push((event.callback.clone(), Vec::new()))
            }
        }
    }

    /// Advance once and queue post-update before completion, including the last sample.
    pub fn tick(
        &mut self,
        dt: f32,
        fields: &mut BTreeMap<String, Value>,
        calls: &mut Vec<(FScriptDelegate, Vec<Value>)>,
    ) -> Result<(), String> {
        if !self.playing {
            return Ok(());
        }
        let delta = dt * self.rate * if self.reverse { -1. } else { 1. };
        let mut next = self.position + delta;
        if !next.is_finite() {
            return Err("Timeline position overflow".into());
        }
        let mut from = self.position;
        let crossed = (delta > 0. && next > self.length) || (delta < 0. && next < 0.);
        if crossed && self.looping && self.length > 0. {
            let end = if delta > 0. { self.length } else { 0. };
            self.events_between(from, end, calls);
            from = self.length - end;
            next = next.rem_euclid(self.length);
            if next == 0. && delta > 0. {
                next = self.length
            }
        } else if crossed {
            next = next.clamp(0., self.length);
            self.playing = self.looping;
        }
        self.sample(next, fields, calls);
        self.events_between(from, next, calls);
        if let Some(binding) = &self.update {
            calls.push((binding.clone(), Vec::new()))
        }
        if !self.playing
            && let Some(binding) = &self.finished
        {
            calls.push((binding.clone(), Vec::new()))
        }
        Ok(())
    }
}
