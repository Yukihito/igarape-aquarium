// xy is the quick bending of herbaceous stems, zw the slower response
// of woody sprays. Apply once in the same space for sun, mirror and eye.
AQUA_CONST float2 windSpan=float2(32.,48.);
// A street-fixed 25 cm grid amortizes the wind over the leaves and all
// three vertex passes. Closed-form responses keep seeking and pausing
// independent of display rate. No feedback from footsteps or wakes.
float4 plantResponse(float2 uv,float t){
    float2 p=uv*windSpan;
    float clock=windClock(p,t);
    float slot=floor(clock/gustInterval);
    float phase=dot(p,float2(1.7,2.6));
    float2 quiet=.044*float2(sin(2.4*t-phase),.53*sin(3.1*t+phase));
    float2 grass=quiet,twig=.82*quiet;
    // The sheared front can arrive a slot early at the outer verges.
    for(int i=-2;i<=1;i++){
        Gust g=quietGust();
        if(!gustAt(p,clock,slot+float(i),g))continue;
        float a=g.age,d=g.duration;
        if(a<=0. || a>=d+1.65)continue;
        float force=gustStrength(g);
        float2 crosswind=float2(-g.direction.y,g.direction.x);
        float gustPhase=phase+g.delay;
        float fast=smoothstep(0.,.31,a)*(1.-smoothstep(.53*d,d+.37,a));
        float slow=smoothstep(.09,.86,a)*(1.-smoothstep(.70*d,d+.96,a));
        float flick=sin(8.7*a+gustPhase);
        grass+=fast*force*(g.direction*(.74+.19*flick)+crosswind*(.17*sin(5.4*a-gustPhase)));
        // Woody stems integrate the small streaks and spring back once
        // as the gust dies. The last oscillation fades into the lull.
        float tail=smoothstep(d+.23,d+.93,a)*(1.-smoothstep(d+.93,d+1.65,a));
        float load=.47*force+.42*(.68+.64*g.power);
        twig+=load*(g.direction*(slow*(.86+.15*sin(4.6*a+gustPhase))-.18*tail)
                   +crosswind*(.14*slow*sin(3.7*a-gustPhase)));
    }
    // Ease the last few metres to stillness at the distant treeline.
    float edge=1.-smoothstep(.36,.49,max(abs(uv.x),abs(uv.y)));
    return edge*float4(grass/max(1.,length(grass)),twig/max(1.,length(twig)));
}

Surface bendPlant(Surface v,AquaVertex a,float4 bend,float t){
    float k=a.material;
    float2 anchor=a.jawGill;
    float3 p=v.world;
    // scene::branch_light packs blocked sunlight and skylight. Unpack at
    // the vertices so raster and ray hits interpolate the same quantities.
    if(k==ShoreSprig || k==ShoreCrownLeaf || k==ShoreTwig){
        uint mask=uint(-1.-a.animal);
        v.trunkAxis.xy=half2(float2(float(mask&127u),float(mask>>7))/127.);
    }
    if(k==ShoreSprig){
        // The distant atlas page is outside the wind field. Its two
        // anchor lanes carry direct and diffuse transmission instead.
        if(a.uv.y>.5){
            v.local.xy=anchor;
            return v;
        }
        bool woody=a.uv.x<.5 && a.uv.y>.25;
        float2 lean=woody?.030*bend.zw:.085*bend.xy;
        v.world.xz+=lean*a.motion;
        if(woody)v.normal.xz+=.115*bend.zw*a.motion;
    }else if(k==ShoreShootLeaf && a.uv.x>=2.){
        // A shared lean keeps every node attached to its moving stem.
        float2 lean=.085*bend.xy;
        v.world.xz+=lean*a.motion;
        v.normal.y-=dot(lean,v.normal.xz);
    }else if(k==ShoreButterbur){
        // Small-angle rotation around the butterbur root. Give each
        // leaf a slightly different load according to its reach.
        float2 arm=p.xz-anchor;
        float flex=sin(8.*t+dot(p,float3(8.,6.,-7.)));
        float2 lean=(.053+.012*flex)*bend.xy+.024*bend.zw;
        v.world.xz+=lean*a.motion;
        v.world.y-=dot(lean,arm);
        v.normal.y-=dot(lean,v.normal.xz);
        v.normal.xz+=lean*v.normal.y;
    }else{
        if(k!=ShoreShootLeaf)v.world.xz+=.026*bend.zw*a.motion;
        if(k!=ShoreTwig){
            // The blade flutters about the petiole before the shoot bends.
            float u=a.uv.y;
            float phase=dot(p,float3(5.,7.,4.));
            float flutter=.68*sin(10.7*t+phase)+.32*sin(16.3*t-1.6*phase);
            float load=.045+length(bend.xy);
            float tilt=load*flutter*u;
            v.world.y+=.010*tilt*u;
            v.normal.x+=.16*tilt;
            if(k==ShoreShootLeaf)v.world.xz+=.004*bend.xy*u;
        }
    }
    return v;
}
