use anyhow::Result;
use egui::epaint::{ImageData, Primitive};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::{Fxc::D3DCompile, *},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, PCSTR, s},
};
const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    xy: [f32; 2],
    uv: [f32; 2],
    color: [u8; 4],
}
#[derive(Default)]
struct Buffer {
    gpu: Option<ID3D11Buffer>,
    capacity: usize,
}
impl Buffer {
    fn upload<T: Copy>(
        &mut self,
        d: &ID3D11Device,
        c: &ID3D11DeviceContext,
        kind: D3D11_BIND_FLAG,
        data: &[T],
    ) -> Result<()> {
        let bytes = std::mem::size_of_val(data);
        if bytes == 0 {
            return Ok(());
        }
        unsafe {
            if bytes > self.capacity {
                self.capacity = bytes.next_power_of_two();
                d.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: self.capacity.try_into()?,
                        Usage: D3D11_USAGE_DYNAMIC,
                        BindFlags: kind.0 as _,
                        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as _,
                        ..Default::default()
                    },
                    None,
                    Some(&mut self.gpu),
                )?;
            }
            let b = self.gpu.as_ref().unwrap();
            let mut map = Default::default();
            c.Map(b, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), map.pData.cast(), data.len());
            c.Unmap(b, 0);
        }
        Ok(())
    }
}
pub struct Renderer {
    d: ID3D11Device,
    c: ID3D11DeviceContext,
    pub swap: IDXGISwapChain2,
    pub wait: HANDLE,
    target: Option<ID3D11RenderTargetView>,
    size: [u32; 2],
    texture: Option<ID3D11Texture2D>,
    view: Option<ID3D11ShaderResourceView>,
    vb: Buffer,
    ib: Buffer,
    verts: Vec<Vertex>,
    indices: Vec<u32>,
    calls: Vec<(RECT, u32, u32)>,
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.wait);
        }
    }
}
fn shader(entry: PCSTR, model: PCSTR) -> Result<Vec<u8>> {
    unsafe {
        let src = include_bytes!("../shaders/mesh.hlsl");
        let mut blob = None;
        D3DCompile(
            src.as_ptr().cast(),
            src.len(),
            None,
            None,
            None,
            entry,
            model,
            0,
            0,
            &mut blob,
            None,
        )?;
        let b = blob.unwrap();
        Ok(std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize()).to_vec())
    }
}
impl Renderer {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let d = device.unwrap();
            let c = context.unwrap();
            let adapter = d.cast::<IDXGIDevice>()?.GetAdapter()?;
            tracing::info!(
                "GPU {}",
                String::from_utf16_lossy(&adapter.GetDesc()?.Description).trim_end_matches('\0')
            );
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let swap: IDXGISwapChain2 = factory
                .CreateSwapChainForHwnd(
                    &d,
                    hwnd,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 2,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                        Flags: FLAGS.0 as _,
                        ..Default::default()
                    },
                    None,
                    None,
                )?
                .cast()?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            swap.SetMaximumFrameLatency(1)?;
            let vs = shader(s!("vs"), s!("vs_5_0"))?;
            let (mut vertex, mut pixel, mut layout) = (None, None, None);
            d.CreateVertexShader(&vs, None, Some(&mut vertex))?;
            d.CreatePixelShader(&shader(s!("ps"), s!("ps_5_0"))?, None, Some(&mut pixel))?;
            let fields = [
                (s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, 0),
                (s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 8),
                (s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 16),
            ]
            .map(|(name, fmt, offset)| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: fmt,
                AlignedByteOffset: offset,
                ..Default::default()
            });
            d.CreateInputLayout(&fields, &vs, Some(&mut layout))?;
            c.IASetInputLayout(layout.as_ref());
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(vertex.as_ref(), None);
            c.PSSetShader(pixel.as_ref(), None);
            let (mut blend, mut raster, mut sampler) = (None, None, None);
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: TRUE,
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: 15,
            };
            d.CreateBlendState(&desc, Some(&mut blend))?;
            c.OMSetBlendState(blend.as_ref(), None, u32::MAX);
            d.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    ScissorEnable: TRUE,
                    DepthClipEnable: TRUE,
                    ..Default::default()
                },
                Some(&mut raster),
            )?;
            c.RSSetState(raster.as_ref());
            d.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxAnisotropy: 1,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            c.PSSetSamplers(0, Some(&[sampler]));
            let wait = swap.GetFrameLatencyWaitableObject();
            anyhow::ensure!(!wait.is_invalid(), "DXGI frame handle unavailable");
            Ok(Self {
                d,
                c,
                swap,
                wait,
                target: None,
                size: [0; 2],
                texture: None,
                view: None,
                vb: Default::default(),
                ib: Default::default(),
                verts: vec![],
                indices: vec![],
                calls: vec![],
            })
        }
    }
    pub fn draw(
        &mut self,
        size: [u32; 2],
        ctx: &egui::Context,
        out: egui::FullOutput,
        sync: bool,
    ) -> Result<()> {
        unsafe {
            let [w, h] = size;
            let c = &self.c;
            let d = &self.d;
            if self.size != size {
                c.OMSetRenderTargets(None, None);
                self.target = None;
                self.swap
                    .ResizeBuffers(2, w, h, DXGI_FORMAT_UNKNOWN, FLAGS)?;
                let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
                d.CreateRenderTargetView(&back, None, Some(&mut self.target))?;
                c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    Width: w as _,
                    Height: h as _,
                    MaxDepth: 1.,
                    ..Default::default()
                }]));
                self.size = size;
            }
            for (_, delta) in out.textures_delta.set {
                let [width, height] = delta.image.size().map(|v| v as u32);
                let pixels: Vec<_> = match delta.image {
                    ImageData::Font(f) => f.srgba_pixels(None).collect(),
                    ImageData::Color(a) => a.pixels.clone(),
                };
                c.PSSetShaderResources(0, Some(&[None]));
                if delta.pos.is_none() {
                    d.CreateTexture2D(
                        &D3D11_TEXTURE2D_DESC {
                            Width: width,
                            Height: height,
                            MipLevels: 1,
                            ArraySize: 1,
                            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                            SampleDesc: DXGI_SAMPLE_DESC {
                                Count: 1,
                                Quality: 0,
                            },
                            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as _,
                            ..Default::default()
                        },
                        None,
                        Some(&mut self.texture),
                    )?;
                    d.CreateShaderResourceView(
                        self.texture.as_ref().unwrap(),
                        None,
                        Some(&mut self.view),
                    )?;
                }
                let [x, y] = delta.pos.unwrap_or_default().map(|v| v as u32);
                c.UpdateSubresource(
                    self.texture.as_ref().unwrap(),
                    0,
                    Some(&D3D11_BOX {
                        left: x,
                        top: y,
                        right: x + width,
                        bottom: y + height,
                        front: 0,
                        back: 1,
                    }),
                    pixels.as_ptr().cast(),
                    width * 4,
                    0,
                );
            }
            self.verts.clear();
            self.indices.clear();
            self.calls.clear();
            let scale = out.pixels_per_point;
            for p in ctx.tessellate(out.shapes, scale) {
                let Primitive::Mesh(m) = p.primitive else {
                    continue;
                };
                let base = self.verts.len() as u32;
                let r = p.clip_rect * scale;
                self.calls.push((
                    RECT {
                        left: r.left() as _,
                        right: r.right().ceil() as _,
                        top: r.top() as _,
                        bottom: r.bottom().ceil() as _,
                    },
                    self.indices.len() as _,
                    m.indices.len() as _,
                ));
                self.verts.extend(m.vertices.iter().map(|v| Vertex {
                    xy: [
                        v.pos.x * scale * 2. / w as f32 - 1.,
                        1. - v.pos.y * scale * 2. / h as f32,
                    ],
                    uv: v.uv.into(),
                    color: v.color.to_array(),
                }));
                self.indices.extend(m.indices.iter().map(|i| i + base));
            }
            self.vb
                .upload(d, c, D3D11_BIND_VERTEX_BUFFER, &self.verts)?;
            self.ib
                .upload(d, c, D3D11_BIND_INDEX_BUFFER, &self.indices)?;
            c.IASetVertexBuffers(
                0,
                1,
                Some(&self.vb.gpu),
                Some(&(size_of::<Vertex>() as u32)),
                Some(&0),
            );
            c.IASetIndexBuffer(self.ib.gpu.as_ref(), DXGI_FORMAT_R32_UINT, 0);
            c.PSSetShaderResources(0, Some(std::slice::from_ref(&self.view)));
            c.OMSetRenderTargets(Some(std::slice::from_ref(&self.target)), None);
            c.ClearRenderTargetView(self.target.as_ref().unwrap(), &[0.004, 0.006, 0.01, 1.]);
            for &(rect, offset, count) in &self.calls {
                c.RSSetScissorRects(Some(&[rect]));
                c.DrawIndexed(count, offset, 0);
            }
            self.swap.Present(sync as u32, DXGI_PRESENT(0)).ok()?;
            Ok(())
        }
    }
}
