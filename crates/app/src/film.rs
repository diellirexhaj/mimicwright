//! Pictures of a single view, without the window around it.

use crate::draw::{Renderer, View};
use crate::headless::Hidden;
use crate::stage::{Stage, webcam};
use eframe::glow::{self, HasContext as _};
use mimicwright_core::eye::{Lens, Picture};

pub struct Studio {
    pub hidden: Hidden,
    renderer: Renderer,
}

impl Studio {
    pub fn new(stage: &Stage, w: u32, h: u32) -> Result<Self, String> {
        let hidden = Hidden::new(w as f32, h as f32, 1.0)?;
        // SAFETY: the context of the hidden window stays current on this thread.
        let renderer = unsafe { Renderer::new(&hidden.gl, &stage.meshes) }?;
        Ok(Self { hidden, renderer })
    }

    pub fn shoot(&mut self, mut view: View, samples: u32) -> Result<Picture, String> {
        let [w, h] = self.hidden.size().map(|v| v as i32);
        let mut done = 0;
        while done < samples {
            view.samples = (samples - done).min(16);
            view.more = done > 0;
            done += view.samples;
            // SAFETY: as above.
            unsafe {
                self.hidden.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.hidden.canvas()));
                self.hidden.gl.scissor(0, 0, w, h);
                self.renderer.draw(&self.hidden.gl, &view, [0, 0, w, h])?;
            }
        }
        Ok(Picture { w: w as usize, h: h as usize, rgb: self.hidden.read() })
    }
}

/// The camera of the examples, as the tracker needs it.
pub fn lens(w: usize, h: usize) -> Lens {
    let c = webcam();
    Lens::looking(c.eye, c.at, c.fov, w, h)
}
