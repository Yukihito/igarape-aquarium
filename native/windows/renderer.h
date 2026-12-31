// One direct queue. One frame in flight also keeps replay timings independent
// of swap-chain latency and lets us reuse the same constant buffer safely.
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
    const UINT samples;
    UINT mirrorSamples = 0;
    explicit Renderer(UINT count) : samples(count) {}
    Ref<Resource> vertex, index, model, pigment, shadow, color, z, staging, result, clockData;
    Ref<IDXGISwapChain3> chain;
    UINT w = 0, h = 0, end = 0;
    UINT64 serial = 0, hz = 0;
    HANDLE done = nullptr;
    char name[512] = {};
    ~Renderer() {
        if (done)
            CloseHandle(done);
    }
    UINT timeCount = 2;
    void start(UINT descriptors = 2, UINT checkpoints = 0) {
        timeCount = 2 + checkpoints;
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
        CHECK(dev->CreateCommandAllocator(q.Type, IID_PPV_ARGS(alloc.put())));
        CHECK(dev->CreateCommandList(0, q.Type, alloc.p, nullptr, IID_PPV_ARGS(cmd.put())));
        CHECK(dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.put())));
        done = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        if (!done)
            fail("CreateEvent", HRESULT_FROM_WIN32(GetLastError()));
        D3D12_QUERY_HEAP_DESC t = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, timeCount, 0};
        CHECK(dev->CreateQueryHeap(&t, IID_PPV_ARGS(timers.put())));
        buffer(clockData, sizeof(UINT64) * timeCount, D3D12_HEAP_TYPE_READBACK);
        buffer(model, (sizeof(AquaModelDraw) + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
        heap(rtv, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 9);
        heap(dsv, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 3);
        heap(srv, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, descriptors);
    }
    void submit() {
        CHECK(cmd->Close());
        ID3D12CommandList *list[] = {cmd.p};
        queue->ExecuteCommandLists(1, list);
        CHECK(queue->Signal(fence.p, ++serial));
        CHECK(fence->SetEventOnCompletion(serial, done));
        if (WaitForSingleObject(done, 15000) != WAIT_OBJECT_0)
            fail("GPU timeout", E_FAIL);
        CHECK(dev->GetDeviceRemovedReason());
        CHECK(alloc->Reset());
        CHECK(cmd->Reset(alloc.p, nullptr));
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
        handle.ptr += i * dev->GetDescriptorHandleIncrementSize(obj->GetDesc().Type);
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
        submit();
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
        rgba(pixels, x, y, 1, dstImage, binding);
        free(pixels);
    }
    // Generate mips in the owned scratch copy, restarting for each array slice.
    void rgba(BYTE *data, UINT width, UINT height, UINT layers, Ref<Resource> &dstImage, UINT binding,
              bool mips = true) {
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE2D, 0, width, height, UINT16(layers),
                                 UINT16(mips ? 0 : 1), DXGI_FORMAT_R8G8B8A8_UNORM, {1, 0}};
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
            BYTE *pixels = data + size_t(layer) * width * height * 4;
            UINT x = width, y = height;
            for (UINT i = 0; i < d.MipLevels; i++) {
                UINT id = layer * d.MipLevels + i;
                for (UINT j = 0; j < y; j++)
                    memcpy(base + fp[id].Offset + j * fp[id].Footprint.RowPitch, pixels + j * x * 4, x * 4);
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
                        for (UINT c = 0; c < 4; c++) {
                            BYTE *a = pixels + 4 * (2 * v * x + 2 * u) + c;
                            BYTE *b = y > 1 ? a + 4 * x : a;
                            UINT step = x > 1 ? 4 : 0;
                            pixels[4 * (v * nx + u) + c] = (a[0] + a[step] + b[0] + b[step] + 2) / 4;
                        }
                x = nx;
                y = ny;
            }
        }
        tmp->Unmap(0, nullptr);
        transition(dstImage.p, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        submit();
        dev->CreateShaderResourceView(dstImage.p, nullptr, slot(srv.p, binding));
    }
    void textures(const AquaPng &png) {
        texture(png, pigment, 0);
        image(shadow, shadowSize, shadowSize, DXGI_FORMAT_R32_TYPELESS, 1,
              D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        D3D12_DEPTH_STENCIL_VIEW_DESC dd = {};
        dd.Format = depth;
        dd.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2D;
        dev->CreateDepthStencilView(shadow.p, &dd, slot(dsv.p));
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.Format = DXGI_FORMAT_R32_FLOAT;
        sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        sd.Texture2D.MipLevels = 1;
        dev->CreateShaderResourceView(shadow.p, &sd, slot(srv.p, 1));
    }
    void signature(UINT textures = 2, bool street = false) {
        // The four bed textures follow the street. t31..36 are compute-only.
        D3D12_DESCRIPTOR_RANGE ranges[] = {
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, textures, 0, 0, 0},
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 4, 37, 0, textures},
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 3, 42, 0, textures + 4}};
        D3D12_ROOT_PARAMETER params[7] = {};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[1].ShaderVisibility = street ? D3D12_SHADER_VISIBILITY_ALL : D3D12_SHADER_VISIBILITY_PIXEL;
        params[2].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        params[2].Descriptor.ShaderRegister = 2;
        params[3].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        params[3].Descriptor.ShaderRegister = 3;
        params[4].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
        params[4].Descriptor.ShaderRegister = 41;
        params[4].ShaderVisibility = D3D12_SHADER_VISIBILITY_VERTEX;
        params[5].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        params[5].Constants = {4, 0, 4};
        params[6].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
        params[6].Descriptor.ShaderRegister = 45;
        params[6].ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        params[1].DescriptorTable = {street ? 3u : 1u, ranges};
        D3D12_STATIC_SAMPLER_DESC samplers[8] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = i ? D3D12_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT : D3D12_FILTER_ANISOTROPIC;
            s.AddressU = s.AddressV = s.AddressW =
                i ? D3D12_TEXTURE_ADDRESS_MODE_CLAMP : D3D12_TEXTURE_ADDRESS_MODE_MIRROR;
            s.MaxAnisotropy = 4;
            s.ComparisonFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = i;
            s.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        }
        samplers[2] = samplers[0];
        samplers[2].ShaderRegister = 2;
        samplers[2].AddressU = samplers[2].AddressV = D3D12_TEXTURE_ADDRESS_MODE_WRAP;
        samplers[3] = samplers[0];
        samplers[3].ShaderRegister = 3;
        samplers[3].AddressU = samplers[3].AddressV = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        samplers[4] = samplers[3];
        samplers[4].ShaderRegister = 5;
        samplers[4].Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
        samplers[4].ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        samplers[5] = samplers[4];
        samplers[5].ShaderRegister = 4;
        samplers[5].AddressU = samplers[5].AddressV = samplers[5].AddressW = D3D12_TEXTURE_ADDRESS_MODE_WRAP;
        samplers[6] = samplers[4];
        samplers[6].ShaderRegister = 6;
        samplers[6].Filter = D3D12_FILTER_MIN_MAG_MIP_POINT;
        samplers[7] = samplers[4];
        samplers[7].ShaderRegister = 7;
        samplers[7].AddressU = samplers[7].AddressV = samplers[7].AddressW = D3D12_TEXTURE_ADDRESS_MODE_BORDER;
        samplers[7].BorderColor = D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK;
        D3D12_ROOT_SIGNATURE_DESC desc = {street ? 7u : 2u, params, street ? 8u : 4u, samplers,
                                          D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT};
        Ref<ID3DBlob> blob;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, blob.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(),
                                       IID_PPV_ARGS(root.put())));
    }
    State resultState = D3D12_RESOURCE_STATE_RESOLVE_DEST;
    void resize(UINT width, UINT height, HWND window = nullptr, DXGI_FORMAT sceneFormat = screen) {
        if (w == width && h == height)
            return;
        w = width;
        h = height;
        bool post = sceneFormat != screen;
        image(color, w, h, sceneFormat, samples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
              D3D12_RESOURCE_STATE_RENDER_TARGET);
        dev->CreateRenderTargetView(color.p, nullptr, slot(rtv.p));
        image(z, w, h, post ? DXGI_FORMAT_R32_TYPELESS : depth, samples, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
              D3D12_RESOURCE_STATE_DEPTH_WRITE);
        D3D12_DEPTH_STENCIL_VIEW_DESC dd = {};
        dd.Format = depth;
        dd.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2DMS;
        dev->CreateDepthStencilView(z.p, &dd, slot(dsv.p, 1));
        if (!window) {
            resultState = post ? D3D12_RESOURCE_STATE_RENDER_TARGET : D3D12_RESOURCE_STATE_RESOLVE_DEST;
            image(result, w, h, screen, 1, post ? D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                                                 : D3D12_RESOURCE_FLAG_NONE, resultState);
            buffer(staging, UINT64(h) * stride(), D3D12_HEAP_TYPE_READBACK);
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
    UINT stride() const { return (w * 4 + 255) & ~255u; }
    void viewport(UINT x, UINT y) {
        D3D12_VIEWPORT vp = {0, 0, (float)x, (float)y, 0, 1};
        D3D12_RECT sc = {0, 0, (LONG)x, (LONG)y};
        cmd->RSSetViewports(1, &vp);
        cmd->RSSetScissorRects(1, &sc);
    }
    void startTiming() { cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0); }
    void begin(const AquaModelDraw &draw) {
        memcpy(map(model.p), &draw, sizeof(draw));
        model->Unmap(0, nullptr);
        cmd->SetGraphicsRootSignature(root.p);
        cmd->SetGraphicsRootConstantBufferView(0, model->GetGPUVirtualAddress());
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        D3D12_VERTEX_BUFFER_VIEW vb = {vertex->GetGPUVirtualAddress(), (UINT)vertex->GetDesc().Width,
                                       sizeof(AquaVertex)};
        D3D12_INDEX_BUFFER_VIEW ib = {index->GetGPUVirtualAddress(), end * 4, DXGI_FORMAT_R32_UINT};
        cmd->IASetVertexBuffers(0, 1, &vb);
        cmd->IASetIndexBuffer(&ib);
    }
    void finish(Resource *dst) {
        transition(color.p, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_SOURCE);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RESOLVE_DEST);
        cmd->ResolveSubresource(dst, 0, color.p, 0, screen);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_PRESENT);
        transition(color.p, D3D12_RESOURCE_STATE_RESOLVE_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
        endTiming();
    }
    // The default path, including Specimen, keeps only start and end.
    void checkpoint(UINT index) {
        if (timeCount > 2)
            cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, index);
    }
    void endTiming() {
        cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, timeCount - 1);
        cmd->ResolveQueryData(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0, timeCount, clockData.p, 0);
    }
    bool roadReused = false;
    void diagnostics(const char *) {}
    void save(const char *file) {
        images.save(file, w, h, stride(), map(staging.p, true));
        staging->Unmap(0, nullptr);
    }
    void copy() {
        transition(result.p, resultState, D3D12_RESOURCE_STATE_COPY_SOURCE);
        D3D12_TEXTURE_COPY_LOCATION dst = {}, src = {};
        dst.pResource = staging.p;
        dst.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.PlacedFootprint.Footprint = {screen, w, h, 1, stride()};
        src.pResource = result.p;
        cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        transition(result.p, D3D12_RESOURCE_STATE_COPY_SOURCE, resultState);
    }
    double gpuMS() {
        auto ptr = (UINT64 *)map(clockData.p, true);
        double ms = 1000. * (ptr[timeCount - 1] - ptr[0]) / hz;
        if (timeCount > 2) {
            printf("passes");
            for (UINT i = 1; i < timeCount; ++i)
                printf(",%.6f", 1000. * (ptr[i] - ptr[i - 1]) / hz);
            putchar('\n');
        }
        clockData->Unmap(0, nullptr);
        return ms;
    }
};
