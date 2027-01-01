#pragma once
namespace shore {
// Read after the ordinary screenshot and outside its timing interval.
// R = residual in quarter pixels, G = depth in 2 mm, B = hit class.
inline void RayScene::saveShift(Renderer &r, const char *path) {
    if (!staging.p) r.buffer(staging,UINT64(pixels)*4,D3D12_HEAP_TYPE_READBACK);
    D3D12_TEXTURE_COPY_LOCATION dst = {}, src = {};
    dst.pResource = staging.p;
    dst.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
    dst.PlacedFootprint.Footprint = {screen,width,height,1,width*4};
    src.pResource = shift.p;
    r.transition(shift.p,D3D12_RESOURCE_STATE_RENDER_TARGET,D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyTextureRegion(&dst,0,0,0,&src,nullptr);
    r.transition(shift.p,D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_RENDER_TARGET);
    r.submitAndWait();
    auto data = (const BYTE *)r.map(staging.p,true);
    UINT *image = (UINT *)malloc(pixels*4);
    if (!image) fail("refraction map",E_OUTOFMEMORY);
    UINT hist[2][256] = {},miss = 0;
    for (UINT i=0;i<pixels;++i) {
        UINT kind=data[i*4],offset=data[i*4+2];
        if (kind>3) fail("refraction class",E_FAIL);
        if (kind>=2) hist[kind-2][offset]++;
        if (kind==1) ++miss;
        // Dark navy outside the water. Smooth cyan to amber ramp in stops.
        float u=fminf(1,log2f(1+offset*.25f)/5);
        float a=fminf(1,2*u), b=fmaxf(0,2*u-1);
        UINT rgb=(UINT(12+36*a+207*b)<<16) | (UINT(27+175*a-78*b)<<8) | UINT(45+167*a-162*b);
        image[i]=0xff000000|(kind==0 ? 0x080d15 : kind==1 ? 0xe642a0 : rgb);
    }
    printf("shift,%u,%u",tick-1,miss);
    for (auto &bins:hist) for (auto n:bins) printf(",%u",n);
    putchar('\n');
    char file[4096];
    int len=snprintf(file,sizeof(file),"%s.object.png",path);
    if (len<0 || len>=int(sizeof(file))) fail("refraction path",E_INVALIDARG);
    r.images.save(file,width,height,width*4,(BYTE *)image);
    free(image);
    staging->Unmap(0,nullptr);
}

inline void RayScene::save(Renderer &r, const char *path) {
    r.transition(hits.p,write,D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->CopyResource(staging.p,hits.p);
    r.transition(hits.p,D3D12_RESOURCE_STATE_COPY_SOURCE,write);
    r.submitAndWait();
    struct Hit { float metres; UINT packed; };
    const Hit *data = (const Hit *)r.map(staging.p,true);
    UINT *image = (UINT *)malloc(pixels*4);
    if (!image) fail("ray image", E_OUTOFMEMORY);
    auto saveImage = [&](const char *suffix) {
        char file[4096];
        int len = snprintf(file,sizeof(file),"%s.%s.png",path,suffix);
        if (len<0 || len>=int(sizeof(file))) fail("ray image path", E_INVALIDARG);
        r.images.save(file,width,height,width*4,(BYTE *)image);
    };
    constexpr UINT night = 0x101727;
    // Indexed by the material IDs in src/scene/material.rs. Give eyes and appendages
    // their own colours so a detached part is visible even at low magnification.
    constexpr UINT color[] = {
        0x62768d,0xf1deae,0x966651,0x87e599,0xffac42,0x54264f,0xc788fd,0xf77743,
        0x9565d9,0xe2a044,0x957f71,0x659fec,0x94bdcd,0xff606f,0xffede0,0xbedce8,
        0xa7aade,0xc0b4a0,0x887981,0xbda273,0x49896e,0xcc8750,0xbad86c,0x578cac,
        0x91b2c6,0xffaaa6,0x3b6c62,0x65c39c,0x6d8d65,0x4e5566,0xfb7352,0xfd9a56,
        0xffbe52,0xe35854,0xf65362,0xf77e71,0x9b364c,0x49e9f9};
    UINT counts[sizeof(color)/sizeof(UINT)+1] = {};
    UINT nearest = 0;
    for (UINT i=0;i<pixels;++i) {
        UINT id=data[i].packed>>24;
        float t=data[i].metres;
        if (id>=sizeof(counts)/sizeof(UINT) || (id && !(t>0 && t<1000)))
            fail("invalid ray hit",E_FAIL);
        counts[id]++;
        if (id && (!nearest || t<data[nearest-1].metres)) nearest=i+1;
        image[i]=0xff000000|(id ? color[id-1] : night);
    }
    if (!nearest) fail("no ray intersections",E_FAIL);
    auto center = data[height/2*width+width/2];
    printf("coverage,%u,%.6f,%u,%.6f",tick-1,data[nearest-1].metres,center.packed>>24,center.metres);
    for (UINT c:counts) printf(",%u",c);
    putchar('\n');
    saveImage("object");
    for (UINT i=0;i<pixels;++i)
        image[i]=0xff000000|(data[i].packed ? data[i].packed : night);
    saveImage("normal");
    // Fixed logarithmic scale so the same hue means the same metres across scenes.
    constexpr UINT stops[][3]={{255,247,196},{249,135,80},{195,64,105},{92,68,147},
                               {49,130,172},{48,189,172},{153,214,152}};
    for (UINT i=0;i<pixels;++i) {
        UINT rgb=night;
        if (data[i].packed) {
            float k=fminf(5.9999f,fmaxf(0.f,log2f(data[i].metres*8.f)*.5f));
            UINT j=UINT(k);
            rgb=0;
            for (UINT c=0;c<3;++c)
                rgb=rgb*256+UINT(stops[j][c]*(1-(k-j))+stops[j+1][c]*(k-j)+.5f);
        }
        image[i]=0xff000000|rgb;
    }
    saveImage("range");
    // Store a 1:8 probe grid, not an approximation from the display colours.
    char file[4096];
    int len = snprintf(file,sizeof(file),"%s.probes",path);
    if (len<0 || len>=int(sizeof(file))) fail("ray probe path", E_INVALIDARG);
    FILE *out = fopen(file,"wb");
    if (!out) fail("ray probe output", E_FAIL);
    for (UINT y=0;y<height;y+=8) {
        UINT row[width/8];
        for (UINT x=0;x<width;x+=8) {
            auto v=data[y*width+x];
            row[x/8]=(v.packed & 0xff000000) | UINT(v.metres*10000+.5f);
        }
        if (fwrite(row,1,sizeof(row),out)!=sizeof(row)) fail("ray probes", E_FAIL);
    }
    if (fclose(out)) fail("ray probe close", E_FAIL);
    if (center.packed) {
        for (UINT i=0;i<pixels;++i) {
            float t=fminf(1.f,fmaxf(0.f,.5f+3.125f*(data[i].metres-center.metres)));
            // Ivory through vermilion to deep blue, +/- 16 cm about the centre ray.
            float a=fminf(1.f,t*2), b=fmaxf(0.f,t*2-1);
            UINT red=UINT(255-22*a-211*b), green=UINT(247-153*a-58*b), blue=UINT(196-103*a-16*b);
            image[i]=0xff000000|(data[i].packed ? (red<<16)|(green<<8)|blue : night);
        }
        saveImage("local");
    }
    staging->Unmap(0,nullptr);
    free(image);
}
} // namespace shore
