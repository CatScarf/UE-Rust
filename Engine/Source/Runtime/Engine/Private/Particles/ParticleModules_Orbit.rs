use super::{
    FParticlePackage,
    distribution::FRawDistribution,
    sprite::{flag, input},
};
use core_uobject::property::FPropertyTag as Tag;
use ue_core::transform::FQuat;

struct FOrbitOptions {
    spawn: bool,
    update: bool,
    emitter_time: bool,
    distribution: FRawDistribution<3>,
}

impl FOrbitOptions {
    /// Read the distribution together with its independent time and processing flags.
    fn read(
        source: &FParticlePackage,
        tags: &[Tag<'_>],
        key: &str,
        options: &str,
    ) -> Result<Self, String> {
        let fields = tags
            .iter()
            .find(|f| f.name == options)
            .map(|tag| source.nested(tag))
            .transpose()
            .map_err(|e| format!("Orbit {options}: {e}"))?
            .unwrap_or_default();
        let distribution = if tags.iter().any(|f| f.name == key) {
            input(source, tags, key, [0.; 3]).map_err(|e| format!("Orbit {key}: {e}"))?
        } else {
            FRawDistribution::uniform(
                [0.; 3],
                if key == "OffsetAmount" {
                    [0., 50., 0.]
                } else {
                    [1.; 3]
                },
            )
        };
        Ok(Self {
            spawn: flag(&fields, "bProcessDuringSpawn", true),
            update: flag(&fields, "bProcessDuringUpdate", false),
            emitter_time: flag(&fields, "bUseEmitterTime", false),
            distribution,
        })
    }

    /// Select emitter phase or normalized particle age for this channel group.
    fn sample(&self, phase: f32, age: f32, random: &mut impl FnMut() -> f32) -> [f32; 3] {
        self.distribution
            .spawn(if self.emitter_time { phase } else { age }, random)
    }
}

pub(super) struct UParticleModuleOrbit {
    channels: [FOrbitOptions; 3],
    chain: EOrbitChainMode,
}

enum EOrbitChainMode {
    Add,
    Scale,
    Link,
}

#[derive(Default)]
pub(super) struct FOrbitChainModuleInstancePayload {
    base: [[f32; 3]; 3],
    rotation: [f32; 3],
}

impl UParticleModuleOrbit {
    /// Decode the chain operation and its three vector distributions.
    pub(super) fn read(source: &FParticlePackage, tags: &[Tag<'_>]) -> Result<Self, String> {
        let method = tags
            .iter()
            .find(|f| f.name == "ChainMode")
            .map(|tag| source.name(tag))
            .transpose()
            .map_err(|e| format!("Read orbit chain: {e}"))?;
        let chain = match method.as_deref().and_then(|s| s.rsplit("::").next()) {
            None | Some("EOChainMode_Add") => EOrbitChainMode::Add,
            Some("EOChainMode_Scale") => EOrbitChainMode::Scale,
            Some("EOChainMode_Link") => EOrbitChainMode::Link,
            Some(other) => return Err(format!("Unexpected orbit mode {other}")),
        };
        Ok(Self {
            chain,
            channels: [
                FOrbitOptions::read(source, tags, "OffsetAmount", "OffsetOptions")
                    .map_err(|e| format!("Offset: {e}"))?,
                FOrbitOptions::read(source, tags, "RotationAmount", "RotationOptions")
                    .map_err(|e| format!("Rotation: {e}"))?,
                FOrbitOptions::read(source, tags, "RotationRateAmount", "RotationRateOptions")
                    .map_err(|e| format!("Rate: {e}"))?,
            ],
        })
    }

    /// Keep spawn values independent from per-frame modulation.
    pub(super) fn spawn(
        &self,
        phase: f32,
        random: &mut impl FnMut() -> f32,
    ) -> FOrbitChainModuleInstancePayload {
        let base = std::array::from_fn(|i| {
            let channel = &self.channels[i];
            if channel.spawn {
                channel.sample(phase, 0., random)
            } else {
                [0.; 3]
            }
        });
        FOrbitChainModuleInstancePayload {
            base,
            rotation: base[1],
        }
    }
}

#[derive(Default)]
struct FOrbitTransform {
    offset: [f32; 3],
    turns: [f32; 3],
    rate: [f32; 3],
    basis: Option<FQuat>,
    result: [f32; 3],
}

impl FOrbitTransform {
    /// Combine adjacent modules until a link starts a new rotating frame.
    fn accumulate(&mut self, values: [[f32; 3]; 3], scale: bool) {
        for (row, src) in [&mut self.offset, &mut self.turns, &mut self.rate]
            .into_iter()
            .zip(values)
        {
            for (dst, v) in row.iter_mut().zip(src) {
                if scale { *dst *= v } else { *dst += v }
            }
        }
    }

    /// Integrate turns and compose Euler rotations in the preceding link's coordinate frame.
    fn finish(&mut self, payload: &mut FOrbitChainModuleInstancePayload, delta: f32) {
        let turns = std::array::from_fn(|i| self.turns[i] + self.rate[i] * delta);
        payload.rotation = turns;
        let mut offset = self.offset.map(f64::from);
        if turns.iter().any(|x| x.abs() > 1e-4) {
            let mut axes = turns.map(f64::from);
            if let Some(previous) = self.basis {
                axes = previous.rotate(axes)
            }
            let [roll, pitch, yaw] = axes.map(|x| x * 360.);
            let rotation = FQuat::from_rotator([pitch, yaw, roll]);
            let basis = self
                .basis
                .map_or(rotation, |previous| rotation.compose(previous));
            self.basis = Some(basis);
            offset = basis.rotate(offset);
        }
        for (dst, v) in self.result.iter_mut().zip(offset) {
            *dst += v as f32
        }
        self.offset = [0.; 3];
        self.rate = [0.; 3];
        self.turns = [0.; 3];
    }
}

impl FOrbitChainModuleInstancePayload {
    /// Update active payloads without applying orbit displacement to the simulated particle origin.
    pub(super) fn advance(
        modules: &[UParticleModuleOrbit],
        rows: &mut [Self],
        phase: f32,
        age: f32,
        delta: f32,
        random: &mut impl FnMut() -> f32,
    ) -> [f32; 3] {
        let mut transform = FOrbitTransform::default();
        for (i, module) in modules.iter().enumerate() {
            if i > 0 && matches!(module.chain, EOrbitChainMode::Link) {
                transform.finish(&mut rows[i - 1], delta)
            }
            let mut values = rows[i].base;
            values[1] = rows[i].rotation;
            for (value, channel) in values.iter_mut().zip(&module.channels) {
                if channel.update {
                    for (dst, v) in value.iter_mut().zip(channel.sample(phase, age, random)) {
                        *dst += v
                    }
                }
            }
            transform.accumulate(values, matches!(module.chain, EOrbitChainMode::Scale));
        }
        if let Some(last) = rows.last_mut() {
            transform.finish(last, delta)
        }
        transform.result
    }
}
