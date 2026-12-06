//! Draws the canvas on the graphics card (wgpu: Direct3D 12 on Windows, Metal on a Mac, Vulkan on Linux). What stays
//! still is sent to the card once as two pictures (under and over the moving walls); each frame the card then draws
//! the moving patterns itself from a few numbers, so nothing is copied to the card while a pattern moves (except
//! moving pictures, which are still drawn on the CPU). The finished frame stays in the card's memory and the window
//! shows it from there.
use slint::wgpu_30::wgpu;
use tilesmith_core::project::Canvas;
use tilesmith_render::scene::{Kind, Scene};

const SHADER: &str = r#"
struct U {
    rect: vec4<f32>,
    canvas: vec4<f32>,
    col: vec4<f32>,
    a: vec4<f32>,
    tc: vec4<f32>,
    mode: vec4<u32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var msk: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    let p = u.rect.xy + c[i] * u.rect.zw;
    return vec4(p.x / u.canvas.x * 2.0 - 1.0, 1.0 - p.y / u.canvas.y * 2.0, 0.0, 1.0);
}

// CSS hsl(h, 100%, 50%), rounded to 8 bits like the CPU drawing
fn hsl(h: f32) -> vec3<f32> {
    var o: vec3<f32>;
    let n = vec3(0.0, 8.0, 4.0);
    for (var j = 0; j < 3; j++) {
        let k = (n[j] + h / 30.0) % 12.0;
        o[j] = round((0.5 - 0.5 * clamp(min(k - 3.0, 9.0 - k), -1.0, 1.0)) * 255.0) / 255.0;
    }
    return o;
}

fn tcyc(i: i32) -> vec3<f32> {
    let j = ((i % 3) + 3) % 3;
    if j == 0 { return vec3(1.0, 0.0, 0.0); }
    if j == 1 { return vec3(0.0, 1.0, 0.0); }
    return vec3(0.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let lp = pos.xy - u.rect.xy;
    let ip = vec2<i32>(floor(lp));
    var c = vec4(0.0);
    switch u.mode.x {
        case 1u: { c = u.col; }
        case 2u: {
            let s6 = clamp(lp.x / u.rect.z, 0.0, 1.0) * 6.0;
            let i = min(floor(s6), 5.0);
            let base = mix(hsl((i * 60.0 + u.a.x * 60.0) % 360.0), hsl(((i + 1.0) * 60.0 + u.a.x * 60.0) % 360.0), s6 - i);
            let g = clamp(lp.y / u.rect.w, 0.0, 1.0);
            var ov: vec4<f32>;
            if g < 0.5 {
                ov = mix(vec4(1.0, 1.0, 1.0, 0.7), vec4(1.0, 1.0, 1.0, 0.0), g / 0.5);
            } else {
                ov = mix(vec4(1.0, 1.0, 1.0, 0.0), vec4(0.0, 0.0, 0.0, 0.6), (g - 0.5) / 0.5);
            }
            c = vec4(ov.rgb * ov.a + base * (1.0 - ov.a), 1.0);
        }
        case 3u: {
            let px = lp.x + u.tc.z;
            let q = floor(px / u.tc.x);
            let r = floor((lp.y + u.tc.w) / u.tc.y);
            var i = i32(q) + 2 * i32(r) + i32(u.a.x);
            let o = min(u.tc.x, round(u.tc.x * u.a.y));
            if u.a.y > 0.0 && px - q * u.tc.x < o { i = i + 1; }
            let ov = textureLoad(tex, ip, 0);
            c = vec4(ov.rgb + tcyc(i) * (1.0 - ov.a), 1.0);
        }
        case 4u: {
            // moved by whole pixels (nearest, like the CPU drawing), wrapping at the pattern's edges
            let sz = vec2<i32>(textureDimensions(tex));
            let tp = vec2<i32>(floor(lp - u.a.xy)) % sz;
            c = textureLoad(tex, (tp + sz) % sz, 0);
        }
        default: { c = textureLoad(tex, ip, 0); }
    }
    if u.mode.y == 1u {
        c = c * textureLoad(msk, ip, 0).r;
    }
    return c;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Uni {
    rect: [f32; 4],
    canvas: [f32; 4],
    col: [f32; 4],
    a: [f32; 4],
    tc: [f32; 4],
    mode: [u32; 4],
}

fn bytes(u: &Uni) -> &[u8] {
    // Uni is plain f32/u32 fields with no padding
    unsafe { std::slice::from_raw_parts(u as *const Uni as *const u8, std::mem::size_of::<Uni>()) }
}

struct Draw {
    ub: wgpu::Buffer,
    bg: wgpu::BindGroup,
    uni: Uni,
    /// a wall drawn on the CPU each frame: its picture on the card
    cpu_tex: Option<wgpu::Texture>,
}

pub struct Gpu {
    dev: wgpu::Device,
    q: wgpu::Queue,
    pipe: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    smp: wgpu::Sampler,
    dummy: wgpu::TextureView,
    max: u32,
    /// the loaded canvas
    out: Option<wgpu::Texture>,
    draws: Vec<Draw>,
    scene: Option<Scene>,
}

impl Gpu {
    pub fn new(dev: &wgpu::Device, q: &wgpu::Queue) -> Gpu {
        let sm = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("canvas"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let tex_entry = |b: u32| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex_entry(1),
                tex_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("canvas"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &sm,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sm,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let smp = dev.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let g = Gpu {
            dev: dev.clone(),
            q: q.clone(),
            pipe,
            bgl,
            smp,
            dummy: dev
                .create_texture(&tdesc(1, 1, wgpu::TextureFormat::Rgba8Unorm))
                .create_view(&Default::default()),
            max: dev.limits().max_texture_dimension_2d,
            out: None,
            draws: vec![],
            scene: None,
        };
        let _ = &g.dummy;
        g
    }

    fn upload(&self, w: u32, h: u32, fmt: wgpu::TextureFormat, data: &[u8]) -> wgpu::Texture {
        let t = self.dev.create_texture(&tdesc(w, h, fmt));
        self.write(&t, w, h, data);
        t
    }

    fn write(&self, t: &wgpu::Texture, w: u32, h: u32, data: &[u8]) {
        write_tex(&self.q, t, w, h, data)
    }
}

fn write_tex(q: &wgpu::Queue, t: &wgpu::Texture, w: u32, h: u32, data: &[u8]) {
    {
        let bpp = (data.len() / (w as usize * h as usize).max(1)) as u32;
        q.write_texture(
            t.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * bpp),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }
}

impl Gpu {
    fn draw_for(&self, uni: Uni, tex: &wgpu::TextureView, msk: &wgpu::TextureView) -> Draw {
        let ub = self.dev.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Uni>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.q.write_buffer(&ub, 0, bytes(&uni));
        let bg = self.dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ub.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(tex),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(msk),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.smp),
                },
            ],
        });
        Draw {
            ub,
            bg,
            uni,
            cpu_tex: None,
        }
    }

    /// can the card hold a canvas this size
    pub fn fits(&self, c: &Canvas) -> bool {
        (c.cw.max(1) as u32) <= self.max && (c.ch.max(1) as u32) <= self.max
    }

    /// sends a split canvas to the card; the big still pictures are not kept on the CPU afterwards
    pub fn load(&mut self, mut sc: Scene) {
        use wgpu::TextureFormat::{R8Unorm, Rgba8Unorm};
        let (cw, ch) = (sc.cw, sc.ch);
        let canvas = [cw as f32, ch as f32, 0.0, 0.0];
        let full = |mode: u32| Uni {
            rect: [0.0, 0.0, cw as f32, ch as f32],
            canvas,
            mode: [mode, 0, 0, 0],
            ..Default::default()
        };
        let mut draws = vec![];
        let under = self.upload(cw, ch, Rgba8Unorm, sc.under.data());
        draws.push(self.draw_for(
            full(0),
            &under.create_view(&Default::default()),
            &self.dummy,
        ));
        for w in &sc.walls {
            let mask = self.upload(w.w, w.h, R8Unorm, &w.mask);
            let mv = mask.create_view(&Default::default());
            let mut uni = Uni {
                rect: [w.x as f32, w.y as f32, w.w as f32, w.h as f32],
                canvas,
                ..Default::default()
            };
            let (mode, tex) = match w.kind {
                Kind::Solid => (1, None),
                Kind::Sweep => (2, None),
                Kind::Tcyc { tw, th, gx, gy } => {
                    uni.tc = [tw, th, gx, gy];
                    (
                        3,
                        w.tex
                            .as_ref()
                            .map(|t| self.upload(w.w, w.h, Rgba8Unorm, t.data())),
                    )
                }
                Kind::Scroll => (
                    4,
                    w.tex
                        .as_ref()
                        .map(|t| self.upload(w.w, w.h, Rgba8Unorm, t.data())),
                ),
                Kind::Cpu => (
                    0,
                    Some(self.dev.create_texture(&tdesc(w.w, w.h, Rgba8Unorm))),
                ),
            };
            uni.mode = [mode, 1, 0, 0];
            let tv = tex.as_ref().map(|t| t.create_view(&Default::default()));
            let mut d = self.draw_for(uni, tv.as_ref().unwrap_or(&self.dummy), &mv);
            if w.kind == Kind::Cpu {
                d.cpu_tex = tex;
            }
            draws.push(d);
        }
        if let Some(o) = &sc.over {
            let over = self.upload(cw, ch, Rgba8Unorm, o.data());
            draws.push(self.draw_for(full(0), &over.create_view(&Default::default()), &self.dummy));
        }
        // the card has them now
        sc.under = tilesmith_render::tiny_skia::Pixmap::new(1, 1).unwrap();
        sc.over = None;
        for w in &mut sc.walls {
            w.tex = None;
            w.mask = vec![];
        }
        let same = self
            .out
            .as_ref()
            .is_some_and(|o| o.width() == cw && o.height() == ch);
        if !same {
            self.out = Some(self.dev.create_texture(&wgpu::TextureDescriptor {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                ..tdesc(cw, ch, Rgba8Unorm)
            }));
        }
        self.draws = draws;
        self.scene = Some(sc);
    }

    /// the canvas is drawn on the card (not too big for it)
    pub fn on_card(&self) -> bool {
        self.scene.is_some()
    }

    /// forget the loaded canvas (the next one is drawn on the CPU)
    pub fn unload(&mut self) {
        self.scene = None;
        self.draws.clear();
        self.out = None;
    }

    /// is anything on the loaded canvas moving
    pub fn moving(&self) -> bool {
        self.scene.as_ref().is_some_and(|s| !s.walls.is_empty())
    }

    /// draws the loaded canvas at clock t and gives the picture for the window
    pub fn draw(
        &mut self,
        c: &Canvas,
        s: &serde_json::Map<String, serde_json::Value>,
        t: f64,
    ) -> Option<slint::Image> {
        let sc = self.scene.as_ref()?;
        let out = self.out.as_ref()?;
        for (k, sw) in sc.walls.iter().enumerate() {
            let (f, pic) = sc.frame(k, c, s, t);
            let d = &mut self.draws[k + 1];
            d.uni.col = f.col;
            d.uni.a = f.a;
            if sw.kind == Kind::Sweep {
                d.uni.a[0] = (t % 6.0) as f32;
            }
            self.q.write_buffer(&d.ub, 0, bytes(&d.uni));
            if let (Some(p), Some(tx)) = (pic, &d.cpu_tex) {
                write_tex(&self.q, tx, sw.w, sw.h, p.data());
            }
        }
        let view = out.create_view(&Default::default());
        let mut enc = self.dev.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&self.pipe);
            for d in &self.draws {
                rp.set_bind_group(0, &d.bg, &[]);
                rp.draw(0..6, 0..1);
            }
        }
        self.q.submit([enc.finish()]);
        slint::Image::try_from(out.clone()).ok()
    }
}

fn tdesc(w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    }
}

impl Gpu {
    /// the last drawn frame back on the CPU (premultiplied RGBA, rows packed), for outputs (NDI, Spout, recording) and checks
    #[allow(dead_code)]
    pub fn read(&self) -> Option<Vec<u8>> {
        let out = self.out.as_ref()?;
        let (w, h) = (out.width(), out.height());
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.dev.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.dev.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            out.size(),
        );
        self.q.submit([enc.finish()]);
        let sl = buf.slice(..);
        sl.map_async(wgpu::MapMode::Read, |_| {});
        self.dev.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let data = sl.get_mapped_range().ok()?;
        let mut o = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let s = (y * row) as usize;
            o.extend_from_slice(&data[s..s + (w * 4) as usize]);
        }
        Some(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block<F: std::future::Future>(f: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
            std::thread::yield_now();
        }
    }

    /// the card's picture matches the CPU drawing (TS_GPU_TEST=<project file>, needs a wgpu adapter)
    #[test]
    fn same_as_cpu() {
        let Ok(path) = std::env::var("TS_GPU_TEST") else {
            return;
        };
        let p =
            tilesmith_core::Project::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let inst = wgpu::Instance::default();
        let ad = block(inst.request_adapter(&Default::default())).expect("adapter");
        let (dev, q) = block(ad.request_device(&Default::default())).unwrap();
        let mut g = Gpu::new(&dev, &q);
        let c = p.canvas();
        for t in [0.3, 1.7, 3.9, 4.6, 12.25] {
            g.load(tilesmith_render::scene::Scene::new(c, &p.s, p.ac, 0.0));
            g.draw(c, &p.s, t).unwrap();
            let a = g.read().unwrap();
            let b = tilesmith_render::render_at(c, &p.s, p.ac, t);
            let (mut n, mut big) = (0usize, 0usize);
            for (x, y) in a.iter().zip(b.data()) {
                let d = (*x as i32 - *y as i32).abs();
                if d > 2 {
                    n += 1;
                }
                if d > 40 {
                    big += 1;
                }
            }
            eprintln!(
                "t {t}: {n} bytes differ by more than 2, {big} by more than 40 of {}",
                a.len()
            );
            if std::env::var_os("TS_GPU_PNG").is_some() {
                let mut pm =
                    tilesmith_render::tiny_skia::Pixmap::new(c.cw as u32, c.ch as u32).unwrap();
                pm.data_mut().copy_from_slice(&a);
                pm.save_png(format!("/tmp/gpu-{t}.png")).unwrap();
                b.save_png(format!("/tmp/cpu-{t}.png")).unwrap();
            }
            assert!(big * 1000 < a.len(), "too different at t {t}");
        }
    }
}
