//! Patch 009A probe: does a compute pipeline with a static sampler, stored in a
//! D3D12 pipeline library by one process, sample through its own sampler when
//! another process loads it after making other static samplers first?
//!
//! The question comes from Kemerd/VIctory-NVIDIA-RT (GPL-3.0-or-later),
//! `pipeline/library.rs` and its `examples/lut3d_probe.rs`: on an NVIDIA card
//! (4070 SUPER) such a pipeline read a 3D table through another one's sampler.
//! This is a fresh, smaller probe written for ScarlettPort; no code was copied.
//!
//! Synthetic and deterministic: a 2x1 R8_UNORM texture holding 0 and 255 is
//! sampled at u = 0.5. Through a linear sampler that is 0.5 (both texel centres
//! weigh one half); through a point sampler it is the right texel, 1.0. The
//! pipeline under test has a LINEAR static sampler; the decoys have POINT ones.
//!
//! ```text
//! static_sampler_probe store <library file> <cs.dxil>
//! static_sampler_probe load  <library file> <cs.dxil> <decoys>
//! ```
//!
//! Prints one `RESULT` line; exit 0 when the run completed (whatever the
//! value), 1 when the device or a call failed. Nothing is written but the
//! library file named.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, Interface, PCWSTR};

const NAME: &str = "patch009a static sampler probe";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(()) => {}
        Err(e) => {
            println!("RESULT error={e}");
            std::process::exit(1);
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let usage = "usage: static_sampler_probe store|load <library> <cs.dxil> [decoys]";
    let mode = args.get(1).ok_or(usage)?.as_str();
    let lib_path = std::path::PathBuf::from(args.get(2).ok_or(usage)?);
    let dxil = std::fs::read(args.get(3).ok_or(usage)?).map_err(|e| format!("dxil: {e}"))?;
    let decoys: usize = if matches!(mode, "load" | "many") { args.get(4).map_or(Ok(0), |d| d.parse()).map_err(|_| usage)? } else { 0 };
    let gpu = Gpu::new()?;
    let probe = Probe::new(&gpu)?;
    match mode {
        "store" => {
            let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
            let pso = gpu.compute(&root, &dxil)?;
            let value = probe.sample(&gpu, &root, &pso)?;
            // SAFETY: an empty blob makes an empty library.
            let library: ID3D12PipelineLibrary1 = unsafe { gpu.device.CreatePipelineLibrary::<ID3D12PipelineLibrary>(&[]) }
                .and_then(|l| l.cast())
                .map_err(|e| format!("library: {e}"))?;
            let wide = HSTRING::from(NAME);
            // SAFETY: a live pipeline.
            unsafe { library.StorePipeline(PCWSTR(wide.as_ptr()), &pso) }.map_err(|e| format!("store: {e}"))?;
            // SAFETY: the library is live; the buffer is the size it asks for.
            let size = unsafe { library.GetSerializedSize() };
            let mut bytes = vec![0u8; size];
            unsafe { library.Serialize(&mut bytes) }.map_err(|e| format!("serialize: {e}"))?;
            std::fs::write(&lib_path, &bytes).map_err(|e| format!("write: {e}"))?;
            println!("RESULT mode=store adapter=\"{}\" stored_value={value:.4} expected=0.5000 bytes={size}", gpu.name);
        }
        "load" => {
            // Other static samplers first, each with a pipeline of its own.
            let mut kept = Vec::new();
            for _ in 0..decoys {
                let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_POINT)?;
                let pso = gpu.compute(&root, &dxil)?;
                kept.push((root, pso));
            }
            let decoy_value = match kept.first() {
                Some((root, pso)) => format!("{:.4}", probe.sample(&gpu, root, pso)?),
                None => "none".into(),
            };
            // `SCARLETT_PROBE_FRESH_FIRST=1`: the device makes it before the library loads it.
            let fresh_first = std::env::var_os("SCARLETT_PROBE_FRESH_FIRST").is_some_and(|v| v == "1");
            let early = if fresh_first {
                let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
                let pso = gpu.compute(&root, &dxil)?;
                let v = probe.sample(&gpu, &root, &pso)?;
                format!("{v:.4}")
            } else {
                "not made".into()
            };
            let bytes = std::fs::read(&lib_path).map_err(|e| format!("read: {e}"))?;
            // SAFETY: the bytes outlive the library (dropped at the end of run).
            let library: ID3D12PipelineLibrary1 = unsafe { gpu.device.CreatePipelineLibrary::<ID3D12PipelineLibrary>(&bytes) }
                .and_then(|l| l.cast())
                .map_err(|e| format!("library rejected: {e}"))?;
            let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() },
                ..Default::default()
            };
            let wide = HSTRING::from(NAME);
            // SAFETY: the description points at live data.
            let loaded: ID3D12PipelineState = unsafe { library.LoadComputePipeline(PCWSTR(wide.as_ptr()), &desc) }
                .map_err(|e| format!("load: {e}"))?;
            let loaded_value = probe.sample(&gpu, &root, &loaded)?;
            // Control: the same pipeline made by the device in this process.
            let fresh = gpu.compute(&root, &dxil)?;
            let fresh_value = probe.sample(&gpu, &root, &fresh)?;
            let ok = |v: f32| (v - 0.5).abs() < 0.02;
            println!(
                "RESULT mode=load adapter=\"{}\" decoys={decoys} decoy_value={decoy_value} fresh_before_load={early} loaded_value={loaded_value:.4} \
                 fresh_value={fresh_value:.4} expected=0.5000 loaded_ok={} fresh_ok={}",
                gpu.name,
                ok(loaded_value),
                ok(fresh_value)
            );
            drop(kept);
            drop(library);
        }
        "many" => {
            // No library: `decoys` point pipelines kept alive, then a linear one.
            let mut kept = Vec::new();
            for _ in 0..decoys {
                let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_POINT)?;
                let pso = gpu.compute(&root, &dxil)?;
                kept.push((root, pso));
            }
            let (root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
            let pso = gpu.compute(&root, &dxil)?;
            let v = probe.sample(&gpu, &root, &pso)?;
            let last_decoy = match kept.last() {
                Some((r, p)) => format!("{:.4}", probe.sample(&gpu, r, p)?),
                None => "none".into(),
            };
            println!(
                "RESULT mode=many adapter=\"{}\" decoys={decoys} linear_after_decoys={v:.4} last_decoy={last_decoy} expected_linear=0.5000",
                gpu.name
            );
            drop(kept);
        }
        "inproc" => {
            // No library at all: linear, then point, then linear again, in one
            // process. `args[4]`, if given, is another shader for the point one.
            let other = match args.get(4) {
                Some(p) => std::fs::read(p).map_err(|e| format!("dxil 2: {e}"))?,
                None => dxil.clone(),
            };
            let (lin1_root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
            let lin1 = gpu.compute(&lin1_root, &dxil)?;
            let v1 = probe.sample(&gpu, &lin1_root, &lin1)?;
            let (pt_root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_POINT)?;
            let pt = gpu.compute(&pt_root, &other)?;
            let vp = probe.sample(&gpu, &pt_root, &pt)?;
            let (lin2_root, _) = gpu.root(D3D12_FILTER_MIN_MAG_MIP_LINEAR)?;
            let lin2 = gpu.compute(&lin2_root, &dxil)?;
            let v2 = probe.sample(&gpu, &lin2_root, &lin2)?;
            // And the first one again, after the point pipeline exists.
            let v1b = probe.sample(&gpu, &lin1_root, &lin1)?;
            println!(
                "RESULT mode=inproc adapter=\"{}\" other_shader={} linear_first={v1:.4} point={vp:.4} linear_after={v2:.4} \
                 linear_first_again={v1b:.4} expected_linear=0.5000 expected_point=1.0000",
                gpu.name,
                args.get(4).is_some()
            );
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}

struct Gpu {
    device: ID3D12Device1,
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    value: std::cell::Cell<u64>,
    event: HANDLE,
    name: String,
}

impl Gpu {
    fn new() -> Result<Self, String> {
        let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
        // SAFETY: plain D3D12/DXGI object creation; every out value is checked.
        unsafe {
            let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).map_err(e("factory"))?;
            let adapter: IDXGIAdapter1 =
                factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).map_err(e("adapter"))?;
            let desc = adapter.GetDesc1().map_err(e("adapter desc"))?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err("only a software adapter: the probe is for a hardware driver".into());
            }
            let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_string();
            let mut device: Option<ID3D12Device1> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).map_err(e("device"))?;
            let device = device.ok_or("no device")?;
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(e("queue"))?;
            let alloc: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(e("allocator"))?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).map_err(e("list"))?;
            list.Close().map_err(e("close"))?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(e("fence"))?;
            let event = CreateEventW(None, false, false, None).map_err(e("event"))?;
            Ok(Self { device, queue, alloc, list, fence, value: 0.into(), event, name })
        }
    }

    /// A root signature: a table of one SRV (t0), a root UAV (u0) and one
    /// static sampler (s0) with `filter`, clamped.
    fn root(&self, filter: D3D12_FILTER) -> Result<(ID3D12RootSignature, Vec<u8>), String> {
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: filter,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MipLODBias: 0.0,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            BorderColor: D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK,
            MinLOD: 0.0,
            MaxLOD: D3D12_FLOAT32_MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        // SAFETY: the description points at live data; the blob is read before release.
        unsafe {
            let mut blob: Option<ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
                .map_err(|e| format!("serialize root: {e}"))?;
            let blob = blob.ok_or("no root blob")?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()).to_vec();
            let root = self.device.CreateRootSignature(0, &bytes).map_err(|e| format!("root: {e}"))?;
            Ok((root, bytes))
        }
    }

    fn compute(&self, root: &ID3D12RootSignature, dxil: &[u8]) -> Result<ID3D12PipelineState, String> {
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() },
            ..Default::default()
        };
        // SAFETY: the description points at live data.
        unsafe { self.device.CreateComputePipelineState(&desc) }.map_err(|e| format!("pipeline: {e}"))
    }

    fn buffer(&self, heap: D3D12_HEAP_TYPE, size: u64, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> Result<ID3D12Resource, String> {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: flags,
            ..Default::default()
        };
        let mut out: Option<ID3D12Resource> = None;
        // SAFETY: plain committed resource creation.
        unsafe {
            self.device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &desc,
                state,
                None,
                &mut out,
            )
        }
        .map_err(|e| format!("buffer: {e}"))?;
        out.ok_or_else(|| "no buffer".into())
    }

    /// Records with `record`, runs the list and waits for it.
    fn run(&self, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> Result<(), String> {
        let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
        // SAFETY: one list, used by this thread alone, waited for before reuse.
        unsafe {
            self.alloc.Reset().map_err(e("allocator reset"))?;
            self.list.Reset(&self.alloc, None).map_err(e("list reset"))?;
            record(&self.list);
            self.list.Close().map_err(e("close"))?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().map_err(e("cast"))?)]);
            let v = self.value.get() + 1;
            self.value.set(v);
            self.queue.Signal(&self.fence, v).map_err(e("signal"))?;
            if self.fence.GetCompletedValue() < v {
                self.fence.SetEventOnCompletion(v, self.event).map_err(e("event"))?;
                WaitForSingleObject(self.event, 10_000);
            }
            if self.fence.GetCompletedValue() < v {
                return Err(format!("the card did not finish (device: {:?})", self.device.GetDeviceRemovedReason()));
            }
        }
        Ok(())
    }
}

/// The texture, its view and the output buffers.
struct Probe {
    heap: ID3D12DescriptorHeap,
    _texture: ID3D12Resource,
    out: ID3D12Resource,
    back: ID3D12Resource,
}

fn transition(resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a borrowed pointer the barrier never releases.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                StateBefore: before,
                StateAfter: after,
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
            }),
        },
    }
}

impl Probe {
    fn new(gpu: &Gpu) -> Result<Self, String> {
        let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 2,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: plain object creation and a mapped write of 2 bytes into a 256-byte upload buffer.
        unsafe {
            gpu.device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &tex_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut texture,
                )
                .map_err(e("texture"))?;
            let texture = texture.ok_or("no texture")?;
            let upload = gpu.buffer(D3D12_HEAP_TYPE_UPLOAD, 256, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ)?;
            let mut at = std::ptr::null_mut();
            upload.Map(0, None, Some(&mut at)).map_err(e("map"))?;
            std::ptr::copy_nonoverlapping([0u8, 255].as_ptr(), at.cast::<u8>(), 2);
            upload.Unmap(0, None);
            let out = gpu.buffer(
                D3D12_HEAP_TYPE_DEFAULT,
                256,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )?;
            let back = gpu.buffer(D3D12_HEAP_TYPE_READBACK, 256, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST)?;
            gpu.run(|list| {
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&upload),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: DXGI_FORMAT_R8_UNORM,
                                Width: 2,
                                Height: 1,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                list.ResourceBarrier(&[transition(
                    &texture,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                )]);
            })?;
            let heap: ID3D12DescriptorHeap = gpu
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(e("heap"))?;
            gpu.device.CreateShaderResourceView(&texture, None, heap.GetCPUDescriptorHandleForHeapStart());
            Ok(Self { heap, _texture: texture, out, back })
        }
    }

    /// Runs `pso` once and reads the value it stored.
    fn sample(&self, gpu: &Gpu, root: &ID3D12RootSignature, pso: &ID3D12PipelineState) -> Result<f32, String> {
        // SAFETY: live objects; the read-back is mapped after the list has run.
        unsafe {
            gpu.run(|list| {
                list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
                list.SetComputeRootSignature(root);
                list.SetPipelineState(pso);
                list.SetComputeRootDescriptorTable(0, self.heap.GetGPUDescriptorHandleForHeapStart());
                list.SetComputeRootUnorderedAccessView(1, self.out.GetGPUVirtualAddress());
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[transition(
                    &self.out,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                list.CopyBufferRegion(&self.back, 0, &self.out, 0, 4);
                list.ResourceBarrier(&[transition(
                    &self.out,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                )]);
            })?;
            let mut at = std::ptr::null_mut();
            self.back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 4 }), Some(&mut at)).map_err(|e| format!("map back: {e}"))?;
            let v = at.cast::<f32>().read_unaligned();
            self.back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            Ok(v)
        }
    }
}
