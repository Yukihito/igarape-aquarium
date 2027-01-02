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
    float rear=smoothstep(-.08,.12,-dot(n,view)*dot(n,light));
    float lamina=1.-scale*(.52*rib+.23*ribs);
    float3 through=base*float3(.62,.53,.17)*(.18+.82*sun)
        *(.18+rear*(.50+.82*back))*lamina;
    float sheen=leafLustre(n,view,light,scale);
    return diffuse*mix(float3(1.),float3(.61,.69,.83),shadeAmount)
        +(through+float3(1.,.985,.89)*sheen)*(1.-shadeAmount)
        +leafSky(n,view,saturate(float(v.trunkAxis.y)))*(.45+.31*scale);
}

// Integral of one bar per period, covering a quarter of the interval.
float railIntegral(float x){
    return .25*floor(x)+clamp(fract(x)-.375,0.,.25);
}

// Each 5.4 x 2.72 m bay in asase_danchi includes both windows and
// plaster. The coordinate across the plan reverses in alternate homes.
float2 bayOpening(float2 uv){
    return (uv-float2(.026,.962))*float2(5.4/.948,-2.72/.91);
}
float bayClearance(float2 q){
    return min(min(q.x,5.4-q.x)-.065,2.72-q.y);
}

// Signed distance to the sliding doors and the smaller window, measured
// on the unmirrored atlas tile. Keep the central mullions out of the glass.
float paneInset(float2 uv,float2 centre,float2 halfSize){
    float2 d=abs(uv-centre);
    return min(min(halfSize.x-d.x,halfSize.y-d.y),d.x-.006);
}
float3 balconyWall(Surface v,float3 n,float3 eye,constant AquaFrame& f,
                   texture2d<float> flats,texture2d<half> dawn,texture2d<half> nextSky){
    // The opaque railing proxy carries a signed tile number. Trace
    // its gaps back to the same wall, without an alpha-test pass.
    bool rail=v.kind==ShoreRailing;
    float3 along=float3(n.z,0.,-n.x)*sign(v.local.z);
    float3 incident=normalize(v.world-eye);
    float facing=saturate(-dot(incident,n));
    float depth=1.085/max(.06,facing);
    float3 p=rail?v.world+incident*depth:v.world;
    float2 coord=v.uv;
    float clearance=1.;
    if(rail){
        float id=round(abs(v.local.z))-1.;
        if(id<0.)return float3(.23,.251,.28)+.1*v.uv.y;
        float2 cell=float2(fract(id*.25)*4.,floor(id*.25));
        float2 back=float2(v.uv.x*2.96,.12+.98*v.uv.y);
        back+=float2(dot(incident,along),incident.y)*depth;
        clearance=min(back.y-.18,bayClearance(back));
        coord=(cell+float2(.026,.962)+saturate(back/float2(5.4,2.72))*float2(.948,-.91))*.25;
    }
    constexpr sampler panes(filter::linear,mip_filter::linear,address::clamp_to_edge);
    float3 base=flats.sample(panes,coord).rgb*(rail?float3(.97,.96,.94):v.tint);
    float2 uv=fract(4.*coord),q=bayOpening(uv);
    float3 light=f.light.xyz;
    float sun=dot(n,light);
    // Project the lip of the slab and the party walls onto the rear
    // wall. The atlas already supplies the narrow contact shadows.
    float2 atSun=q+float2(dot(light,along),light.y)*1.21/max(.04,sun);
    float direct=saturate(sun)*smoothstep(-.085,.085,bayClearance(atSun));
    float openness=smoothstep(-.24,1.05,bayClearance(q));
    float3 paint=base*(float3(.432,.493,.572)+.235*openness+direct*float3(.51,.405,.29));

    float pane=max(paneInset(uv,float2(.294,.61),float2(.203,.35)),
                   paneInset(uv,float2(.776,.488),float2(.136,.143)));
    float aa=max(.005,max(fwidth(uv.x),fwidth(uv.y))*.62);
    float glass=smoothstep(-aa,aa,pane);
    float3 ray=reflect(incident,n);
    float2 atView=q+float2(dot(ray,along),ray.y)*1.21/max(.06,facing);
    float outside=smoothstep(-.08,.12,bayClearance(atView));

    // A shared, world-space silhouette stands in for the intervening
    // tree line. Only the sky above it samples the moving cloud dome.
    float3 hit=p+ray*27.;
    float crown=9.+7.*noise(hit.xz*.098)+2.7*noise(hit.xz*.41);
    float sky=smoothstep(-.7,1.,hit.y-crown);
    float3 air=min(float3(1.24),skyLight(ray,f,dawn,nextSky,false));
    float3 scene=mix(float3(.083,.128,.115),air*float3(.76,.926,1.06),sky);
    scene=mix(float3(.24,.259,.28),scene,outside);
    // The same lace can be drawn against a dark room or lit from
    // behind. Keep the variation anchored to the room, even in water.
    float2 corner=p.xz-along.xz*q.x;
    float3 room=noise3(corner*.83+(p.y-q.y)*1.32);
    float curtain=smoothstep(.215,.396,base.g);
    float3 inside=base*(.29+.26*room.x+curtain*(.21+.79*room.y)+.1*openness);
    float fresnel=pow(1.-facing,4.);
    float shine=.084+.119*room.z+.29*fresnel;
    float3 glazing=mix(inside,scene,shine);
    float trim=1.-smoothstep(.001,.009+aa,abs(pane));
    paint+=float3(.146,.158,.17)*trim*(.45+sky)*outside;
    float3 wall=mix(paint,glazing,glass);
    if(!rail)return wall;
    // Indirect light from the floor fades under the rail. At oblique
    // angles a side wall closes the view before the next room.
    float3 gap=mix(float3(.245,.262,.278),wall,smoothstep(.0,.18,clearance));
    return gap*(.64+.24*smoothstep(.04,.86,v.uv.y));
}
