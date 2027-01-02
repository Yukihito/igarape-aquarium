// One direct queue. Standard rendering retires every submission immediately.
// The observation experiment rotates CPU-writable resources by fence value.
using Resource = ID3D12Resource;
using State = D3D12_RESOURCE_STATES;
using PSO = ID3D12PipelineState;
constexpr DXGI_FORMAT screen = DXGI_FORMAT_B8G8R8A8_UNORM, depth = DXGI_FORMAT_D32_FLOAT;
constexpr UINT shadowSize = 2048;
#define FIELD(s, i, t, m)                                                                                    \
    {s, i, DXGI_FORMAT_##t, 0, offsetof(AquaVertex, m), D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0}
static const D3D12_INPUT_ELEMENT_DESC layout[] = {
    FIELD("POSITION", 0, R32G32B32_FLOAT, position), FIELD("NORMAL", 0, R32G32B32_FLOAT, normal),
    FIELD("TEXCOORD", 0, R32G32_FLOAT, uv),          FIELD("TEXCOORD", 1, R32_FLOAT, material),
    FIELD("TEXCOORD", 2, R32_FLOAT, animal),         FIELD("COLOR", 0, R32G32B32_FLOAT, tint),
    FIELD("TEXCOORD", 3, R32_FLOAT, motion),         FIELD("TEXCOORD", 4, R32G32_FLOAT, jawGill)};
#undef FIELD
#include "graphics.h"
#include "../frame_flow.h"

struct Renderer {
    Images images;
    Ref<IDXGIFactory4> factory;
    Ref<ID3D12Device> dev;
    Ref<ID3D12CommandQueue> queue;
    Ref<ID3D12CommandAllocator> alloc;
    Ref<ID3D12GraphicsCommandList> cmd;
    Ref<ID3D12Fence> fence;
    Ref<ID3D12QueryHeap> timers;
    Ref<ID3D12DescriptorHeap> rtv, dsv, srv;
    Ref<ID3D12RootSignature> root;
    bool reflected = false, bedMap = false;
    bool waterDXR = false, shoreDXR = false, tracingWater = false;
    UINT bankVersion = 0;
    bool solarDisc = false;
    bool movingBank = false;
    bool meniscus = false;
    Ref<PSO> wetScreen, wetLens;
    UINT samples;
    UINT mirrorSamples = 0;
    explicit Renderer(UINT count) : samples(count) {}
    Ref<Resource> vertex, index, model, pigment, shadow, clockData;
    struct Targets {
        Ref<Resource> color, z, result, staging;
        State resultState = D3D12_RESOURCE_STATE_RESOLVE_DEST;
        UINT64 copyFence = 0;
    } targets;
    UINT64 frameFence = 0;
    Ref<IDXGISwapChain3> chain;
    UINT w = 0, h = 0, end = 0;
    // Observation only: render the scene at w x h, then develop into the output.
    UINT outputW = 0, outputH = 0;
    UINT64 submitted = 0, serial = 0, hz = 0;
    HANDLE done = nullptr;
    char name[512] = {};
    ~Renderer() {
        if (done)
            CloseHandle(done);
    }
    UINT sunSize = shadowSize;
    UINT timeCount = 2, queryCount = 2;
    // Optional subinterval of Prepare. Keep the shared frame groups unchanged.
    bool profileMembranes = false, profileCull = false;
    void start(UINT descriptors = gpu::view::specimenCount, UINT checkpoints = 0) {
        timeCount = 2 + checkpoints;
        queryCount = timeCount + UINT(profileMembranes) + 2 * UINT(profileCull);
        CHECK(CreateDXGIFactory1(IID_PPV_ARGS(factory.put())));
        Ref<IDXGIAdapter1> adapter;
        SIZE_T best = 0;
        for (UINT i = 0;; i++) {
            HRESULT hr = factory->EnumAdapters1(i, adapter.put());
            if (hr == DXGI_ERROR_NOT_FOUND)
                break;
            CHECK(hr);
            DXGI_ADAPTER_DESC1 a = {};
            CHECK(adapter->GetDesc1(&a));
            if (a.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)
                continue;
            if (dev.p && a.DedicatedVideoMemory <= best)
                continue;
            Ref<ID3D12Device> candidate;
            if (SUCCEEDED(
                    D3D12CreateDevice(adapter.p, D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(candidate.put())))) {
                best = a.DedicatedVideoMemory;
                dev.reset();
                dev.p = candidate.p;
                candidate.p = nullptr;
                WideCharToMultiByte(CP_UTF8, 0, a.Description, -1, name, sizeof(name), nullptr, nullptr);
            }
        }
        if (!dev.p)
            fail("No hardware D3D12 adapter", DXGI_ERROR_NOT_FOUND);
        printf("Direct3D 12 / %s\n", name);
        D3D12_COMMAND_QUEUE_DESC q = {};
        CHECK(dev->CreateCommandQueue(&q, IID_PPV_ARGS(queue.put())));
        CHECK(queue->GetTimestampFrequency(&hz));
        createRecording();
        CHECK(dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.put())));
        done = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        if (!done)
            fail("CreateEvent", HRESULT_FROM_WIN32(GetLastError()));
        heap(rtv, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, gpu::rtv::count + UINT(reflected) + UINT(bedMap));
        heap(dsv, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, gpu::dsv::count);
        heap(srv, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, descriptors);
    }
    void createRecording() {
        constexpr auto type = D3D12_COMMAND_LIST_TYPE_DIRECT;
        CHECK(dev->CreateCommandAllocator(type, IID_PPV_ARGS(alloc.put())));
        CHECK(dev->CreateCommandList(0, type, alloc.p, nullptr, IID_PPV_ARGS(cmd.put())));
        D3D12_QUERY_HEAP_DESC t = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, queryCount, 0};
        CHECK(dev->CreateQueryHeap(&t, IID_PPV_ARGS(timers.put())));
        buffer(clockData, sizeof(UINT64) * queryCount, D3D12_HEAP_TYPE_READBACK);
        buffer(model, (sizeof(AquaModelDraw) + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
    }
    void submit() {
        CHECK(cmd->Close());
        ID3D12CommandList *list[] = {cmd.p};
        queue->ExecuteCommandLists(1, list);
        CHECK(queue->Signal(fence.p, submitted + 1));
        ++submitted;
    }
    void waitFor(UINT64 value) {
        if (value > submitted)
            fail("unsignalled fence", E_UNEXPECTED);
        if (value <= serial) return;
        if (fence->GetCompletedValue() < value) {
            CHECK(fence->SetEventOnCompletion(value, done));
            if (WaitForSingleObject(done, 15000) != WAIT_OBJECT_0)
                fail("GPU timeout", E_FAIL);
        }
        CHECK(dev->GetDeviceRemovedReason());
        serial = value;
    }
    double sharedWait = 0;
    void beforeDescriptorChange() {
        if (serial == submitted) return;
        double t = now();
        waitFor(submitted);
        sharedWait += now() - t;
    }
    void resetRecording() {
        if (frameFence > serial) fail("allocator in use", E_UNEXPECTED);
        CHECK(alloc->Reset());
        CHECK(cmd->Reset(alloc.p, nullptr));
    }
    void submitAndWait() {
        submit();
        waitFor(submitted);
        resetRecording();
    }
    void heap(Ref<ID3D12DescriptorHeap> &obj, D3D12_DESCRIPTOR_HEAP_TYPE type, UINT count) {
        D3D12_DESCRIPTOR_HEAP_DESC d = {type, count,
                                        type == D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV
                                            ? D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE
                                            : D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                                        0};
        CHECK(dev->CreateDescriptorHeap(&d, IID_PPV_ARGS(obj.put())));
    }
    D3D12_CPU_DESCRIPTOR_HANDLE slot(ID3D12DescriptorHeap *obj, UINT i = 0) {
        auto handle = obj->GetCPUDescriptorHandleForHeapStart();
        auto desc = obj->GetDesc();
        if (i >= desc.NumDescriptors)
            fail("descriptor heap index", E_INVALIDARG);
        handle.ptr += i * dev->GetDescriptorHandleIncrementSize(desc.Type);
        return handle;
    }
    void create(Ref<Resource> &obj, D3D12_RESOURCE_DESC d, D3D12_HEAP_TYPE type, State state) {
        D3D12_HEAP_PROPERTIES prop = {};
        prop.Type = type;
        prop.CreationNodeMask = prop.VisibleNodeMask = 1;
        CHECK(dev->CreateCommittedResource(&prop, D3D12_HEAP_FLAG_NONE, &d, state, nullptr,
                                           IID_PPV_ARGS(obj.put())));
    }
    void buffer(Ref<Resource> &obj, UINT64 bytes, D3D12_HEAP_TYPE type) {
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_BUFFER,
                                 0,
                                 bytes,
                                 1,
                                 1,
                                 1,
                                 DXGI_FORMAT_UNKNOWN,
                                 {1, 0},
                                 D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                                 D3D12_RESOURCE_FLAG_NONE};
        create(obj, d, type,
               type == D3D12_HEAP_TYPE_UPLOAD ? D3D12_RESOURCE_STATE_GENERIC_READ
                                              : D3D12_RESOURCE_STATE_COPY_DEST);
    }
    void image(Ref<Resource> &obj, UINT width, UINT height, DXGI_FORMAT format, UINT samples,
               D3D12_RESOURCE_FLAGS flags, State state, UINT mips = 1) {
        D3D12_RESOURCE_DESC d = {
            D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0,    width, height, 1, (UINT16)mips, format, {samples, 0},
            D3D12_TEXTURE_LAYOUT_UNKNOWN,       flags};
        create(obj, d, D3D12_HEAP_TYPE_DEFAULT, state);
    }
    void transition(Resource *obj, State a, State b, UINT part = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES) {
        D3D12_RESOURCE_BARRIER bar = {};
        bar.Transition = {obj, part, a, b};
        cmd->ResourceBarrier(1, &bar);
    }
    static BYTE *map(Resource *obj, bool read = false) {
        D3D12_RANGE none = {};
        void *ptr = nullptr;
        CHECK(obj->Map(0, read ? nullptr : &none, &ptr));
        return (BYTE *)ptr;
    }
    void upload(Ref<Resource> &dst, const void *src, UINT bytes, State state) {
        Ref<Resource> tmp;
        buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        memcpy(map(tmp.p), src, bytes);
        tmp->Unmap(0, nullptr);
        buffer(dst, bytes, D3D12_HEAP_TYPE_DEFAULT);
        cmd->CopyResource(dst.p, tmp.p);
        transition(dst.p, D3D12_RESOURCE_STATE_COPY_DEST, state);
        submitAndWait();
    }
    void geometry(const AquaVertex *v, size_t bytes, const uint32_t *ix, size_t count) {
        if (!bytes || bytes % sizeof(AquaVertex) || bytes > UINT_MAX || !count || count > UINT_MAX / 4)
            fail("mesh size", E_INVALIDARG);
        end = UINT(count);
        upload(vertex, v, UINT(bytes), D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        upload(index, ix, end * 4, D3D12_RESOURCE_STATE_INDEX_BUFFER);
    }
    void texture(const AquaPng &png, Ref<Resource> &dstImage, UINT binding) {
        UINT x, y;
        BYTE *pixels;
        images.load(png, x, y, pixels);
        uploadPixels<4>(pixels, x, y, 1, dstImage, binding);
        free(pixels);
    }
    // Generate mips in the owned scratch copy, restarting for each array slice.
    template<UINT channels>
    void uploadPixels(BYTE *data, UINT width, UINT height, UINT layers, Ref<Resource> &dstImage, UINT binding,
              bool mips = true) {
        static_assert(channels == 1 || channels == 4);
        constexpr auto format = channels == 1 ? DXGI_FORMAT_R8_UNORM : DXGI_FORMAT_R8G8B8A8_UNORM;
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, width, height, UINT16(layers),
                                 UINT16(mips ? 0 : 1), format, {1, 0}};
        create(dstImage, d, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COPY_DEST);
        d = dstImage->GetDesc();
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT fp[48] = {};
        if (!data || d.MipLevels * layers > 48)
            fail("texture array", E_INVALIDARG);
        UINT64 bytes;
        dev->GetCopyableFootprints(&d, 0, d.MipLevels * layers, 0, fp, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = map(tmp.p);
        for (UINT layer = 0; layer < layers; layer++) {
            BYTE *pixels = data + size_t(layer) * width * height * channels;
            UINT x = width, y = height;
            for (UINT i = 0; i < d.MipLevels; i++) {
                UINT id = layer * d.MipLevels + i;
                for (UINT j = 0; j < y; j++)
                    memcpy(base + fp[id].Offset + j * fp[id].Footprint.RowPitch, pixels + j * x * channels, x * channels);
                D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
                src.pResource = tmp.p;
                src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
                src.PlacedFootprint = fp[id];
                dst.pResource = dstImage.p;
                dst.SubresourceIndex = id;
                cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
                if (i + 1 == d.MipLevels)
                    break;
                UINT nx = x > 1 ? x / 2 : 1, ny = y > 1 ? y / 2 : 1;
                for (UINT v = 0; v < ny; v++)
                    for (UINT u = 0; u < nx; u++)
                        for (UINT c = 0; c < channels; c++) {
                            BYTE *a = pixels + channels * (2 * v * x + 2 * u) + c;
                            BYTE *b = y > 1 ? a + channels * x : a;
                            UINT step = x > 1 ? channels : 0;
                            pixels[channels * (v * nx + u) + c] = (a[0] + a[step] + b[0] + b[step] + 2) / 4;
                        }
                x = nx;
                y = ny;
            }
        }
        tmp->Unmap(0, nullptr);
        transition(dstImage.p, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        submitAndWait();
        dev->CreateShaderResourceView(dstImage.p, nullptr, slot(srv.p, binding));
    }
    void textures(const AquaPng &png) {
        texture(png, pigment, gpu::view::pigment);
        resizeSun(sunSize);
    }
    // This depth map follows the light, not the window. The DSV and SRV
    // share a resource and must be replaced together between submissions.
    void resizeSun(UINT side) {
        if (shadow.p && sunSize == side)
            return;
        requireIdle();
        sunSize = side;
        sunImage(shadow, sunSize, sunSize, gpu::dsv::shadow, gpu::view::shadow);
    }
    void sunImage(Ref<Resource> &map, UINT width, UINT height, UINT attachment, UINT view) {
        image(map, width, height, DXGI_FORMAT_R32_TYPELESS, 1,
              D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        D3D12_DEPTH_STENCIL_VIEW_DESC dd = {};
        dd.Format = depth;
        dd.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2D;
        dev->CreateDepthStencilView(map.p, &dd, slot(dsv.p, attachment));
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.Format = DXGI_FORMAT_R32_FLOAT;
        sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        sd.Texture2D.MipLevels = 1;
        dev->CreateShaderResourceView(map.p, &sd, slot(srv.p, view));
    }
    static_assert(UINT(gpu::draw::Model) == UINT(gpu::specimen::Model));
    Ref<PSO> graphics[PassCount], scene4[PassCount];
    DrawTarget activeTarget = TargetCount;
    template <size_t N>
    void makeDraws(const char *source, const DrawProgram (&programs)[N], bool diagnostics = false,
                   const char *four = nullptr) {
        CompiledStage vertices[PassCount], pixels[PassCount], pixels4[PassCount];
        for (auto program : programs) {
            if (program.diagnostic && !diagnostics)
                continue;
            const auto id = program.pass;
            if (graphics[id].p)
                fail("duplicate draw program", E_INVALIDARG);
            auto d = graphicsDesc(id, samples, mirrorSamples);
            d.pRootSignature = root.p;
            d.VS = shaderCode(vertices, source, program.vertex, "vs_5_0");
            d.PS = shaderCode(pixels, source, program.pixel, "ps_5_0");
            CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(graphics[id].put())));
            if (four && attachments[drawRules[id].target].samples == SceneSamples) {
                // Only coverage and cached road lookup depend on SCENE_SAMPLES.
                // Reuse all other compiled code, but give each pass a 4x PSO.
                d.SampleDesc.Count = 4;
                if (id == PassLeafWorld || id == PassLitRoad)
                    d.PS = shaderCode(pixels4, four, program.pixel, "ps_5_0");
                CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(scene4[id].put())));
            }
        }
    }
    // The offline audit enables the diagnostic views as well.
    void checkDraws(bool specimen) {
        for (const auto &rule : drawRules) {
            const bool exhibit = rule.pass >= PassBackdrop && rule.pass <= PassFilm;
            if ((graphics[rule.pass].p != nullptr) != (exhibit == specimen))
                fail("missing or unexpected draw program", E_INVALIDARG);
        }
    }
    void endTarget() {
        cmd->OMSetRenderTargets(0, nullptr, FALSE, nullptr);
        activeTarget = TargetCount;
    }
    void beginTarget(DrawPass first, bool clearColor = false) {
        activeTarget = drawRules[first].target;
        const auto a = attachments[activeTarget];
        D3D12_CPU_DESCRIPTOR_HANDLE rt = {}, zView = {};
        if (a.color != NoColor)
            rt = slot(rtv.p, colorSlot(activeTarget));
        if (a.z != NoDepth) {
            const UINT index = first == PassWideSun ? gpu::dsv::wideSun :
                               activeTarget == TargetShadow ? gpu::dsv::shadow :
                               activeTarget == TargetMirror ? gpu::dsv::mirror : gpu::dsv::world;
            zView = slot(dsv.p, index);
        }
        cmd->OMSetRenderTargets(a.color != NoColor, a.color != NoColor ? &rt : nullptr, FALSE,
                                a.z != NoDepth ? &zView : nullptr);
        if (a.z != NoDepth)
            cmd->ClearDepthStencilView(zView, D3D12_CLEAR_FLAG_DEPTH, drawClearDepth(activeTarget), 0, 0, nullptr);
        if (clearColor) {
            const float zero[4] = {};
            cmd->ClearRenderTargetView(rt, zero, 0, nullptr);
        }
    }
    void useDraw(DrawPass pass) {
        if (drawRules[pass].target != activeTarget || !graphics[pass].p)
            fail("draw target mismatch", E_INVALIDARG);
        if (tracingWater && (pass == PassWater || pass == PassWaterLens)) {
            cmd->SetPipelineState(pass == PassWater ? wetScreen.p : wetLens.p);
            return;
        }
        cmd->SetPipelineState(samples == 4 && scene4[pass].p ? scene4[pass].p : graphics[pass].p);
    }
    void computePipeline(const char *source, ID3D12RootSignature *layout, Ref<PSO> &result, const char *entry) {
        Ref<ID3DBlob> cs;
        compile(source, entry, "cs_5_0", cs);
        D3D12_COMPUTE_PIPELINE_STATE_DESC d = {};
        d.pRootSignature = layout;
        d.CS = {cs->GetBufferPointer(), cs->GetBufferSize()};
        CHECK(dev->CreateComputePipelineState(&d, IID_PPV_ARGS(result.put())));
    }
    void bind(UINT parameter, UINT index) {
        auto desc = srv->GetDesc();
        if (index >= desc.NumDescriptors)
            fail("descriptor table index", E_INVALIDARG);
        auto gpu = srv->GetGPUDescriptorHandleForHeapStart();
        gpu.ptr += index * dev->GetDescriptorHandleIncrementSize(desc.Type);
        cmd->SetComputeRootDescriptorTable(parameter, gpu);
    }
    void signature(bool street = false) {
        D3D12_ROOT_PARAMETER draw[gpu::draw::count] = {}, specimen[gpu::specimen::count] = {};
        gpu::draw::setup(draw);
        gpu::specimen::setup(specimen);
        D3D12_STATIC_SAMPLER_DESC samplers[8] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = i ? D3D12_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT : D3D12_FILTER_ANISOTROPIC;
            s.AddressU = s.AddressV = s.AddressW =
                i ? D3D12_TEXTURE_ADDRESS_MODE_CLAMP : D3D12_TEXTURE_ADDRESS_MODE_MIRROR;
            s.MaxAnisotropy = 4;
            s.ComparisonFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = i ? gpu::reg::pcf : gpu::reg::skin;
            s.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        }
        samplers[2] = samplers[0];
        samplers[2].ShaderRegister = gpu::reg::groundTile;
        samplers[2].AddressU = samplers[2].AddressV = D3D12_TEXTURE_ADDRESS_MODE_WRAP;
        samplers[3] = samplers[0];
        samplers[3].ShaderRegister = gpu::reg::edgeSampler;
        samplers[3].AddressU = samplers[3].AddressV = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        samplers[4] = samplers[3];
        samplers[4].ShaderRegister = gpu::reg::waterSampler;
        samplers[4].Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
        samplers[4].ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        samplers[5] = samplers[4];
        samplers[5].ShaderRegister = gpu::reg::volumeSampler;
        samplers[5].AddressU = samplers[5].AddressV = samplers[5].AddressW = D3D12_TEXTURE_ADDRESS_MODE_WRAP;
        samplers[6] = samplers[4];
        samplers[6].ShaderRegister = gpu::reg::nearestLens;
        samplers[6].Filter = D3D12_FILTER_MIN_MAG_MIP_POINT;
        samplers[7] = samplers[4];
        samplers[7].ShaderRegister = gpu::reg::darkBorder;
        samplers[7].AddressU = samplers[7].AddressV = samplers[7].AddressW = D3D12_TEXTURE_ADDRESS_MODE_BORDER;
        samplers[7].BorderColor = D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK;
        D3D12_ROOT_SIGNATURE_DESC desc = {street ? UINT(gpu::draw::count) : UINT(gpu::specimen::count),
                                          street ? draw : specimen, street ? 8u : 4u, samplers,
                                          D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT};
        D3D12_ROOT_PARAMETER extra[gpu::reflection::count] = {};
        if (reflected) {
            gpu::reflection::setup(extra);
            desc.NumParameters = gpu::reflection::count;
            desc.pParameters = extra;
        }
        Ref<ID3DBlob> blob;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, blob.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(),
                                       IID_PPV_ARGS(root.put())));
    }
    void requireIdle() const {
        if (submitted != serial || frameFence > serial || targets.copyFence > serial)
            fail("unfinished frame", E_UNEXPECTED);
    }
    // A sample-count change does not resize the swap chain or the resolved frame.
    void sceneTargets(DXGI_FORMAT sceneFormat) {
        requireIdle();
        const bool post = sceneFormat != screen;
        image(targets.color, w, h, sceneFormat, samples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
              D3D12_RESOURCE_STATE_RENDER_TARGET);
        dev->CreateRenderTargetView(targets.color.p, nullptr, slot(rtv.p, colorSlot(post ? TargetStreet : TargetSpecimen)));
        image(targets.z, w, h, post ? DXGI_FORMAT_R32_TYPELESS : depth, samples, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
              D3D12_RESOURCE_STATE_DEPTH_WRITE);
        D3D12_DEPTH_STENCIL_VIEW_DESC dd = {};
        dd.Format = depth;
        dd.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2DMS;
        dev->CreateDepthStencilView(targets.z.p, &dd, slot(dsv.p, gpu::dsv::world));
    }
    void resize(UINT width, UINT height, HWND window = nullptr, DXGI_FORMAT sceneFormat = screen,
                UINT internalHeight = 0) {
        if (internalHeight && (window || sceneFormat == screen || width != 3840 || height != 2160 ||
                               (internalHeight != 3240 && internalHeight != 4320)))
            fail("supersample target", E_INVALIDARG);
        UINT sceneWidth = internalHeight ? internalHeight * 16 / 9 : width;
        UINT sceneHeight = internalHeight ? internalHeight : height;
        if (w == sceneWidth && h == sceneHeight && outputW == width && outputH == height)
            return;
        requireIdle();
        targets = {};
        w = sceneWidth;
        h = sceneHeight;
        outputW = width;
        outputH = height;
        bool post = sceneFormat != screen;
        sceneTargets(sceneFormat);
        if (!window) {
            targets.resultState = post ? D3D12_RESOURCE_STATE_RENDER_TARGET : D3D12_RESOURCE_STATE_RESOLVE_DEST;
            image(targets.result, outputW, outputH, screen, 1, post ? D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                                                 : D3D12_RESOURCE_FLAG_NONE, targets.resultState);
        } else if (chain.p) {
            CHECK(chain->ResizeBuffers(2, w, h, screen, 0));
        } else {
            DXGI_SWAP_CHAIN_DESC1 d = {};
            d.Width = w;
            d.Height = h;
            d.Format = screen;
            d.SampleDesc.Count = 1;
            d.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
            d.BufferCount = 2;
            d.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
            Ref<IDXGISwapChain1> base;
            CHECK(factory->CreateSwapChainForHwnd(queue.p, window, &d, nullptr, nullptr, base.put()));
            CHECK(base->QueryInterface(IID_PPV_ARGS(chain.put())));
            CHECK(factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER));
        }
    }
    UINT stride() const { return (outputW * 4 + 255) & ~255u; }
    void viewport(UINT x, UINT y) {
        D3D12_VIEWPORT vp = {0, 0, (float)x, (float)y, 0, 1};
        D3D12_RECT sc = {0, 0, (LONG)x, (LONG)y};
        cmd->RSSetViewports(1, &vp);
        cmd->RSSetScissorRects(1, &sc);
    }
    FrameFlow flow = {};
    bool traceFlow = traceFrames();
    UINT timingGroup = 0;
    void startTiming() {
        if (frameFence > serial) fail("recording in use", E_UNEXPECTED);
        frameFence = submitted + 1;
        flow = {};
        timingGroup = 0;
        cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0);
    }
    void recordStep(FrameStep step) {
        noteStep(&flow, step);
        if (timeCount <= 2)
            return;
        const UINT group = frameAccess[step].group;
        if (group < timingGroup)
            fail("timestamp order", E_INVALIDARG);
        // An empty group (e.g. no road bake) still has a column.
        while (timingGroup < group)
            cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, ++timingGroup);
    }
    void begin(const AquaModelDraw &draw) {
        memcpy(map(model.p), &draw, sizeof(draw));
        model->Unmap(0, nullptr);
        bindScene();
    }
    void bindScene() {
        cmd->SetGraphicsRootSignature(root.p);
        cmd->SetGraphicsRootConstantBufferView(gpu::draw::Model, model->GetGPUVirtualAddress());
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        D3D12_VERTEX_BUFFER_VIEW vb = {vertex->GetGPUVirtualAddress(), (UINT)vertex->GetDesc().Width,
                                       sizeof(AquaVertex)};
        D3D12_INDEX_BUFFER_VIEW ib = {index->GetGPUVirtualAddress(), end * 4, DXGI_FORMAT_R32_UINT};
        cmd->IASetVertexBuffers(0, 1, &vb);
        cmd->IASetIndexBuffer(&ib);
    }
    void finish(Resource *dst) {
        transition(targets.color.p, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_SOURCE);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RESOLVE_DEST);
        cmd->ResolveSubresource(dst, 0, targets.color.p, 0, screen);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_PRESENT);
        transition(targets.color.p, D3D12_RESOURCE_STATE_RESOLVE_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
        endTiming();
    }
    void endTiming() {
        if (!finishFlow(&flow, traceFlow) || (timeCount > 2 && timingGroup + 2 != timeCount))
            fail("frame dependencies", E_INVALIDARG);
        cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, timeCount - 1);
        cmd->ResolveQueryData(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0, queryCount, clockData.p, 0);
    }
    void display(Resource *dst, DrawPass pass) {
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET);
        auto view = slot(rtv.p, colorSlot(TargetScreen));
        dev->CreateRenderTargetView(dst, nullptr, view);
        beginTarget(pass);
        useDraw(pass);
        cmd->DrawInstanced(3, 1, 0, 0);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT);
    }
    void save(const char *file) {
        if (!targets.copyFence || targets.copyFence != serial)
            fail("no completed capture", E_UNEXPECTED);
        images.save(file, outputW, outputH, stride(), map(targets.staging.p, true));
        targets.staging->Unmap(0, nullptr);
    }
    void copy() {
        if (!targets.result.p || targets.copyFence > serial)
            fail("invalid capture", E_UNEXPECTED);
        if (!targets.staging.p)
            buffer(targets.staging, UINT64(outputH) * stride(), D3D12_HEAP_TYPE_READBACK);
        targets.copyFence = submitted + 1;
        transition(targets.result.p, targets.resultState, D3D12_RESOURCE_STATE_COPY_SOURCE);
        D3D12_TEXTURE_COPY_LOCATION dst = {}, src = {};
        dst.pResource = targets.staging.p;
        dst.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.PlacedFootprint.Footprint = {screen, outputW, outputH, 1, stride()};
        src.pResource = targets.result.p;
        cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        transition(targets.result.p, D3D12_RESOURCE_STATE_COPY_SOURCE, targets.resultState);
    }
    double gpuMS(UINT64 *ticks = nullptr) {
        if (!frameFence || frameFence > serial)
            fail("no completed timestamps", E_UNEXPECTED);
        auto ptr = (UINT64 *)map(clockData.p, true);
        if (ticks) {
            ticks[0] = ptr[0];
            ticks[1] = ptr[timeCount - 1];
        }
        double ms = 1000. * (ptr[timeCount - 1] - ptr[0]) / hz;
        if (timeCount > 2) {
            printf("passes");
            for (UINT i = 1; i < timeCount; ++i)
                printf(",%.6f", 1000. * (ptr[i] - ptr[i - 1]) / hz);
            putchar('\n');
        }
        if (profileMembranes)
            printf("membrane,%.6f\n", 1000. * (ptr[TimePrepare + 1] - ptr[timeCount]) / hz);
        if (profileCull)
            printf("indirect,%.6f\n", 1000. * (ptr[queryCount-1] - ptr[queryCount-2]) / hz);
        clockData->Unmap(0, nullptr);
        return ms;
    }
};
