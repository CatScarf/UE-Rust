use crate::decal_component::UDecalComponent;
use crate::material_compiler::FMaterialProgram;
use std::sync::Arc;
use ue_core::transform::FTransform;

#[derive(Clone)]
pub struct FDecalSceneProxy {
    pub box_transform: FTransform,
    pub decal_size: [f64; 3],
    pub bounds_center: [f64; 3],
    pub bounds_extent: [f32; 3],
    pub bounds_radius: f32,
    pub sort_order: i32,
    pub fade_screen_size: f32,
    pub fade_start_delay: f32,
    pub inv_fade_duration: f32,
    pub fade_in_start_delay: f32,
    pub inv_fade_in_duration: f32,
    pub decal_color: [f32; 4],
    pub visible: bool,
    pub determinant_negative: bool,
    pub material: Option<Arc<FMaterialProgram>>,
}

impl FDecalSceneProxy {
    /// Snapshot render-thread decal transforms, fade parameters, and compiled material.
    pub fn from_component(component: &UDecalComponent) -> Self {
        let box_transform = component.box_transform();
        let axes = [
            box_transform
                .rotation
                .rotate([box_transform.scale[0], 0., 0.]),
            box_transform
                .rotation
                .rotate([0., box_transform.scale[1], 0.]),
            box_transform
                .rotation
                .rotate([0., 0., box_transform.scale[2]]),
        ];
        let half = [
            axes[0][0].abs() + axes[1][0].abs() + axes[2][0].abs(),
            axes[0][1].abs() + axes[1][1].abs() + axes[2][1].abs(),
            axes[0][2].abs() + axes[1][2].abs() + axes[2][2].abs(),
        ];
        let radius = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt() as f32;
        let det = box_transform.scale[0] * box_transform.scale[1] * box_transform.scale[2];
        let inv = |d: f32| if d > 0. { d.recip() } else { 0. };
        Self {
            box_transform,
            decal_size: component.decal_size,
            bounds_center: box_transform.translation,
            bounds_extent: [half[0] as f32, half[1] as f32, half[2] as f32],
            bounds_radius: radius,
            sort_order: component.sort_order,
            fade_screen_size: component.fade_screen_size,
            fade_start_delay: component.fade_start_delay,
            inv_fade_duration: inv(component.fade_duration),
            fade_in_start_delay: component.fade_in_start_delay,
            inv_fade_in_duration: inv(component.fade_in_duration),
            decal_color: component.decal_color,
            visible: component.visible && !component.hidden_in_game,
            determinant_negative: det < 0.,
            material: component.material_program.clone(),
        }
    }

    /// Build the TranslatedWorld object-box matrix sending unit cube vertices [-1,1]^3 into view space.
    pub fn box_to_translated_world(&self, view_origin: [f32; 3]) -> [[f32; 4]; 4] {
        let s = self.box_transform.scale;
        let r = self.box_transform.rotation;
        let a0 = r.rotate([s[0], 0., 0.]);
        let a1 = r.rotate([0., s[1], 0.]);
        let a2 = r.rotate([0., 0., s[2]]);
        let t = self.box_transform.translation;
        [
            [a0[0] as f32, a0[1] as f32, a0[2] as f32, 0.],
            [a1[0] as f32, a1[1] as f32, a1[2] as f32, 0.],
            [a2[0] as f32, a2[1] as f32, a2[2] as f32, 0.],
            [
                (t[0] - f64::from(view_origin[0])) as f32,
                (t[1] - f64::from(view_origin[1])) as f32,
                (t[2] - f64::from(view_origin[2])) as f32,
                1.,
            ],
        ]
    }

    /// Compute exact TranslatedWorld-to-Decal rows mapping into normalized [-1,1]^3 box space.
    pub fn translated_world_to_decal(&self, view_origin: [f32; 3]) -> [[f32; 4]; 3] {
        let recip = self
            .box_transform
            .scale
            .map(|s| if s.abs() > 1e-8 { 1. / s } else { 0. });
        let shift = [
            f64::from(view_origin[0]) - self.box_transform.translation[0],
            f64::from(view_origin[1]) - self.box_transform.translation[1],
            f64::from(view_origin[2]) - self.box_transform.translation[2],
        ];
        std::array::from_fn(|row| {
            let mut basis = [0.; 3];
            basis[row] = 1.;
            let dir = self
                .box_transform
                .rotation
                .rotate(basis)
                .map(|v| v * recip[row]);
            let offset = dir[0] * shift[0] + dir[1] * shift[1] + dir[2] * shift[2];
            [dir[0] as f32, dir[1] as f32, dir[2] as f32, offset as f32]
        })
    }

    /// Evaluate UE decal fade-in and fade-out opacity at the supplied game time.
    pub fn lifetime_opacity(&self, time: f32) -> f32 {
        let fade_out = if self.inv_fade_duration > 0. {
            1. - ((time - self.fade_start_delay) * self.inv_fade_duration).clamp(0., 1.)
        } else {
            1.
        };
        let fade_in = if self.inv_fade_in_duration > 0. {
            ((time - self.fade_in_start_delay) * self.inv_fade_in_duration).clamp(0., 1.)
        } else {
            1.
        };
        fade_out * fade_in
    }

    /// Compute perspective screen-size attenuation matching UE FadeScreenSize threshold.
    pub fn screen_size_fade(&self, view_origin: [f32; 3], proj_scale_max: f32) -> f32 {
        if self.fade_screen_size <= 0. || self.bounds_radius <= 0. || proj_scale_max <= 0. {
            return 1.;
        }
        let d2 = [0, 1, 2]
            .map(|i| {
                let d = self.bounds_center[i] - f64::from(view_origin[i]);
                d * d
            })
            .into_iter()
            .sum::<f64>();
        let distance = d2.sqrt().max(1.) as f32;
        let current_screen_size = (self.bounds_radius / distance) * (proj_scale_max * 0.5);
        if current_screen_size >= self.fade_screen_size {
            return 1.;
        }
        (current_screen_size / self.fade_screen_size).clamp(0., 1.)
    }
}
