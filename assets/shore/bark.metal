// Two side projections in the plane of growth. Both use metres, with
// the same longitudinal coordinate, even across a taper or a leaning fork.
float3 barkSurface(Surface v,float3 n,float3 light,float3 view,
                   texture2d<float> color,texture2d<float> detail){
    float radius=length(v.local);
    float3 axis=v.local/max(.0001,radius);
    float3 side=normalize(cross(axis,abs(axis.y)>.85?float3(1,0,0):float3(0,1,0)));
    float3 across=cross(axis,side);
    float3 p=v.world;
    float3 q=float3(dot(p,side),dot(p,across),-dot(p,axis))/.55;
    // Break up long repeats without changing the proportions of the plates.
    float drift=noise(q.xz*1.7+q.y*.42)-.5;
    q.xy+=.056*drift;
    q.z+=.14*(noise(q.xy*1.51+q.z*.54)-.5);
    float2 a=q.xz,b=q.yz+float2(.43,.67);
    float2 w=abs(float2(dot(n,across),dot(n,side)));
    w*=w;
    w*=w;
    float t=w.y/max(.001,w.x+w.y);
    float4 ca=color.sample(stoneSampler,a),cb=color.sample(stoneSampler,b);
    float4 da=detail.sample(stoneSampler,a),db=detail.sample(stoneSampler,b);
    float4 grain=mix(ca,cb,t), relief=mix(da,db,t);
    float mature=smoothstep(.014,.096,radius);
    float3 slope=mix(side*(da.r*2.-1.),across*(db.r*2.-1.),t)-axis*(relief.g*2.-1.);
    slope-=n*dot(n,slope);
    float3 face=normalize(n-slope*(.25+.96*mature));
    float3 base=v.tint+(grain.rgb-float3(.471,.424,.376))*(.32+.64*mature);
    float patch=fbm(p.xz*5.+p.y*2.34);
    // Grey-green colonies on the upper side of limbs. Let flakes of
    // bark interrupt the patches and leave the deepest fissures open.
    float spot=patch+.18*(noise(p.xz*38.+p.y*29.)-.5)+.11*n.y;
    float lichen=smoothstep(.51,.74,spot+.14*(grain.a-.5))*smoothstep(.12,.41,grain.g);
    base=mix(max(.065,base),float3(.54,.57,.425)+.48*(grain.rgb-.4),.66*lichen);
    float occlusion=mix(1.,relief.a,.7*mature);
    float sky=.721+.22*face.y-.082*face.z+.045*face.x;
    float sun=saturate(dot(face,light));
    float scatter=pow(saturate(dot(face,normalize(light+view))),9.);
    float sheen=.09*(1.-relief.b)*scatter*sun;
    return (base*(sky+.46*sun)+sheen)*occlusion;
}
