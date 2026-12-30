// One direct queue. One frame in flight also keeps replay timings independent
// of swap-chain latency and lets us reuse the same constant buffer safely.
using Resource = ID3D12Resource;
using State = D3D12_RESOURCE_STATES;
using PSO = ID3D12PipelineState;
constexpr DXGI_FORMAT screen = DXGI_FORMAT_B8G8R8A8_UNORM, depth = DXGI_FORMAT_D32_FLOAT;
constexpr UINT shadowSize = 2048;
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
    Ref<PSO> sky, cast, solid, film;
    Ref<Resource> vertex, index, model, pigment, shadow, color, z, staging, result, clockData;
    Ref<IDXGISwapChain3> chain;
    UINT w = 0, h = 0, split = 0, end = 0;
    UINT64 serial = 0, hz = 0;
    HANDLE done = nullptr;
    char name[512] = {};
    ~Renderer() {
        if (done)
            CloseHandle(done);
    }
    void start() {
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
        D3D12_QUERY_HEAP_DESC t = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, 2, 0};
        CHECK(dev->CreateQueryHeap(&t, IID_PPV_ARGS(timers.put())));
        buffer(clockData, 16, D3D12_HEAP_TYPE_READBACK);
        buffer(model, (sizeof(AquaModelDraw) + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
        heap(rtv, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        heap(dsv, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 2);
        heap(srv, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2);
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
    void transition(Resource *obj, State a, State b) {
        D3D12_RESOURCE_BARRIER bar = {};
        bar.Transition = {obj, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, a, b};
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
    void textures(const AquaPng &png) {
        UINT x, y;
        BYTE *pixels;
        images.load(png, x, y, pixels);
        image(pigment, x, y, DXGI_FORMAT_R8G8B8A8_UNORM, 1, D3D12_RESOURCE_FLAG_NONE,
              D3D12_RESOURCE_STATE_COPY_DEST, 0);
        auto d = pigment->GetDesc();
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT fp[16] = {};
        UINT64 bytes;
        dev->GetCopyableFootprints(&d, 0, d.MipLevels, 0, fp, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = map(tmp.p);
        for (UINT i = 0; i < d.MipLevels; i++) {
            for (UINT j = 0; j < y; j++)
                memcpy(base + fp[i].Offset + j * fp[i].Footprint.RowPitch, pixels + j * x * 4, x * 4);
            D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
            src.pResource = tmp.p;
            src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
            src.PlacedFootprint = fp[i];
            dst.pResource = pigment.p;
            dst.SubresourceIndex = i;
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
        free(pixels);
        tmp->Unmap(0, nullptr);
        transition(pigment.p, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        submit();
        dev->CreateShaderResourceView(pigment.p, nullptr, slot(srv.p));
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
    void signature() {
        D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 2, 0, 0, 0};
        D3D12_ROOT_PARAMETER params[2] = {};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[1].ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
        params[1].DescriptorTable = {1, &range};
        D3D12_STATIC_SAMPLER_DESC samplers[2] = {};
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
        D3D12_ROOT_SIGNATURE_DESC desc = {2, params, 2, samplers,
                                          D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT};
        Ref<ID3DBlob> blob;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, blob.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(),
                                       IID_PPV_ARGS(root.put())));
    }
    void pipelines(const char *source) {
        signature();
#define FIELD(s, i, t, m)                                                                                    \
    {s, i, DXGI_FORMAT_##t, 0, offsetof(AquaVertex, m), D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, 0}
        D3D12_INPUT_ELEMENT_DESC layout[] = {
            FIELD("POSITION", 0, R32G32B32_FLOAT, position), FIELD("NORMAL", 0, R32G32B32_FLOAT, normal),
            FIELD("TEXCOORD", 0, R32G32_FLOAT, uv),          FIELD("TEXCOORD", 1, R32_FLOAT, material),
            FIELD("TEXCOORD", 2, R32_FLOAT, animal),         FIELD("COLOR", 0, R32G32B32_FLOAT, tint),
            FIELD("TEXCOORD", 3, R32_FLOAT, motion),         FIELD("TEXCOORD", 4, R32G32_FLOAT, jawGill)};
#undef FIELD
        Ref<ID3DBlob> vs, ps;
        D3D12_GRAPHICS_PIPELINE_STATE_DESC d = {};
        d.pRootSignature = root.p;
        d.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
        d.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        d.RasterizerState.DepthClipEnable = TRUE;
        d.SampleMask = UINT_MAX;
        d.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        d.DSVFormat = depth;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        auto &blend = d.BlendState.RenderTarget[0];
        blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        auto make = [&](Ref<PSO> &pipeline, const char *v, const char *p) {
            compile(source, v, "vs_5_0", vs);
            d.VS = {vs->GetBufferPointer(), vs->GetBufferSize()};
            if (p) {
                compile(source, p, "ps_5_0", ps);
                d.PS = {ps->GetBufferPointer(), ps->GetBufferSize()};
            } else
                d.PS = {};
            CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(pipeline.put())));
        };
        d.NumRenderTargets = 1;
        d.RTVFormats[0] = screen;
        d.SampleDesc.Count = 4;
        make(sky, "fullScreen", "specimenBackdrop");
        d.InputLayout = {layout, 8};
        d.DepthStencilState.DepthEnable = TRUE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        make(solid, "specimenVertex", "specimenFragment");
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        blend.BlendEnable = TRUE;
        blend.SrcBlend = D3D12_BLEND_SRC_ALPHA;
        blend.SrcBlendAlpha = D3D12_BLEND_ONE;
        blend.DestBlend = blend.DestBlendAlpha = D3D12_BLEND_INV_SRC_ALPHA;
        blend.BlendOp = blend.BlendOpAlpha = D3D12_BLEND_OP_ADD;
        CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(film.put())));
        blend.BlendEnable = FALSE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        d.NumRenderTargets = 0;
        d.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
        d.SampleDesc.Count = 1;
        make(cast, "specimenShadow", nullptr);
    }
    void resize(UINT width, UINT height, HWND window = nullptr) {
        if (w == width && h == height)
            return;
        w = width;
        h = height;
        image(color, w, h, screen, 4, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
              D3D12_RESOURCE_STATE_RENDER_TARGET);
        dev->CreateRenderTargetView(color.p, nullptr, slot(rtv.p));
        image(z, w, h, depth, 4, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        dev->CreateDepthStencilView(z.p, nullptr, slot(dsv.p, 1));
        if (!window) {
            image(result, w, h, screen, 1, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_RESOLVE_DEST);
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
    void render(const AquaModelDraw &draw, Resource *dst) {
        memcpy(map(model.p), &draw, sizeof(draw));
        model->Unmap(0, nullptr);
        cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0);
        cmd->SetGraphicsRootSignature(root.p);
        cmd->SetGraphicsRootConstantBufferView(0, model->GetGPUVirtualAddress());
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        D3D12_VERTEX_BUFFER_VIEW vb = {vertex->GetGPUVirtualAddress(), (UINT)vertex->GetDesc().Width,
                                       sizeof(AquaVertex)};
        D3D12_INDEX_BUFFER_VIEW ib = {index->GetGPUVirtualAddress(), end * 4, DXGI_FORMAT_R32_UINT};
        cmd->IASetVertexBuffers(0, 1, &vb);
        cmd->IASetIndexBuffer(&ib);
        auto light = slot(dsv.p), view = slot(dsv.p, 1), rt = slot(rtv.p);
        viewport(shadowSize, shadowSize);
        cmd->OMSetRenderTargets(0, nullptr, FALSE, &light);
        cmd->ClearDepthStencilView(light, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetPipelineState(cast.p);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        viewport(w, h);
        cmd->OMSetRenderTargets(1, &rt, FALSE, &view);
        cmd->ClearDepthStencilView(view, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetGraphicsRootDescriptorTable(1, srv->GetGPUDescriptorHandleForHeapStart());
        cmd->SetPipelineState(sky.p);
        cmd->DrawInstanced(3, 1, 0, 0);
        cmd->SetPipelineState(solid.p);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        cmd->SetPipelineState(film.p);
        cmd->DrawIndexedInstanced(end - split, 1, split, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        transition(color.p, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_RESOLVE_SOURCE);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RESOLVE_DEST);
        cmd->ResolveSubresource(dst, 0, color.p, 0, screen);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_PRESENT);
        transition(color.p, D3D12_RESOURCE_STATE_RESOLVE_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET);
        cmd->EndQuery(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 1);
        cmd->ResolveQueryData(timers.p, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, clockData.p, 0);
    }
    void copy() {
        transition(result.p, D3D12_RESOURCE_STATE_RESOLVE_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
        D3D12_TEXTURE_COPY_LOCATION dst = {}, src = {};
        dst.pResource = staging.p;
        dst.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.PlacedFootprint.Footprint = {screen, w, h, 1, stride()};
        src.pResource = result.p;
        cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        transition(result.p, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RESOLVE_DEST);
    }
    double gpuMS() {
        auto ptr = (UINT64 *)map(clockData.p, true);
        double ms = 1000. * (ptr[1] - ptr[0]) / hz;
        clockData->Unmap(0, nullptr);
        return ms;
    }
};
