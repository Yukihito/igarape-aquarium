#pragma once

// The probe shares the actual embedded HLSL and runs only in the offline check.
// Check sizes before dispatch. A bounded UAV also limits writes if the probe drifts.
enum class PacketResult { OK, Layout, Value };
static PacketResult verifyPackets(Renderer &r, const char *source, bool report) {
    Ref<ID3DBlob> shader, bytes;
    compile(source, "verifyPackets", "cs_5_0", shader);
    Ref<ID3D12ShaderReflection> reflection;
    CHECK(D3DReflect(shader->GetBufferPointer(), shader->GetBufferSize(), IID_PPV_ARGS(reflection.put())));
    struct Packet { const char *name; UINT slot, parameter, size; };
    constexpr Packet packets[] = {
        {"Model", gpu::reg::Model, gpu::probe::Model, sizeof(AquaModelDraw)},
        {"Contacts", gpu::reg::Contacts, gpu::probe::Contacts, sizeof(ContactFrame)},
        {"Bed", gpu::reg::Bed, gpu::probe::Bed, sizeof(BedFrame)}};
    constexpr UINT total = sizeof(AquaModelDraw) + sizeof(ContactFrame) + sizeof(BedFrame);
    D3D12_ROOT_PARAMETER params[gpu::probe::count] = {};
    gpu::probe::setup(params);
    for (UINT i = 0; i < 3; i++) {
        const auto &p = packets[i];
        D3D12_SHADER_BUFFER_DESC desc = {};
        D3D12_SHADER_INPUT_BIND_DESC binding = {};
        CHECK(reflection->GetResourceBindingDescByName(p.name, &binding));
        CHECK(reflection->GetConstantBufferByName(p.name)->GetDesc(&desc));
        if (desc.Size != p.size || binding.BindPoint != p.slot || binding.Type != D3D_SIT_CBUFFER) {
            if (report)
                fprintf(stderr, "%s expected b%u/%u bytes, got b%u/%u bytes\n", p.name, p.slot, p.size,
                        binding.BindPoint, desc.Size);
            return PacketResult::Layout;
        }
    }
    D3D12_ROOT_SIGNATURE_DESC desc = {gpu::probe::count, params};
    Ref<ID3D12RootSignature> root;
    CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
    CHECK(r.dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                     IID_PPV_ARGS(root.put())));
    D3D12_COMPUTE_PIPELINE_STATE_DESC pipe = {};
    pipe.pRootSignature = root.p;
    pipe.CS = {shader->GetBufferPointer(), shader->GetBufferSize()};
    Ref<PSO> state;
    CHECK(r.dev->CreateComputePipelineState(&pipe, IID_PPV_ARGS(state.put())));
    r.cmd->SetComputeRootSignature(root.p);
    r.cmd->SetPipelineState(state.p);
    Ref<Resource> input[3], output, readback;
    UINT next = 1;
    for (UINT i = 0; i < 3; i++) {
        r.buffer(input[i], (packets[i].size + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
        auto values = reinterpret_cast<float *>(Renderer::map(input[i].p));
        for (UINT j = 0; j < packets[i].size / sizeof(float); j++)
            values[j] = float(next++);
        input[i]->Unmap(0, nullptr);
        r.cmd->SetComputeRootConstantBufferView(packets[i].parameter, input[i]->GetGPUVirtualAddress());
    }
    r.buffer(readback, total, D3D12_HEAP_TYPE_READBACK);
    auto buffer = readback->GetDesc();
    buffer.Flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    r.create(output, buffer, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
    D3D12_UNORDERED_ACCESS_VIEW_DESC uav = {};
    uav.ViewDimension = D3D12_UAV_DIMENSION_BUFFER;
    uav.Buffer.StructureByteStride = sizeof(AquaFloat4);
    uav.Buffer.NumElements = total / sizeof(AquaFloat4);
    r.dev->CreateUnorderedAccessView(output.p, nullptr, &uav, r.slot(r.srv.p));
    r.cmd->SetDescriptorHeaps(1, &r.srv.p);
    r.cmd->SetComputeRootDescriptorTable(gpu::probe::readback, r.srv->GetGPUDescriptorHandleForHeapStart());
    r.cmd->Dispatch(1, 1, 1);
    r.transition(output.p, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
    r.cmd->CopyResource(readback.p, output.p);
    r.submitAndWait();
    auto actual = reinterpret_cast<const float *>(Renderer::map(readback.p, true));
    UINT index = 0;
    for (auto &p : packets) {
        for (UINT j = 0; j < p.size / sizeof(float); j++, index++) {
            if (actual[index] != float(index + 1)) {
                if (report)
                    fprintf(stderr, "%s byte %u expected %u, got %g\n", p.name, j * 4, index + 1, actual[index]);
                readback->Unmap(0, nullptr);
                return PacketResult::Value;
            }
        }
        if (report)
            printf("packet,%s,b%u,%u,OK\n", p.name, p.slot, p.size);
    }
    readback->Unmap(0, nullptr);
    return PacketResult::OK;
}
