//! The colour half of a video picture, drawn by Echo itself (Windows). Video keeps one colour for every four points, and
//! that colour should be a mix of them. Some graphics drivers take the colour of a single point instead (`VideoProcessorBlt`
//! on an RX 6600, 1 Jan 2027: a thin red line on blue came out jagged). So each capture starts with a small test picture
//! through the same conversion, and only a driver that fails it gets its colours drawn again. Brightness, scaling and black
//! bars stay the driver's. Used by gpucap.rs. Switch `off:own_colours`.

/// The server switch `off:own_colours`
pub static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the driver made of the test picture: the red part of the colour (V) of solid red, of solid blue, and of red and
/// blue lines standing and lying. Mixed lines lie between the two; lines as pure as the solid fields = one point was taken.
/// None = the solid fields don't differ, so the test says nothing.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn takes_one_point(red: u8, blue: u8, standing: u8, lying: u8) -> Option<bool> {
    let (red, blue) = (red as i32, blue as i32);
    if (red - blue).abs() < 60 {
        return None;
    }
    let pure = |v: u8| {
        let at = (v as i32 - blue) * 100 / (red - blue);
        !(20..=80).contains(&at)
    };
    Some(pure(standing) || pure(lying))
}

/// Full-range colours to the U and V of BT.709 video (16-240), as the driver is told to do it: the numbers in the shader
pub const U: [f32; 4] = [-0.100_644, -0.338_572, 0.439_216, 0.501_961];
pub const V: [f32; 4] = [0.439_216, -0.398_942, -0.040_274, 0.501_961];

#[cfg(windows)]
pub use win::Colours;

/// the tests draw the colours on a driver that does them well too
#[cfg(all(test, windows))]
pub(crate) static FORCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(all(test, windows))]
#[path = "gpucolour_windows_tests.rs"]
mod windows_tests;

#[cfg(windows)]
mod win {
    use super::{takes_one_point, OFF, U, V};
    use std::cell::{Cell, RefCell};
    use std::mem::ManuallyDrop;
    use windows::core::Interface;
    use windows::Win32::Foundation::{RECT, TRUE};
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    /// the test picture's size, and the middle of its four fields in the small colour plane
    const SIDE: u32 = 64;
    const FIELDS: [(usize, usize); 4] = [(8, 8), (24, 8), (8, 24), (24, 24)];

    /// `px` = one point of the video, in the source's 0-1. A colour belongs to the left one of its two columns (what H.264
    /// players expect), so the four looks lie half a point around that, each already a soft mix of its neighbours.
    const HLSL: &str = r#"
Texture2D t : register(t0); SamplerState s : register(s0);
cbuffer C : register(b0) { float2 px; float2 pad; float4 u; float4 v; };
struct P { float4 p : SV_Position; float2 uv : TEXCOORD0; };
P vs(uint id : SV_VertexID) { P o; o.uv = float2((id << 1) & 2, id & 2); o.p = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1); return o; }
float2 ps(P i) : SV_Target {
    float2 m = i.uv - float2(0.5, 0) * px;
    float3 c = 0.25 * (t.Sample(s, m + float2(-0.5, -0.5) * px).rgb + t.Sample(s, m + float2(0.5, -0.5) * px).rgb
                     + t.Sample(s, m + float2(-0.5, 0.5) * px).rgb + t.Sample(s, m + float2(0.5, 0.5) * px).rgb);
    return float2(dot(float4(c, 1), u), dot(float4(c, 1), v));
}
"#;

    fn e<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
        move |err| format!("{what}: {err}")
    }

    pub struct Colours {
        device: ID3D11Device,
        vs: ID3D11VertexShader,
        ps: ID3D11PixelShader,
        soft: ID3D11SamplerState,
        opaque: ID3D11BlendState,
        cb: ID3D11Buffer,
        /// the views made so far, by their texture: a few pictures take turns, and making two views for each one cost more than the drawing
        planes: RefCell<Vec<(ID3D11Texture2D, ID3D11RenderTargetView)>>,
        frames: RefCell<Vec<(ID3D11Texture2D, ID3D11ShaderResourceView)>>,
        /// it failed once: the rest of this recording keeps the driver's colours
        given_up: Cell<bool>,
    }

    /// the view of `t`, made once. Only the newest `most` are kept: a screen that changes its size brings new textures
    fn view_of<V: Clone>(kept: &RefCell<Vec<(ID3D11Texture2D, V)>>, t: &ID3D11Texture2D, most: usize, make: impl FnOnce() -> Result<V, String>) -> Result<V, String> {
        let mut kept = kept.borrow_mut();
        if let Some((_, v)) = kept.iter().find(|(k, _)| k == t) {
            return Ok(v.clone());
        }
        let v = make()?;
        if kept.len() >= most {
            kept.remove(0);
        }
        kept.push((t.clone(), v.clone()));
        Ok(v)
    }

    impl Colours {
        /// For a driver that takes one point; None = it mixes, the test failed, or the switch is off. Says so in the log.
        pub fn needed(device: &ID3D11Device, ctx: &ID3D11DeviceContext, vdev: &ID3D11VideoDevice, vctx: &ID3D11VideoContext, log: fn(&str)) -> Option<Self> {
            if OFF.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            let made = match driver_takes_one_point(device, ctx, vdev, vctx) {
                Ok(Some(true)) => Self::new(device),
                #[cfg(test)]
                _ if super::FORCE.load(std::sync::atomic::Ordering::Relaxed) => Self::new(device),
                Ok(Some(false)) => { log("gpu: colours: the driver mixes them"); return None; }
                Ok(None) => Err("the test picture had no colours".into()), // English for everybody
                Err(err) => Err(err),
            };
            match made {
                Ok(c) => { log("gpu: colours: the driver takes one point of four - Echo mixes them itself"); Some(c) }
                Err(err) => { log(&format!("gpu: colours: left to the driver ({err})")); None }
            }
        }

        pub(super) fn new(device: &ID3D11Device) -> Result<Self, String> {
            unsafe { // SAFETY: D3D11 calls on the live device passed in; every description and blob outlives its call.
                let vsb = crate::gpucap::compile(HLSL, "vs", "vs_4_0")?;
                let psb = crate::gpucap::compile(HLSL, "ps", "ps_4_0")?;
                let (mut vs, mut ps, mut soft, mut opaque, mut cb) = (None, None, None, None, None);
                device.CreateVertexShader(crate::gpucap::blob(&vsb), None, Some(&mut vs)).map_err(e("VS"))?;
                device.CreatePixelShader(crate::gpucap::blob(&psb), None, Some(&mut ps)).map_err(e("PS"))?;
                let sd = D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                device.CreateSamplerState(&sd, Some(&mut soft)).map_err(e("sampler"))?;
                let mut bd = D3D11_BLEND_DESC::default();
                bd.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
                device.CreateBlendState(&bd, Some(&mut opaque)).map_err(e("blend"))?;
                let size = D3D11_BUFFER_DESC { ByteWidth: 48, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
                device.CreateBuffer(&size, None, Some(&mut cb)).map_err(e("cbuffer"))?;
                let c = Colours {
                    device: device.clone(),
                    vs: vs.ok_or("no vs")?,
                    ps: ps.ok_or("no ps")?,
                    soft: soft.ok_or("no sampler")?,
                    opaque: opaque.ok_or("no blend")?, // English for everybody
                    cb: cb.ok_or("no cbuffer")?,
                    planes: Default::default(),
                    frames: Default::default(),
                    given_up: Cell::new(false),
                };
                // can this card draw on the colour plane alone? Asked here, so it never fails in the middle of a clip
                let t = texture(device, DXGI_FORMAT_NV12, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0, 0, None)?;
                c.plane(&t)?;
                Ok(c)
            }
        }

        unsafe fn plane(&self, nv12: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView, String> { // SAFETY: callers pass an NV12 texture of this device.
            let d = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8_UNORM,
                ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_RTV { MipSlice: 0 } },
            };
            let mut v = None;
            self.device.CreateRenderTargetView(nv12, Some(&d), Some(&mut v)).map_err(e("colour plane"))?; // English for everybody
            v.ok_or_else(|| "no colour plane".into()) // English for everybody
        }

        /// Draws the colours of `frame` into `nv12`, where the driver has put the picture (`at`, in points of the video). When it
        /// can't, the driver's own colours are still there: that never ends a recording.
        pub fn draw(&self, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D, nv12: &ID3D11Texture2D, at: RECT, log: fn(&str)) {
            if self.given_up.get() {
                return;
            }
            if let Err(err) = self.try_draw(ctx, frame, nv12, at) {
                self.given_up.set(true);
                log(&format!("gpu: colours: left to the driver from here on ({err})"));
            }
        }

        pub(super) fn try_draw(&self, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D, nv12: &ID3D11Texture2D, at: RECT) -> Result<(), String> {
            let (w, h) = ((at.right - at.left).max(2) as f32, (at.bottom - at.top).max(2) as f32);
            unsafe { // SAFETY: D3D11 calls on this context with views made here on textures of the same device.
                let rtv = view_of(&self.planes, nv12, 32, || self.plane(nv12))?;
                // the picture with the pointer on it and the one without
                let srv = view_of(&self.frames, frame, 2, || {
                    let mut v = None;
                    self.device.CreateShaderResourceView(frame, None, Some(&mut v)).map_err(e("SRV"))?;
                    v.ok_or_else(|| "no srv".into())
                })?;
                let data: [[f32; 4]; 3] = [[1.0 / w, 1.0 / h, 0.0, 0.0], U, V];
                ctx.UpdateSubresource(&self.cb, 0, None, data.as_ptr() as *const _, 0, 0);
                ctx.OMSetRenderTargets(Some(&[Some(rtv)]), None);
                ctx.OMSetBlendState(&self.opaque, None, 0xffff_ffff);
                let vp = D3D11_VIEWPORT { TopLeftX: at.left as f32 / 2.0, TopLeftY: at.top as f32 / 2.0, Width: w / 2.0, Height: h / 2.0, MinDepth: 0.0, MaxDepth: 1.0 };
                ctx.RSSetViewports(Some(&[vp]));
                ctx.IASetInputLayout(None);
                ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                ctx.VSSetShader(&self.vs, None);
                ctx.PSSetShader(&self.ps, None);
                ctx.PSSetShaderResources(0, Some(&[Some(srv)]));
                ctx.PSSetSamplers(0, Some(&[Some(self.soft.clone())]));
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None]));
                ctx.OMSetRenderTargets(None, None);
            }
            Ok(())
        }
    }

    unsafe fn texture(device: &ID3D11Device, format: DXGI_FORMAT, usage: D3D11_USAGE, bind: i32, cpu: i32, data: Option<&[u32]>) -> Result<ID3D11Texture2D, String> { // SAFETY: callers pass a live device; `data` holds SIDE x SIDE points.
        let td = D3D11_TEXTURE2D_DESC {
            Width: SIDE,
            Height: SIDE,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: usage,
            BindFlags: bind as u32,
            CPUAccessFlags: cpu as u32,
            MiscFlags: 0,
        };
        let init = data.map(|d| D3D11_SUBRESOURCE_DATA { pSysMem: d.as_ptr() as *const _, SysMemPitch: SIDE * 4, SysMemSlicePitch: 0 });
        let mut t = None;
        device.CreateTexture2D(&td, init.as_ref().map(|i| i as *const _), Some(&mut t)).map_err(e("test texture"))?; // English for everybody
        t.ok_or_else(|| "no test texture".into()) // English for everybody
    }

    /// red and blue: solid above, standing and lying lines of one point below
    fn test_picture() -> Vec<u32> {
        let (red, blue) = (0xffff_0000u32, 0xff00_00ffu32);
        let half = SIDE / 2;
        (0..SIDE * SIDE).map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let is_red = match (y < half, x < half) { (true, left) => left, (false, true) => x % 2 == 0, (false, false) => y % 2 == 0 };
            if is_red { red } else { blue }
        }).collect()
    }

    pub(super) fn driver_takes_one_point(device: &ID3D11Device, ctx: &ID3D11DeviceContext, vdev: &ID3D11VideoDevice, vctx: &ID3D11VideoContext) -> Result<Option<bool>, String> {
        unsafe { // SAFETY: objects made here on the caller's live device; the rows read lie inside the mapped texture (RowPitch per row, colours below the SIDE rows of brightness).
            let pic = texture(device, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0, 0, Some(&test_picture()))?;
            let out = texture(device, DXGI_FORMAT_NV12, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0, 0, None)?;
            let back = texture(device, DXGI_FORMAT_NV12, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0, None)?;
            let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
            let cd = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: SIDE,
                InputHeight: SIDE,
                OutputFrameRate: rate,
                OutputWidth: SIDE,
                OutputHeight: SIDE,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED, // as the capture asks for it (gpucap.rs)
            };
            let venum = vdev.CreateVideoProcessorEnumerator(&cd).map_err(e("test enumerator"))?; // English for everybody
            let vproc = vdev.CreateVideoProcessor(&venum, 0).map_err(e("test processor"))?; // English for everybody
            vctx.VideoProcessorSetStreamAutoProcessingMode(&vproc, 0, false);
            if let Ok(vc1) = vctx.cast::<ID3D11VideoContext1>() {
                vc1.VideoProcessorSetStreamColorSpace1(&vproc, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
                vc1.VideoProcessorSetOutputColorSpace1(&vproc, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            }
            let view = crate::gpucap::in_view(vdev, &venum, &pic)?;
            let od = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } },
            };
            let mut ov = None;
            vdev.CreateVideoProcessorOutputView(&out, &venum, &od, Some(&mut ov)).map_err(e("test output"))?; // English for everybody
            let ov = ov.ok_or("no test output")?; // English for everybody
            let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM { Enable: TRUE, pInputSurface: ManuallyDrop::new(Some(view)), ..Default::default() }];
            let done = vctx.VideoProcessorBlt(&vproc, &ov, 0, &streams);
            ManuallyDrop::drop(&mut streams[0].pInputSurface);
            done.map_err(e("test conversion"))?; // English for everybody
            ctx.CopyResource(&back, &out);
            let back: ID3D11Resource = back.cast().map_err(e("test copy"))?; // English for everybody
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&back, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(e("test read"))?; // English for everybody
            // two bytes for each colour, the second is V
            let v = FIELDS.map(|(x, y)| *(m.pData as *const u8).add((SIDE as usize + y) * m.RowPitch as usize + x * 2 + 1));
            ctx.Unmap(&back, 0);
            Ok(takes_one_point(v[0], v[1], v[2], v[3]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_point_is_told_from_a_mix() {
        // V of pure red is 240, of pure blue 118
        assert_eq!(takes_one_point(240, 118, 240, 118), Some(true), "one of four");
        assert_eq!(takes_one_point(240, 118, 118, 179), Some(true), "one of two, mixed up and down only");
        assert_eq!(takes_one_point(240, 118, 179, 238), Some(true), "and the other way");
        assert_eq!(takes_one_point(240, 118, 179, 179), Some(false), "all four");
        assert_eq!(takes_one_point(240, 118, 150, 205), Some(false), "a wider mix");
        assert_eq!(takes_one_point(128, 128, 128, 128), None, "a grey or empty picture says nothing");
    }

    #[test]
    fn the_colours_are_the_ones_of_bt709_video() {
        let yuv = |k: [f32; 4], c: [f32; 3]| ((k[0] * c[0] + k[1] * c[1] + k[2] * c[2] + k[3]) * 255.0).round() as i32;
        let (red, blue, white, black, green) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0; 3], [0.0; 3], [0.0, 1.0, 0.0]);
        assert_eq!((yuv(U, red), yuv(V, red)), (102, 240));
        assert_eq!((yuv(U, blue), yuv(V, blue)), (240, 118));
        assert_eq!((yuv(U, green), yuv(V, green)), (42, 26));
        assert_eq!([yuv(U, white), yuv(V, white), yuv(U, black), yuv(V, black)], [128; 4], "grey has no colour");
    }
}
