use slate::{FG, HEADER, MUTED, RECESSED, SCanvas};
use slate_core::FText;
use slate_core::Rect;
use ue_engine::mesh::EMeshView;
type TransformControls<A> = (fn(usize, usize) -> A, A);
pub struct SDetailsView<'a> {
    pub preserve_scale_ratio: bool,
    pub geometry: Option<&'a ue_engine::mesh::FStaticMeshScene>,
    pub partition: Option<&'a ue_engine::partition::UWorldPartition>,
    pub asset: Option<&'a asset_registry::FAssetData>,
    pub actor: Option<(usize, &'a ue_engine::AActor)>,
}
impl SDetailsView<'_> {
    /// Expose each coordinate as a pair of incremental transform actions.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        movement: fn(usize, i32) -> A,
        controls: TransformControls<A>,
        toggle: fn(usize) -> A,
    ) {
        let (x, y, right) = (r.min.x, r.min.y, r.max.x);
        ui.draw.set_clip(r);
        ui.draw.fill(r, slate::PANEL);

        if let Some(asset) = self.asset {
            ui.draw.text(x + 16, y + 57, &asset.name, 16, 0xe1e1e1);
            ui.draw.fill(Rect::new(x, y + 72, right, y + 98), HEADER);
            ui.draw.text(x + 10, y + 90, "▾   Package", 14, FG);
            for (i, (key, value)) in [
                ("Class", asset.class.clone()),
                ("Names", asset.names.to_string()),
                ("Imports", asset.imports.to_string()),
                ("Exports", asset.exports.to_string()),
            ]
            .into_iter()
            .enumerate()
            {
                let top = y + 105 + i as i32 * 31;
                ui.draw.text(x + 16, top + 19, key, 14, FG);
                ui.draw
                    .fill(Rect::new(x + 120, top, right - 10, top + 25), RECESSED);
                ui.draw.text(x + 130, top + 18, value, 14, FG);
            }
            ui.draw.text(x + 16, y + 254, "Package path", 14, MUTED);
            let path = asset.package_name.chars().collect::<Vec<_>>();
            let count = ((r.width() - 35) / 9).max(1) as usize;
            for (i, part) in path.chunks(count).enumerate() {
                ui.draw.text(
                    x + 16,
                    y + 278 + i as i32 * 20,
                    part.iter().collect::<String>(),
                    14,
                    FG,
                );
            }
            if let Some(p) = self.partition
                && asset.class == "World"
            {
                let count = p
                    .actors
                    .iter()
                    .filter(|a| {
                        if p.runtime_bounds {
                            a.runtime.is_some()
                        } else {
                            a.editor.is_some()
                        }
                    })
                    .count();
                let kind = if p.runtime_bounds {
                    "runtime"
                } else {
                    "editor"
                };
                ui.draw.fill(Rect::new(x, y + 313, right, y + 339), HEADER);
                ui.draw.text(x + 10, y + 331, "▾   World Partition", 14, FG);
                ui.draw.text(
                    x + 16,
                    y + 363,
                    format!(
                        "{} external actors    •    {count} {kind} bounds",
                        p.actors.len()
                    ),
                    14,
                    FG,
                );
                if let Some(scene) = self.geometry {
                    let instances = scene.components.iter().flatten().count();
                    ui.draw.text(
                        x + 16,
                        y + 393,
                        format!("{instances} meshes    •    {} triangles", scene.triangles()),
                        14,
                        0x8ce0d5,
                    );
                    for (i, path) in scene.unresolved.iter().take(5).enumerate() {
                        ui.draw.text(
                            x + 16,
                            y + 419 + 20 * i as i32,
                            format!("Unavailable    {path}"),
                            13,
                            MUTED,
                        );
                    }
                }
            } else if let Some(record) =
                asset.records.iter().find(|r| r.object_name() == asset.name)
            {
                let mut top = y + 300 + path.len().div_ceil(count) as i32 * 20;
                ui.draw.fill(Rect::new(x, top, right, top + 26), HEADER);
                ui.draw.text(
                    x + 10,
                    top + 18,
                    format!("▾   Registry Tags   ({})", record.tags.len()),
                    14,
                    FG,
                );
                top += 46;
                for (key, value) in record
                    .tags
                    .iter()
                    .filter(|(k, _)| k.as_str() != "ActorMetaData")
                {
                    if top >= r.max.y {
                        break;
                    }
                    let value = value.chars().take(count).collect::<String>();
                    ui.draw
                        .text(x + 16, top, format!("{key}    {value}"), 13, FG);
                    top += 22;
                }
            }
        } else if let Some((index, actor)) = self.actor
            && let Some(p) = self.partition
        {
            self.bounds(ui, r, (index, actor), p, toggle, controls);
        } else if let Some((index, actor)) = self.actor {
            ui.draw.text(
                x + 16,
                y + 57,
                format!("◆    {}", actor.label),
                16,
                0xe1e1e1,
            );
            ui.draw
                .fill(Rect::new(x + 8, y + 69, right - 8, y + 118), RECESSED);
            ui.draw.text(x + 22, y + 89, "▾   Root", 14, FG);
            ui.draw.text(x + 53, y + 110, "Box", 14, FG);
            ui.draw.fill(Rect::new(x, y + 133, right, y + 159), HEADER);
            ui.draw.text(x + 10, y + 151, "▾   Transform", 14, 0xdddddd);
            for (axis, color) in [0xea5159, 0x83c744, 0x318ee8].into_iter().enumerate() {
                let top = y + 166 + axis as i32 * 33;
                ui.draw.text(
                    x + 16,
                    top + 19,
                    ["Location X", "Location Y", "Location Z"][axis],
                    14,
                    FG,
                );
                ui.draw
                    .fill(Rect::new(x + 133, top, right - 10, top + 26), RECESSED);
                ui.draw
                    .fill(Rect::new(x + 133, top, x + 136, top + 26), color);
                ui.draw.text(
                    x + 150,
                    top + 18,
                    format!("{:.1} cm", actor.location[axis]),
                    14,
                    FG,
                );
                ui.button(
                    Rect::new(right - 74, top, right - 42, top + 26),
                    "−",
                    movement(axis, -10),
                    false,
                );
                ui.button(
                    Rect::new(right - 42, top, right - 10, top + 26),
                    "+",
                    movement(axis, 10),
                    false,
                );
            }
            ui.draw.fill(Rect::new(x, y + 278, right, y + 304), HEADER);
            ui.draw.text(x + 10, y + 296, "▾   Rendering", 14, 0xdddddd);
            ui.button(
                Rect::new(x + 10, y + 310, x + 160, y + 337),
                if actor.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
        } else {
            ui.draw.text(
                x + ((r.width() - 122) / 2).max(8),
                y + 66,
                FText::localized(
                    "SDetailsView",
                    "NoObjectsSelected",
                    "Select an object to view details.",
                ),
                11,
                MUTED,
            );
        }
        ui.draw.set_clip(ui.draw.bounds);
    }

    /// Show actual actor pivots independently of the centers of their editor bounds.
    fn bounds<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        (index, actor): (usize, &ue_engine::AActor),
        p: &ue_engine::partition::UWorldPartition,
        toggle: fn(usize) -> A,
        controls: TransformControls<A>,
    ) {
        let (x, y, right) = (r.min.x, r.min.y, r.max.x);
        let desc = &p.actors[index];
        let t = p.transforms[index];
        ui.draw.text(x + 16, y + 58, &actor.label, 16, 0xe1e1e1);
        ui.draw.text(x + 16, y + 80, &desc.class, 14, MUTED);
        ui.draw.fill(Rect::new(x, y + 95, right, y + 121), HEADER);
        ui.draw.text(x + 10, y + 113, "▾   World Transform", 14, FG);
        let drawable = self.geometry.map_or_else(
            || actor.size.iter().all(|&v| v > 0.),
            |c| c.components[index].is_some(),
        );
        let (scrub, lock) = controls;
        let ns = "FComponentTransformDetails";
        let [pitch, yaw, roll] = t.rotation.rotator();
        let editable = self.geometry.is_some() && drawable;
        let fields = [
            (
                FText::localized(ns, "LocationLabel", "Location"),
                t.translation,
            ),
            (
                FText::localized(ns, "RotationLabel", "Rotation"),
                [roll, pitch, yaw],
            ),
            (FText::localized(ns, "ScaleLabel", "Scale"), t.scale),
            ("Center", actor.location.map(f64::from)),
            ("Size", actor.size.map(f64::from)),
        ];
        for (i, (key, values)) in fields.into_iter().enumerate() {
            if i >= 3 && !drawable {
                break;
            }
            let top = y + if i < 3 {
                123 + i as i32 * 25
            } else {
                231 + (i as i32 - 3) * 33
            };
            ui.draw.text(x + 7, top + 16, key, 13, FG);
            let w = (r.width() - 74) / 3;
            if w < 18 {
                continue;
            }
            if i == 2 && editable && top + 22 <= r.max.y {
                ui.tool(
                    Rect::new(x + 47, top, x + 68, top + 22),
                    slate::Icon::Lock(self.preserve_scale_ratio),
                    "",
                    lock,
                    self.preserve_scale_ratio,
                    false,
                );
            }
            for (j, val) in values.iter().enumerate() {
                let val = if val.abs() < 0.005 { 0. } else { *val };
                let left = x + 70 + j as i32 * w;
                let cell = Rect::new(left, top, left + w - 2, top + 22);
                let active = editable && i < 3;
                if active && cell.max.y <= r.max.y {
                    ui.hit(cell, scrub(i, j));
                }
                ui.draw.fill(
                    cell,
                    if active && cell.contains(ui.pointer) {
                        HEADER
                    } else {
                        RECESSED
                    },
                );
                ui.draw.fill(
                    Rect::new(left, top, left + 3, top + 22),
                    [0xea5159, 0x83c744, 0x318ee8][j],
                );
                if cell.max.y <= r.max.y {
                    ui.draw.set_clip(cell);
                    let digits = if w >= 79 || val.abs() < 100. {
                        2
                    } else if val.abs() < 1000. {
                        1
                    } else {
                        0
                    };
                    ui.draw
                        .text(left + 6, top + 16, format!("{val:.digits$}"), 12, FG);
                    ui.draw.set_clip(r);
                }
            }
        }
        ui.draw.fill(Rect::new(x, y + 198, right, y + 224), HEADER);
        if let Some(light) = p.sky_lights.iter().find(|l| l.owner == index) {
            ui.draw.text(x + 10, y + 216, "▾   Sky Light", 14, FG);
            ui.draw.text(
                x + 16,
                y + 247,
                format!("Intensity Scale    {:.2}", light.intensity),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 273,
                format!("Real Time Capture    {}", light.real_time_capture),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 299,
                if light.captured_scene {
                    "Source    Captured Scene"
                } else {
                    "Source    Specified Cubemap"
                },
                14,
                FG,
            );
            ui.button(
                Rect::new(x + 10, y + 306, x + 185, y + 332),
                if light.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
            return;
        }
        if let Some(fog) = p.fogs.iter().find(|s| s.owner == index) {
            ui.draw
                .text(x + 10, y + 216, "▾   Exponential Height Fog", 14, FG);
            ui.draw.text(
                x + 16,
                y + 247,
                format!("Fog Density    {:.4}", fog.density),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 273,
                format!("Fog Height Falloff    {:.3}", fog.falloff),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 299,
                format!("Fog Max Opacity    {:.3}", fog.opacity),
                14,
                FG,
            );
            ui.button(
                Rect::new(x + 10, y + 306, x + 185, y + 332),
                if fog.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
            return;
        }
        if let Some(sky) = p.atmospheres.iter().find(|s| s.owner == index) {
            ui.draw.text(x + 10, y + 216, "▾   Sky Atmosphere", 14, FG);
            ui.draw.text(
                x + 16,
                y + 247,
                format!("Ground Radius    {:.2} km", sky.bottom_radius),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 273,
                format!("Atmosphere Height    {:.2} km", sky.atmosphere_height),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 299,
                format!("Mie Anisotropy    {:.3}", sky.anisotropy),
                14,
                FG,
            );
            ui.button(
                Rect::new(x + 10, y + 306, x + 185, y + 332),
                if sky.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
            return;
        }
        if let Some(light) = p.lights.iter().find(|l| l.owner == index) {
            ui.draw
                .text(x + 10, y + 216, "▾   Directional Light", 14, FG);
            ui.draw.text(
                x + 16,
                y + 247,
                format!("Intensity    {:.2} lux", light.intensity),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 273,
                format!("Direction    {:.2?}", light.direction),
                14,
                FG,
            );
            ui.draw.text(
                x + 16,
                y + 299,
                format!("Cast Shadows    {}", light.cast_shadows),
                14,
                FG,
            );
            ui.button(
                Rect::new(x + 10, y + 306, x + 185, y + 332),
                if light.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
            return;
        }
        let label = if let Some(s) = self.geometry {
            if s.mode == EMeshView::Source {
                "Source"
            } else {
                "Collision"
            }
        } else if p.runtime_bounds {
            "Runtime"
        } else {
            "Editor"
        };
        ui.draw.text(
            x + 10,
            y + 216,
            format!("▾   {label} Bounds   (cm)"),
            14,
            FG,
        );
        if let Some(scene) = self.geometry {
            if let Some(mesh) = &scene.components[index] {
                ui.draw.fill(Rect::new(x, y + 344, right, y + 370), HEADER);
                ui.draw.text(
                    x + 10,
                    y + 362,
                    if scene.mode == EMeshView::Source {
                        "▾   Mesh Description"
                    } else {
                        "▾   Simple Collision"
                    },
                    14,
                    FG,
                );
                ui.draw.text(x + 16, y + 395, &mesh.package, 14, FG);
                ui.draw.text(
                    x + 16,
                    y + 419,
                    format!("{} triangles", mesh.faces.len()),
                    14,
                    0x8ce0d5,
                );
                if !mesh.slots.is_empty() {
                    ui.draw.text(
                        x + 16,
                        y + 442,
                        format!("Material slots    {}", mesh.slots.join(", ")),
                        14,
                        FG,
                    );
                }
                if let Some(path) = &mesh.material {
                    ui.draw.text(
                        x + 16,
                        y + 465,
                        path.rsplit('/').next().unwrap_or(path),
                        14,
                        FG,
                    );
                    if let Some(surface) = &mesh.surface {
                        match surface {
                            Ok(m) if m.program.is_some() => ui.draw.text(
                                x + 16,
                                y + 487,
                                format!(
                                    "{} material instructions",
                                    m.program.as_ref().map_or(0, |p| p.instructions.len())
                                ),
                                13,
                                0x8ce0d5,
                            ),
                            Ok(m) => ui.draw.text(
                                x + 16,
                                y + 487,
                                format!(
                                    "Roughness {:.3}    Metallic {:.3}",
                                    m.inputs.roughness, m.inputs.metallic
                                ),
                                13,
                                0x8ce0d5,
                            ),
                            Err(message) => {
                                ui.draw.text(x + 16, y + 487, "UV checker", 13, 0xe9b457);
                                ui.draw.text(
                                    x + 16,
                                    y + 508,
                                    message.rsplit(": ").next().unwrap_or(message),
                                    13,
                                    MUTED,
                                );
                            }
                        }
                    }
                }
            } else {
                ui.draw
                    .text(x + 16, y + 252, "No supported geometry", 14, MUTED);
                return;
            }
        }
        if drawable {
            ui.button(
                Rect::new(x + 10, y + 306, x + 185, y + 332),
                if actor.visible {
                    "☑   Visible"
                } else {
                    "☐   Visible"
                },
                toggle(index),
                false,
            );
        } else {
            ui.draw
                .text(x + 16, y + 326, "No drawable bounds", 14, MUTED);
        }
    }
}
