kernel void makeCloudNoise(texture3d<half,access::write> out [[texture(0)]],
                           uint3 id [[thread_position_in_grid]]){
    float3 p=(float3(id)+.5)/float(out.get_width());
    out.write(half4(float4(cloudNoise(p),0.,1.)),id);
}

kernel void makeDome(texture3d<half> field [[texture(0)]],
                     texture2d<half,access::write> out [[texture(1)]],
                     constant float4& lightTime [[buffer(0)]],
                     constant uint& firstRow [[buffer(1)]],
                     uint2 id [[thread_position_in_grid]]){
    id.y+=firstRow;
    float2 uv=(float2(id)+.5)*(2./float(out.get_width()))-1.;
    float r2=dot(uv,uv);
    if(r2>1.01)return;
    out.write(half4(domeRadiance(id,uv,r2,lightTime,field)),id);
}
