// The two sky maps are consecutive samples in time. Only the third map
// is writable during normal playback. See daylight.h for the heap layout.
Texture2D leavesMap : register(t2);
Texture2D silt : register(t3);
Texture2D asphalt : register(t4);
Texture2D poleColor : register(t5);
Texture2D humus : register(t6);
Texture2D barkColor : register(t7);
Texture2D siltDetail : register(t8);
Texture2D asphaltDetail : register(t9);
Texture2D poleDetail : register(t10);
Texture2D soilDetail : register(t11);
Texture2D barkDetail : register(t12);
Texture2D zinc : register(t13);
Texture2D env_plates : register(t14);
Texture2D flats : register(t15);
Texture2D fallen : register(t16);
Texture2D cracks : register(t17);
Texture2D bank : register(t18);
Texture2DArray micro : register(t19);
Texture2D dawn : register(t20);
Texture2D nextSky : register(t21);
Texture2DMS<float4,2> savedRoad : register(t22);
SamplerState groundTile : register(s2);
SamplerState edgeSampler : register(s3);
SamplerState volumeSampler : register(s4);

float2 mapSize(Texture2D tex){
    uint w,h;
    tex.GetDimensions(w,h);
    return float2(w,h);
}
Texture2D mirror : register(t25);
Texture2D branches : register(t26);
Texture2D slopes : register(t27);
Texture2D curvature : register(t28);
Texture2D shoreMap : register(t29);
StructuredBuffer<AquaWindPacket> waveTable : register(t30);
Texture2D mirrorSource : register(t31);
SamplerState waterSampler : register(s5);
