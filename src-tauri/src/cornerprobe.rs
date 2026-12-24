//! Windows: a copy of the picture's top right corner for killfeed.rs, twice a second and only while it's wanted. Like the
//! dark-scene check in gpucap.rs: the card copies the corner of the finished frame, and it's read at the next look, half a
//! second later, so nothing waits for the card.
#[cfg(windows)]
pub use card::{look, CornerProbe};

/// Some drivers can't copy a part of a frame: the copy is all zeros. Black is 16 in a recording, so zeros are never a dark
/// picture.
#[cfg(any(windows, test))]
#[derive(Default)]
struct Empty {
    looks: u32,
}

#[cfg(any(windows, test))]
impl Empty {
    /// one copy's luma -> is there a picture in it?
    fn look(&mut self, luma: &[u8]) -> bool {
        if luma.iter().step_by(997).any(|v| *v != 0) {
            self.looks = 0;
            return true;
        }
        self.looks += 1;
        if self.gave_up() {
            crate::recorder::log_later("gpu: the picture's corner can't be read back here (Valorant auto-clips)");
        }
        false
    }
    /// eight in a row: no point in asking on
    fn gave_up(&self) -> bool {
        self.looks >= 8
    }
}

#[cfg(windows)]
mod card {
    use super::Empty;
    use crate::killfeed::{place, put, wanted, Shot};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    pub struct CornerProbe {
        tex: ID3D11Texture2D,
        /// left, top, width, height of the corner in the frame
        at: (usize, usize, usize, usize),
        /// when the frame in `tex` was recorded, None = nothing copied
        copied: Option<f64>,
        empty: Empty,
    }

    /// The recorder's loop calls this twice a second. `probe` starts as None and is made when it's first wanted.
    pub fn look(probe: &mut Option<CornerProbe>, device: &ID3D11Device, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D, size: (u32, u32)) {
        if !wanted() {
            *probe = None;
            return;
        }
        if probe.is_none() {
            *probe = CornerProbe::new(device, place(size.0 as usize, size.1 as usize));
        }
        if let Some(p) = probe {
            p.read(ctx);
            // a driver that can't copy part of a frame gives zeros: no point in asking on
            if !p.empty.gave_up() {
                p.copy(ctx, frame);
            }
        }
    }

    impl CornerProbe {
        fn new(device: &ID3D11Device, at: (usize, usize, usize, usize)) -> Option<CornerProbe> {
            if at.2 < 64 || at.3 < 64 {
                return None;
            }
            let td = D3D11_TEXTURE2D_DESC {
                Width: at.2 as u32,
                Height: at.3 as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut t = None;
            // SAFETY: `td` describes a plain staging texture and lives through the call; `t` is checked below.
            unsafe { device.CreateTexture2D(&td, None, Some(&mut t)) }.ok()?;
            Some(CornerProbe { tex: t?, at, copied: None, empty: Empty::default() })
        }

        fn copy(&mut self, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D) {
            let (x, y, w, h) = self.at;
            let b = D3D11_BOX { left: x as u32, top: y as u32, front: 0, right: (x + w) as u32, bottom: (y + h) as u32, back: 1 };
            // SAFETY: both textures are of this context's device; `place` keeps the box (even numbers) inside the frame.
            unsafe { ctx.CopySubresourceRegion(&self.tex, 0, 0, 0, 0, frame, 0, Some(&b)) };
            self.copied = SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs_f64());
        }

        fn read(&mut self, ctx: &ID3D11DeviceContext) {
            let Some(t) = self.copied.take() else { return };
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: our own staging texture; without waiting, a card that isn't done yet is an error and this look is left out.
            if unsafe { ctx.Map(&self.tex, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)) }.is_err() {
                return;
            }
            let (pitch, h) = (m.RowPitch as usize, self.at.3);
            // SAFETY: mapped NV12 is `h` lines of luma and `h / 2` of chroma, each RowPitch bytes; copied out before Unmap.
            let px = unsafe { std::slice::from_raw_parts(m.pData as *const u8, pitch * (h + h / 2)) }.to_vec();
            // SAFETY: mapped above, and nothing points into it anymore.
            unsafe { ctx.Unmap(&self.tex, 0) };
            let luma = &px[..pitch * h];
            if self.empty.look(luma) {
                put(Shot { t, px, pitch, w: self.at.2, h });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Empty;

    #[test]
    fn only_a_driver_that_always_gives_zeros_is_given_up_on() {
        let mut e = Empty::default();
        // a black loading screen is a picture
        assert!(e.look(&[16; 5000]));
        for _ in 0..7 {
            assert!(!e.look(&[0; 5000]) && !e.gave_up());
        }
        assert!(e.look(&[16; 5000]));
        for _ in 0..8 {
            assert!(!e.look(&[0; 5000]));
        }
        assert!(e.gave_up());
        assert!(!Empty::default().look(&[]));
    }
}
