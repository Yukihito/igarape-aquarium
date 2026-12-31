// A thin mat on long-submerged concrete. Measure from the still water
// plane, before refraction, so waves and the camera cannot move the growth.
float3 kerbMoss(float3 c,float3 p,float3 n,float joint,float pore,texture2d<float> humus,
                 float3 light,texture2d_array<half> micro){
    float2 st=p.zy+p.x*float2(.63,.82);
    float footprint=length(fwidth(st));
    float colonies=mix(fbm(11.*st),.5,smoothstep(.012,.055,footprint));
    float3 grain=stoneFace(p/.31,n,humus)-float3(.39,.32,.255);
    float detail=dot(grain,float3(.3,.6,.1));
    float flecks=noise(st*235.)-.5;
    float fine=1.-smoothstep(.001,.004,footprint);
    float patch=colonies+.64*detail+.18*fine*flecks+.14*joint-.5*pore;
    float submerged=1.-smoothstep(-.032,.0,p.y+.022*(.5-saturate(patch)));
    float cover=submerged*smoothstep(.37,.65,patch);
    float tips=saturate(.35+2.8*detail+.6*fine*flecks+.34*(colonies-.5));
    float3 moss=mix(float3(.40,.56,.23),float3(.85,1.01,.42),tips);
    float2 coord=st/.069;
    float2 dx=dfdx(coord),dy=dfdy(coord);
    if(micro.get_width()>1 && fine>0. && cover>0.){
        float4 leaf=float4(micro.sample(microSampler,coord,1,gradient2d(dx,dy)));
        float2 tangent=leaf.rg*2.-1.;
        float3 slope=float3(dot(tangent,float2(.63,.82)),tangent.yx);
        float3 normal=normalize(n+.84*(slope-n*dot(slope,n)));
        float edge=dot(normal-n,light);
        moss*=1.+fine*(.6*edge+.34*(leaf.a-.5)-.46*leaf.b);
    }
    return mix(c,c*moss,.78*cover);
}

// Soft chalking and faint runoff under the painted edges. Use metres on
// the wall so stains stay in place in both the direct and reflected view.
float agedPaint(float3 p,float3 n,float2 uv){
    float side=dot(p.xz,float2(n.z,-n.x));
    float patch=noise(float2(side*.56,p.y*.71));
    float run=noise(float2(side*5.8,p.y*.44));
    float face=1.-abs(n.y);
    float edge=1.-saturate(uv.y);
    float streak=face*smoothstep(.36,.93,run)*exp(-edge*4.);
    return (.945+.088*patch-.085*streak)*(1.-.27*saturate(-n.y));
}

// Broad leaves seen from below. Fade the vein relief as it falls below
// pixel size, including in the lower resolution water reflection.
float3 crownLeaf(Surface v,float3 n,float3 view,float3 light,float shadeAmount){
    float2 uv=v.uv;
    float x=abs(uv.x);
    float footprint=max(.001,length(fwidth(uv)));
    float scale=1.-smoothstep(.015,.105,footprint);
    float rib=1.-smoothstep(.002,.008+.45*footprint,x);
    float vein=uv.y-.51*x-.55*x*x+.015*sin(uv.y*14.+uv.x*4.);
    float veinDist=abs(fract(vein*6.+.5)-.5);
    float ribs=1.-smoothstep(.004,.033+footprint*2.,veinDist);
    float2 st=uv+v.tint.rg*25.;
    float mottling=noise(st*9.)-.5;
    float speckle=noise(st*45.)-.5;
    float relief=.044*cos(vein*37.7)+.081*speckle;
    float3 base=v.tint*(.82+.21*uv.y+.22*mottling+scale*relief);
    base+=scale*(rib*.081+ribs*.044)*float3(1.,.84,.36);
    float sun=abs(dot(n,light));
    float back=saturate(-dot(view,light));
    float3 diffuse=base*(.58+.29*sun+.09*n.y)+float3(.058,.068,.097);
    float3 through=base*float3(.45,.36,.12)*(.22+.78*sun)*(.48+.52*back);
    float sheen=pow(abs(dot(n,normalize(view+light))),24.);
    return diffuse*mix(float3(1.),float3(.61,.69,.83),shadeAmount)
        +(through+.067*sheen)*(1.-shadeAmount);
}

// Integral of one bar per period, covering a quarter of the interval.
float railIntegral(float x){
    return .25*floor(x)+clamp(fract(x)-.375,0.,.25);
}
