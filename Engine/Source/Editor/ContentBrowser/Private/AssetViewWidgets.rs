use crate::SAssetView;
use slate::SCanvas;
use slate_core::{
    FText, Rect, app_style::FAppStyle, font::FSlateFontInfo, style::FStyleColors as Style,
};

pub(super) struct SAssetTileItem<'a> {
    pub tile: Rect,
    pub view: SAssetView,
    pub asset: &'a asset_registry::FAssetData,
    pub active: bool,
}

impl SAssetTileItem<'_> {
    /// Layer the mounted folder shadow and tinted vector art inside the tile's clipped hit target.
    pub fn paint_folder<A: Copy>(
        ui: &mut SCanvas<A>,
        tile: Rect,
        view: SAssetView,
        name: &str,
        active: bool,
        action: A,
    ) {
        let saved = ui.draw.clip;
        let mut clip = tile;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        ui.hit(tile, action);
        if active {
            ui.draw.rounded(
                tile,
                if clip.contains(ui.pointer) {
                    Style::PRIMARY_HOVER
                } else {
                    Style::PRIMARY
                },
                4,
            );
        }
        let mut frame = tile;
        frame.max.y = frame.min.y + view.dimension();
        let mut visible = frame;
        visible.clip(clip);
        if visible.contains(ui.pointer) {
            ui.draw.rounded(frame, Style::HOVER, 4);
            ui.hover_icon(frame, slate::Icon::FolderTile, Style::ACCENT_FOLDER);
        }
        let frame = slate_core::layout::FMargin::symmetric(5, 5).inset(frame);
        if let Some(shadow) = FAppStyle::brush("ContentBrowser.FolderItem.DropShadow") {
            ui.draw.elements.push((
                clip,
                slate_core::FSlateDrawElement::Brush(frame, shadow, 0xffffff),
            ));
        }
        if let Some(folder) = FAppStyle::brush("ContentBrowser.ListViewFolderIcon") {
            let mut icon = frame;
            icon.max.x -= 2;
            icon.max.y -= 2;
            ui.draw.elements.push((
                clip,
                slate_core::FSlateDrawElement::Brush(icon, folder, Style::ACCENT_FOLDER),
            ));
        }
        if view.label_height() > 0 {
            let font = FSlateFontInfo::NORMAL;
            let lines = slate::FSlateTextBlockLayout::wrap(name, tile.width(), ui.transform, font);
            let mut top = tile.min.y + view.dimension() + 4;
            for line in lines.into_iter().take(view.name_lines()) {
                let (width, height, _) = ui.transform.measure(line, font).unwrap_or((
                    tile.width(),
                    font.pixels() as i32,
                    0,
                ));
                let left = tile.min.x + (tile.width() - width).max(0) / 2;
                ui.label(
                    Rect::new(left, top, tile.max.x, top + height),
                    line,
                    font,
                    slate::FG,
                );
                top += height;
            }
        }
        ui.draw.set_clip(saved);
    }

    /// Apply the color registered for each native asset definition.
    fn asset_color(&self) -> Option<slate_core::Color> {
        Some(match self.asset.class.as_str() {
            "World" => 0xff9c00,
            "Blueprint" => 0x3f7eff,
            "AnimBlueprint" => 0xc87400,
            "AnimBlueprintGeneratedClass" => 0xf09c00,
            "DataAsset" => 0xc91d55,
            "Texture2D" | "TextureCube" | "Texture" => 0xc04040,
            "StaticMesh" => 0x00ffff,
            "SkeletalMesh" => 0xf1a3f1,
            "Material" | "MaterialInterface" => 0x40c040,
            "MaterialInstanceConstant" => 0x008000,
            "MaterialFunction" => 0x00afaf,
            "Skeleton" => 0x69b5cd,
            "AnimationAsset" | "AnimSequence" => 0x507b48,
            "AnimMontage" => 0x6464ff,
            "BlendSpace" => 0xffa86f,
            "DataTable" | "CurveTable" => 0x3e8c23,
            "Font" => 0x808040,
            "FontFace" => 0xb8b870,
            "UserDefinedStruct" => 0x67ceda,
            _ => return None,
        })
    }

    /// Draw a square preview with a separate name area and a common input region.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, select: A, preview: A, playing: bool) {
        let saved = ui.draw.clip;
        let mut clip = self.tile;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        ui.hit(self.tile, select);
        let hover = clip.contains(ui.pointer);
        let color = match (self.active, hover) {
            (true, true) => Style::PRIMARY_HOVER,
            (true, false) => Style::PRIMARY,
            (false, true) => Style::HOVER,
            (false, false) => Style::SECONDARY,
        };
        ui.draw.rounded(self.tile, color, 4);
        let mut frame = self.tile;
        frame.max.y = frame.min.y + self.view.dimension();
        let frame = slate_core::layout::FMargin::symmetric(2, 2).inset(frame);
        ui.draw.rounded(frame, Style::RECESSED, 4);
        let key = FAppStyle::thumbnail_key(&self.asset.class);
        ui.icon_highlight(frame, slate::Icon::Asset(key), 0xffffff);
        let slot = slate_core::layout::FMargin::symmetric(2, 2).inset(frame);
        if let Some(source) = &self.asset.thumbnail {
            slate::SToolTip::thumbnail(ui, slot, source);
        } else if let Some(brush) = FAppStyle::brush(key) {
            ui.draw.elements.push((
                clip,
                slate_core::FSlateDrawElement::Brush(slot, brush, 0xffffff),
            ));
        }
        if matches!(self.asset.class.as_str(), "SoundWave" | "SoundCue")
            && (playing || frame.contains(ui.pointer))
        {
            Self::sound_overlay(ui, slot, preview, playing);
        }
        if let Some(color) = self.asset_color() {
            let mut stripe = frame;
            stripe.min.y = stripe.max.y - 3;
            ui.draw.fill(stripe, color);
        }
        if self.view.label_height() > 0 {
            self.paint_name(ui);
        }
        ui.draw.set_clip(saved);
    }

    /// Keep the centered sound button visible while the current source is playing.
    fn sound_overlay<A: Copy>(ui: &mut SCanvas<A>, slot: Rect, action: A, playing: bool) {
        let key = if playing {
            "MediaAsset.AssetActions.Stop.Large"
        } else {
            "MediaAsset.AssetActions.Play.Large"
        };
        let Some(brush) = FAppStyle::brush(key) else {
            return;
        };
        let side = brush.size.min(slot.width()).min(slot.height());
        if side <= 0 {
            return;
        }
        let left = slot.min.x + (slot.width() - side) / 2;
        let top = slot.min.y + (slot.height() - side) / 2;
        let button = Rect::new(left, top, left + side, top + side);
        ui.hit(button, action);
        let tint = ui.icon_highlight(button, slate::Icon::Asset(key), 0xffffff);
        ui.draw.elements.push((
            ui.draw.clip,
            slate_core::FSlateDrawElement::Brush(button, brush, tint),
        ));
    }

    /// Measure the actual font before wrapping the name and reserving the localized type line.
    fn paint_name<A: Copy>(&self, ui: &mut SCanvas<A>) {
        let font = FSlateFontInfo {
            points: 9,
            ..FSlateFontInfo::NORMAL
        };
        let mut area = slate_core::layout::FMargin::symmetric(4, 4).inset(self.tile);
        area.min.y += self.view.dimension();
        let line = ui
            .transform
            .measure("Ag", font)
            .map_or(font.pixels() as i32, |m| m.1)
            .max(1);
        let mut class = area;
        class.min.y = class.max.y - line;
        ui.label(
            class,
            FText::class_name(&self.asset.class),
            FSlateFontInfo::SMALL,
            if self.active { slate::FG } else { slate::MUTED },
        );
        let count = self
            .view
            .name_lines()
            .min(((class.min.y - area.min.y) / line).max(1) as usize);
        let lines =
            slate::FSlateTextBlockLayout::wrap(&self.asset.name, area.width(), ui.transform, font);
        for (i, text) in lines.iter().take(count).enumerate() {
            let top = area.min.y + i as i32 * line;
            let row = Rect::new(area.min.x, top, area.max.x, top + line);
            if i + 1 == count && lines.len() > count {
                let tail = lines[i..].concat();
                let short = ui.transform.middle_ellipsis(row, &tail, font);
                ui.label(row, short.as_deref().unwrap_or(&tail), font, slate::FG);
            } else {
                ui.label(row, text, font, slate::FG);
            }
        }
    }
}
