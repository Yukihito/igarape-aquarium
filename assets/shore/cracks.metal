// Independent stone sizes, pigmentation and edge wear. Fade out subpixel
// detail in world space to keep the surface quiet when looking down the path.
float chips(float2 p,float footprint) {
    float2 c=floor(p);
    float3 k=random3(c);
    float2 r=fract(p)-.5-(k.xy-.5)*.37;
    r.y+=r.x*(k.y-.5);
    float d=length(r*float2(1.,1.34))+.07*(noise(4.*p)-.5);
    float radius=.069+.226*k.y;
    float body=1.-smoothstep(radius-footprint,radius+footprint,d);
    return body*((k.z-.58)*.49+0.066*sign(r.x+r.y));
}
float2 crackSpace(float2 xz) {
    float2 p=xz+float2(.083,.044)*(fbm(xz*5.)-.5)+.006*(noise(xz*83.)-.5);
    return float2(.77*p.x-.64*p.y,.64*p.x+.77*p.y)*.91;
}
float crackDistance(float2 p,bool baking) {
    float2 c=floor(p);
    float first=9.,second=9.;
    for(int j=-1;j<=1;++j)for(int i=-1;i<=1;++i){
        float2 cell=c+float2(i,j);
        float2 r=cell+.13+random3(cell).xy*.74-p;
        float d=dot(r,r);
        second=min(second,max(first,d));
        first=min(first,d);
    }
    // Crossing a cell boundary can change the nine sites. A site that
    // enters or leaves is at least 1.13 away at the boundary (see .13
    // inset above). Cap the second distance when computing a lower bound.
    if(baking)second=min(second,1.1*1.1);
    return (sqrt(second)-sqrt(first))*.55;
}

// Cache only a lower bound. A filtered unsigned distance would fill in
// narrow valleys and break hairlines when seen from a moving camera.
constant float2 crackOffset=float2(4.37,1.4);
constant float crackStep=.004;
constant float crackRange=.125;
kernel void bakeCracks(uint2 id [[thread_position_in_grid]],
                       texture2d<float,access::write> bounds [[texture(0)]]) {
    float2 size=float2(bounds.get_width(),bounds.get_height());
    float2 xz=(float2(id)+.5-.5*size)*crackStep+crackOffset;
    float2 p=crackSpace(xz);
    // Over half a texel per axis, smooth noise changes by <= 1.5 times
    // the L1 offset. Including both warps, p shifts by < .0114. The
    // distance gap scales this by at most 2*.55. Allow for R8 rounding.
    float d=crackDistance(p,true)-.013;
    bounds.write(float4(saturate(d/crackRange)),id);
}
float crack(float2 pos,float footprint,float hollow,texture2d<float> bounds) {
    // The widest possible crack is .0031 * (1 + .93 * .5) metres.
    float2 size=float2(bounds.get_width(),bounds.get_height());
    float2 cell=pos/crackStep+.5*size;
    if(all(cell>=0.) && all(cell<size) &&
       bounds.read(uint2(cell)).r*crackRange>footprint+.00455)return 0.;
    float2 xz=pos+crackOffset;
    float d=crackDistance(crackSpace(xz),false);
    if(d>footprint+.00455)return 0.;
    float w=(.0004+.0027*noise(xz*13.))*(1.+.93*hollow);
    return (1.-smoothstep(w*.25,w+footprint,d))*smoothstep(.29,.58,fbm(xz*1.7))*min(1.,w/footprint);
}
