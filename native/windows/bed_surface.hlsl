// @TRACE_VIEWS
uint3 bedTriangle(uint base,uint primitive) {
    uint i=3*(base+primitive);
    return uint3(faces[i],faces[i+1],faces[i+2]);
}
Surface bedVertex(uint i,bool animal) {
    if(animal)return deform(mesh[i]);
    return street(mesh[i]);
}
Surface bedSurface(uint3 tri,float2 bary,float3 position,bool animal) {
    Surface a=bedVertex(tri.x,animal), b=bedVertex(tri.y,animal), c=bedVertex(tri.z,animal);
    float3 w=float3(1.-bary.x-bary.y,bary);
    Surface v=a;
    v.world=position;
    v.normal=w.x*a.normal+w.y*b.normal+w.z*c.normal;
    v.uv=w.x*a.uv+w.y*b.uv+w.z*c.uv;
    v.local=w.x*a.local+w.y*b.local+w.z*c.local;
    v.trunkAxis=w.x*a.trunkAxis+w.y*b.trunkAxis+w.z*c.trunkAxis;
    v.tint=w.x*a.tint+w.y*b.tint+w.z*c.tint;
    v.restNormalId=w.x*a.restNormalId+w.y*b.restNormalId+w.z*c.restNormalId;
    v.compression=w.x*a.compression+w.y*b.compression+w.z*c.compression;
    return v;
}
