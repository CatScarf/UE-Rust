use crate::texture_render_target_2d::{
    ETextureRenderTargetFormat, ETextureRenderTargetSampleCount, UTextureRenderTarget2D,
};

/// Active Canvas drawing context tracked across Begin/EndDrawCanvasToRenderTarget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FDrawToRenderTargetContext {
    pub render_target_id: i32,
    pub active: bool,
}

/// Immediate 2D canvas wrapper issuing quad draws into a bound UTextureRenderTarget2D.
#[derive(Clone, Debug)]
pub struct UCanvas {
    pub size_x: u32,
    pub size_y: u32,
    pub render_target_id: i32,
    pub draw_calls: usize,
}

impl UCanvas {
    /// Draw a UV-mapped quad evaluated by a material shader callback onto the render target.
    #[allow(clippy::too_many_arguments)]
    pub fn k2_draw_material<F>(
        &mut self,
        target: &mut UTextureRenderTarget2D,
        screen_position: [f32; 2],
        screen_size: [f32; 2],
        coord_position: [f32; 2],
        coord_size: [f32; 2],
        rotation: f32,
        pivot: [f32; 2],
        mut eval_uv: F,
    ) -> Result<(), String>
    where
        F: FnMut([f32; 2]) -> [f32; 4],
    {
        if screen_size[0] <= 0. || screen_size[1] <= 0. {
            return Ok(());
        }
        let res = target
            .resource
            .as_mut()
            .ok_or("Canvas draw on released render target")?;
        let rad = -rotation.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let px = screen_position[0] + pivot[0] * screen_size[0];
        let py = screen_position[1] + pivot[1] * screen_size[1];
        let x0 = (screen_position[0].floor() as i32).clamp(0, res.width as i32) as u32;
        let x1 =
            ((screen_position[0] + screen_size[0]).ceil() as i32).clamp(0, res.width as i32) as u32;
        let y0 = (screen_position[1].floor() as i32).clamp(0, res.height as i32) as u32;
        let y1 = ((screen_position[1] + screen_size[1]).ceil() as i32).clamp(0, res.height as i32)
            as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = (x as f32 + 0.5) - px;
                let dy = (y as f32 + 0.5) - py;
                let lx = (dx * cos_r - dy * sin_r) / screen_size[0] + pivot[0];
                let ly = (dx * sin_r + dy * cos_r) / screen_size[1] + pivot[1];
                if (0. ..=1.).contains(&lx) && (0. ..=1.).contains(&ly) {
                    let uv = [
                        coord_position[0] + lx * coord_size[0],
                        coord_position[1] + ly * coord_size[1],
                    ];
                    res.set_pixel(x, y, eval_uv(uv));
                }
            }
        }
        res.draw_count += 1;
        self.draw_calls += 1;
        Ok(())
    }
}

/// Render target exposing UCanvas draw callbacks matching UCanvasRenderTarget2D.
#[derive(Clone, Debug)]
pub struct UCanvasRenderTarget2D {
    pub render_target: UTextureRenderTarget2D,
    pub should_clear_render_target_on_receive_update: bool,
}

impl UCanvasRenderTarget2D {
    /// Create and initialize a canvas render target matching CreateCanvasRenderTarget2D.
    pub fn create_canvas_render_target_2d(width: u32, height: u32) -> Result<Self, String> {
        let render_target = UTextureRenderTarget2D::create(
            width,
            height,
            ETextureRenderTargetFormat::RtfRgba16f,
            [0., 0., 0., 1.],
            false,
            false,
        )?;
        Ok(Self {
            render_target,
            should_clear_render_target_on_receive_update: true,
        })
    }

    /// Return the pixel dimensions matching UCanvasRenderTarget2D::GetSize.
    pub fn get_size(&self) -> (u32, u32) {
        (self.render_target.size_x, self.render_target.size_y)
    }

    /// Clear if requested and invoke the user update closure with an initialized UCanvas.
    pub fn update_resource_with_callback<F>(
        &mut self,
        id: i32,
        mut callback: F,
    ) -> Result<(), String>
    where
        F: FnMut(&mut UCanvas, &mut UTextureRenderTarget2D, u32, u32) -> Result<(), String>,
    {
        if self.should_clear_render_target_on_receive_update
            && let Some(res) = &mut self.render_target.resource
        {
            res.clear(self.render_target.clear_color);
        }
        let (w, h) = self.get_size();
        let mut canvas = UCanvas {
            size_x: w,
            size_y: h,
            render_target_id: id,
            draw_calls: 0,
        };
        callback(&mut canvas, &mut self.render_target, w, h)?;
        if let Some(res) = &mut self.render_target.resource {
            res.update_mips();
        }
        Ok(())
    }

    /// Return the active MSAA sample count configured on this canvas target.
    pub fn sample_count(&self) -> ETextureRenderTargetSampleCount {
        self.render_target.sample_count
    }
}
