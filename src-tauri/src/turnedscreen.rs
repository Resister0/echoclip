//! A monitor that is turned in Windows (portrait, or a handheld whose panel stands upright inside): Desktop Duplication and
//! ffmpeg's ddagrab hand over the picture as the panel has it, lying on its side, while the size Windows gives for the monitor
//! and the mouse pointer's place are upright. So the picture is turned here before anything else sees it. Windows' other
//! way, Graphics Capture, turns it by itself. Used by gpucap.rs, and by ffmpeg's ways in capture.rs and media.rs.

/// Where the upright picture's points lie in the one Windows hands over: the corner its top left comes from, the way to go
/// for a step to the right, and for a step down (all in 0-1 of that picture). `quarters` = quarter turns clockwise, as Windows says.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn look(quarters: u32) -> [[f32; 2]; 3] {
    match quarters {
        1 => [[0.0, 1.0], [0.0, -1.0], [1.0, 0.0]],
        2 => [[1.0, 1.0], [-1.0, 0.0], [0.0, -1.0]],
        3 => [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]],
        _ => [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
    }
}

/// Is this picture still to be turned? By a quarter only when it hasn't the monitor's upright size yet: a driver that
/// hands it over upright already stays as it is.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn needs(quarters: u32, picture: (u32, u32), monitor: (u32, u32)) -> bool {
    match quarters {
        1 | 3 => picture.0 == picture.1 || picture != monitor,
        2 => true,
        _ => false,
    }
}

/// quarter turns of the monitor picked in Settings
#[cfg(windows)]
pub fn of(monitor: &str) -> u32 {
    crate::gpucap::turn_of(monitor)
}
#[cfg(not(windows))]
pub fn of(_monitor: &str) -> u32 {
    0
}

/// The same for ffmpeg, behind its "ddagrab=...,hwdownload,format=bgra"
pub fn filter(quarters: u32) -> &'static str {
    match quarters {
        1 => ",transpose=clock",
        2 => ",hflip,vflip",
        3 => ",transpose=cclock",
        _ => "",
    }
}

#[cfg(windows)]
pub use win::{quarters, Upright};

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;

    /// points are taken as they are, never mixed: text stays sharp
    const HLSL: &str = r#"
Texture2D t : register(t0); SamplerState s : register(s0);
cbuffer C : register(b0) { float2 from; float2 right; float2 down; float2 pad; };
struct V { float4 p : SV_Position; float2 uv : TEXCOORD0; };
V vs(uint id : SV_VertexID) { V o; o.uv = float2((id << 1) & 2, id & 2); o.p = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1); return o; }
float4 ps(V i) : SV_Target { return t.Sample(s, from + i.uv.x * right + i.uv.y * down); }
"#;

    fn e<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
        move |err| format!("{what}: {err}")
    }

    pub fn quarters(r: DXGI_MODE_ROTATION) -> u32 {
        match r {
            DXGI_MODE_ROTATION_ROTATE90 => 1,
            DXGI_MODE_ROTATION_ROTATE180 => 2,
            DXGI_MODE_ROTATION_ROTATE270 => 3,
            _ => 0,
        }
    }

    /// what the textures were made for: the turn, the picture's size and its format
    type For = (u32, u32, u32, i32);

    struct Turner {
        lying: ID3D11Texture2D,
        srv: ID3D11ShaderResourceView,
        upright: ID3D11Texture2D,
        rtv: ID3D11RenderTargetView,
        size: (u32, u32),
        vs: ID3D11VertexShader,
        ps: ID3D11PixelShader,
        points: ID3D11SamplerState,
        cb: ID3D11Buffer,
    }

    /// Makes nothing until a turned monitor is there. Asked again when the turn, the size or the format changes.
    #[derive(Default)]
    pub struct Upright {
        made: Option<(For, Option<Turner>)>,
    }

    impl Upright {
        /// The picture turned upright; None = it is already, or the card couldn't turn it (then it's used as it came).
        pub fn turn(&mut self, device: &ID3D11Device, ctx: &ID3D11DeviceContext, turned: DXGI_MODE_ROTATION, output: &IDXGIOutput1, tex: &ID3D11Texture2D, log: fn(&str)) -> Option<ID3D11Texture2D> {
            let q = quarters(turned);
            if q == 0 {
                self.made = None;
                return None;
            }
            let mut d = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut d) }; // SAFETY: the picture is alive until the caller releases the frame.
            let now = (q, d.Width, d.Height, d.Format.0);
            if self.made.as_ref().is_none_or(|(was, _)| *was != now) {
                // SAFETY: a question to a live output.
                let RECT { left, top, right, bottom } = unsafe { output.GetDesc() }.map(|o| o.DesktopCoordinates).unwrap_or_default();
                let t = if super::needs(q, (d.Width, d.Height), ((right - left) as u32, (bottom - top) as u32)) {
                    match Turner::new(device, q, (d.Width, d.Height), d.Format) {
                        Ok(t) => { log(&format!("gpu: the monitor is turned by {} degrees - its {}x{} picture is put upright", q * 90, d.Width, d.Height)); Some(t) }
                        Err(err) => { log(&format!("gpu: the monitor is turned, and its picture can't be ({err})")); None }
                    }
                } else {
                    None
                };
                self.made = Some((now, t));
            }
            let t = self.made.as_ref()?.1.as_ref()?;
            t.draw(ctx, tex);
            Some(t.upright.clone())
        }
    }

    impl Turner {
        fn new(device: &ID3D11Device, q: u32, (w, h): (u32, u32), format: DXGI_FORMAT) -> Result<Self, String> {
            let size = if q == 2 { (w, h) } else { (h, w) };
            unsafe { // SAFETY: D3D11 calls on the live device passed in; every description and blob outlives its call.
                let texture = |(w, h): (u32, u32), bind: i32| -> Result<ID3D11Texture2D, String> {
                    let td = D3D11_TEXTURE2D_DESC {
                        Width: w,
                        Height: h,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: bind as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: 0,
                    };
                    let mut t = None;
                    device.CreateTexture2D(&td, None, Some(&mut t)).map_err(e("texture"))?;
                    t.ok_or_else(|| "no texture".into())
                };
                let (lying, upright) = (texture((w, h), D3D11_BIND_SHADER_RESOURCE.0)?, texture(size, D3D11_BIND_RENDER_TARGET.0)?);
                let vsb = crate::gpucap::compile(HLSL, "vs", "vs_4_0")?;
                let psb = crate::gpucap::compile(HLSL, "ps", "ps_4_0")?;
                let (mut srv, mut rtv, mut vs, mut ps, mut points, mut cb) = (None, None, None, None, None, None);
                device.CreateShaderResourceView(&lying, None, Some(&mut srv)).map_err(e("SRV"))?;
                device.CreateRenderTargetView(&upright, None, Some(&mut rtv)).map_err(e("RTV"))?;
                device.CreateVertexShader(crate::gpucap::blob(&vsb), None, Some(&mut vs)).map_err(e("VS"))?;
                device.CreatePixelShader(crate::gpucap::blob(&psb), None, Some(&mut ps)).map_err(e("PS"))?;
                let sd = D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                device.CreateSamplerState(&sd, Some(&mut points)).map_err(e("sampler"))?;
                let [from, right, down] = super::look(q);
                let data = [from, right, down, [0.0; 2]];
                let bd = D3D11_BUFFER_DESC { ByteWidth: 32, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
                let init = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr() as *const _, SysMemPitch: 0, SysMemSlicePitch: 0 };
                device.CreateBuffer(&bd, Some(&init), Some(&mut cb)).map_err(e("cbuffer"))?;
                Ok(Turner {
                    lying,
                    srv: srv.ok_or("no srv")?,
                    upright,
                    rtv: rtv.ok_or("no rtv")?,
                    size,
                    vs: vs.ok_or("no vs")?,
                    ps: ps.ok_or("no ps")?,
                    points: points.ok_or("no sampler")?,
                    cb: cb.ok_or("no cbuffer")?,
                })
            }
        }

        fn draw(&self, ctx: &ID3D11DeviceContext, tex: &ID3D11Texture2D) {
            unsafe { // SAFETY: D3D11 calls on this context with this struct's own textures; `tex` has the size and format `lying` was made for.
                ctx.CopyResource(&self.lying, tex);
                ctx.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
                ctx.OMSetBlendState(None, None, 0xffff_ffff);
                let vp = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: self.size.0 as f32, Height: self.size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 };
                ctx.RSSetViewports(Some(&[vp]));
                ctx.IASetInputLayout(None);
                ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                ctx.VSSetShader(&self.vs, None);
                ctx.PSSetShader(&self.ps, None);
                ctx.PSSetShaderResources(0, Some(&[Some(self.srv.clone())]));
                ctx.PSSetSamplers(0, Some(&[Some(self.points.clone())]));
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None]));
                ctx.OMSetRenderTargets(None, None);
            }
        }
    }

    /// By hand or under Wine: cargo test turned_by_the_card -- --ignored --nocapture
    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::Foundation::HMODULE;

        #[test]
        #[ignore]
        fn turned_by_the_card() {
            let made = [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP].into_iter().find_map(|kind| {
                let (mut d, mut c) = (None, None);
                // SAFETY: a device of the test's own.
                unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)) }.ok()?;
                d.zip(c)
            });
            let (d, c) = made.unwrap();
            let (w, h) = (192u32, 108u32);
            let lying: Vec<u32> = (0..w * h).map(|i| 0xff00_0000 | (i % w) << 8 | (i / w)).collect();
            for q in 1..=3 {
                let t = Turner::new(&d, q, (w, h), DXGI_FORMAT_B8G8R8A8_UNORM).unwrap();
                let (uw, uh) = t.size;
                let mut td = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
                let init = D3D11_SUBRESOURCE_DATA { pSysMem: lying.as_ptr() as *const _, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
                let (mut pic, mut back) = (None, None);
                let mut got = Vec::new();
                // SAFETY: textures of the test's own; the rows read lie inside the mapped one, RowPitch apart.
                unsafe {
                    d.CreateTexture2D(&td, Some(&init), Some(&mut pic)).unwrap();
                    (td.Width, td.Height, td.Usage, td.BindFlags, td.CPUAccessFlags) = (uw, uh, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
                    d.CreateTexture2D(&td, None, Some(&mut back)).unwrap();
                    let back = back.unwrap();
                    t.draw(&c, &pic.unwrap());
                    c.CopyResource(&back, &t.upright);
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    c.Map(&back, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
                    for y in 0..uh as usize {
                        got.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize) as *const u32, uw as usize));
                    }
                    c.Unmap(&back, 0);
                }
                let want = super::super::tests::upright(&lying, (w, h), q);
                let wrong = got.iter().zip(&want).filter(|(a, b)| a != b).count();
                println!("{} degrees: {uw}x{uh}, {wrong} of {} points wrong", q * 90, want.len());
                assert_eq!((got.len(), wrong), (want.len(), 0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// turned point by point, the slow and plain way
    pub(super) fn upright(lying: &[u32], (w, h): (u32, u32), q: u32) -> Vec<u32> {
        let (uw, uh) = if q % 2 == 1 { (h, w) } else { (w, h) };
        let mut v = Vec::new();
        for y in 0..uh {
            for x in 0..uw {
                let (lx, ly) = match q { 1 => (y, h - 1 - x), 2 => (w - 1 - x, h - 1 - y), 3 => (w - 1 - y, x), _ => (x, y) };
                v.push(lying[(ly * w + lx) as usize]);
            }
        }
        v
    }

    #[test]
    fn a_lying_picture_stands_up() {
        // the picture as it stands, seen through the numbers the card gets
        let seen = |lying: &[u32], (w, h): (u32, u32), q: u32| {
            let (uw, uh) = if q % 2 == 1 { (h, w) } else { (w, h) };
            let [at, right, down] = look(q);
            let mut v = Vec::new();
            for y in 0..uh {
                for x in 0..uw {
                    let (u, d) = ((x as f32 + 0.5) / uw as f32, (y as f32 + 0.5) / uh as f32);
                    let p = |i: usize| at[i] + u * right[i] + d * down[i];
                    v.push(lying[((p(1) * h as f32) as u32 * w + (p(0) * w as f32) as u32) as usize]);
                }
            }
            v
        };
        for q in 0..4 {
            assert_eq!(seen(&[1, 2, 3, 4, 5, 6], (3, 2), q), upright(&[1, 2, 3, 4, 5, 6], (3, 2), q), "{q} quarters");
        }
        // a portrait monitor showing 1 2 / 3 4 / 5 6. At 90 degrees its top edge comes lying on the left, read from below
        // (a clip from a tester's monitor, 2 Jan 2027), at 270 on the right
        assert_eq!(seen(&[2, 4, 6, 1, 3, 5], (3, 2), 1), [1, 2, 3, 4, 5, 6]);
        assert_eq!(seen(&[5, 3, 1, 6, 4, 2], (3, 2), 3), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn only_a_picture_that_lies_is_turned() {
        assert!(needs(1, (1920, 1080), (1080, 1920)), "a portrait monitor");
        assert!(needs(3, (1200, 1920), (1920, 1200)), "a handheld with an upright panel");
        assert!(!needs(1, (1080, 1920), (1080, 1920)), "turned by the driver already");
        assert!(needs(1, (1000, 1000), (1000, 1000)) && needs(2, (1920, 1080), (1920, 1080)), "the size can't tell, Windows does");
        assert!(!needs(0, (1440, 1080), (1920, 1080)), "a game's own mode on a normal monitor");
    }
}
