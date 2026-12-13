// Independent offscreen experiment. See README for design credits and scope.
use std::io::{BufReader, Read};
use std::time::Instant;
use wgpu::{TextureFormat as Format, TextureUsages as Usage, *};

const W: u32 = 640;
const H: u32 = 360;
const PIXELS: usize = (W * H) as usize;
const WARMUP: usize = 24;
const COUNT: usize = 240;

fn texture(device: &Device, format: Format, scale: u32) -> Texture {
    let mut usage = Usage::COPY_DST | Usage::TEXTURE_BINDING;
    if format == Format::Bgra8Unorm {
        usage |= Usage::RENDER_ATTACHMENT | Usage::COPY_SRC;
    }
    device.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width: W / scale,
            height: H / scale,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn layout(stride: u32) -> TexelCopyBufferLayout {
    TexelCopyBufferLayout {
        bytes_per_row: Some(stride),
        ..Default::default()
    }
}

fn upload(queue: &Queue, tex: &Texture, data: &[u8], stride: u32) {
    queue.write_texture(tex.as_image_copy(), data, layout(stride), tex.size());
}

fn pipeline(device: &Device, entry: &str) -> RenderPipeline {
    let module = device.create_shader_module(include_wgsl!("frame.wgsl"));
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("vertex"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some(entry),
            targets: &[Some(Format::Bgra8Unorm.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn bind(device: &Device, pipeline: &RenderPipeline, textures: &[Texture]) -> BindGroup {
    let views: Vec<_> = textures
        .iter()
        .map(|t| t.create_view(&Default::default()))
        .collect();
    let entries: Vec<_> = views
        .iter()
        .enumerate()
        .map(|(i, view)| BindGroupEntry {
            binding: i as u32,
            resource: BindingResource::TextureView(view),
        })
        .collect();
    device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

fn draw(
    encoder: &mut CommandEncoder,
    pipeline: &RenderPipeline,
    inputs: &BindGroup,
    output: &TextureView,
) {
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: output,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(Color::BLACK),
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, inputs, &[]);
    pass.draw(0..3, 0..1);
}

fn readback(device: &Device, queue: &Queue, output: &Texture, path: &str) {
    let buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size: (PIXELS * 4) as u64,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        output.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: layout(W * 4),
        },
        output.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(MapMode::Read, Result::unwrap);
    device.poll(PollType::wait_indefinitely()).unwrap();
    std::fs::write(path, &*buffer.slice(..).get_mapped_range().unwrap()).unwrap();
}

fn main() {
    let [_, mode, input, output]: [String; 4] = std::env::args()
        .collect::<Vec<_>>()
        .try_into()
        .expect("MODE INPUT OUTPUT");
    let planes = match mode.as_str() {
        "fresh" | "reuse" => false,
        "direct" | "intermediate" => true,
        _ => panic!("unknown mode"),
    };
    let mut reader = BufReader::new(std::fs::File::open(input).unwrap());
    let mut frame = vec![0; if planes { PIXELS * 3 / 2 } else { PIXELS * 4 }];
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    eprintln!("{:?}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let packed = || texture(&device, Format::Bgra8Unorm, 1);
    let final_image = packed();
    let target = final_image.create_view(&Default::default());
    let convert = pipeline(&device, if planes { "nv12" } else { "packed" });
    let mut textures = if planes {
        vec![
            texture(&device, Format::R8Unorm, 1),
            texture(&device, Format::Rg8Unorm, 2),
        ]
    } else {
        vec![packed()]
    };
    let mut group = bind(&device, &convert, &textures);
    let extra = (mode == "intermediate").then(|| {
        let intermediate = packed();
        let blit = pipeline(&device, "packed");
        let source = bind(&device, &blit, std::slice::from_ref(&intermediate));
        (intermediate.create_view(&Default::default()), blit, source)
    });
    let mut cpu = 0.;
    let mut elapsed = Vec::new();
    for i in 0..WARMUP + COUNT {
        reader.read_exact(&mut frame).unwrap();
        let clock = cpu_time::ProcessTime::now();
        let start = Instant::now();
        if mode == "fresh" {
            textures[0] = packed();
            group = bind(&device, &convert, &textures);
        }
        if planes {
            upload(&queue, &textures[0], &frame[..PIXELS], W);
            upload(&queue, &textures[1], &frame[PIXELS..], W);
        } else {
            upload(&queue, &textures[0], &frame, W * 4);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if let Some((view, blit, source)) = &extra {
            draw(&mut encoder, &convert, &group, view);
            draw(&mut encoder, blit, source, &target);
        } else {
            draw(&mut encoder, &convert, &group, &target);
        }
        queue.submit([encoder.finish()]);
        device.poll(PollType::wait_indefinitely()).unwrap();
        if i >= WARMUP {
            elapsed.push(start.elapsed().as_secs_f64() * 1000.);
            cpu += clock.elapsed().as_secs_f64() * 1000.;
        }
    }
    elapsed.sort_by(f64::total_cmp);
    let rss = memory_stats::memory_stats().unwrap().physical_mem as f64 / 1048576.;
    let late = elapsed.iter().filter(|&&ms| ms > 1000. / 24.).count();
    readback(&device, &queue, &final_image, &output);
    println!(
        "{mode} {} {} {} {rss} {late}",
        cpu / COUNT as f64,
        elapsed[COUNT / 2],
        elapsed[COUNT * 95 / 100 - 1]
    );
}
