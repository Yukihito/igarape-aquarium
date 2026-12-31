// A gust sweeps across the street roughly with the clouds. The water
// and both verges query the same arrival time, direction and streaks.
AQUA_CONST float gustInterval=7.2;
float windClock(float2 p,float t){return t+3.-dot(p,float2(.41,-.13));}
struct Gust {
    float age,duration,delay,power;
    float2 direction,patch;
};
float2 gustShear(float id){return (random3(float2(id,71.)).xy-.5)*.13;}
float2 gustDirection(float2 shear){return normalize(float2(.41,-.13)+shear);}
bool gustAt(float2 p,float clock,float id,AQUA_INOUT(Gust) g){
    float3 seed=random3(float2(id,79.));
    float2 shear=gustShear(id);
    float delay=gustInterval*id+1.6+4.8*seed.x;
    float age=clock-delay-dot(p,shear);
    if(age<-.5 || age>6.)return false;
    float2 patch=p*float2(.56,.86)+float2(7.4,-3.1)*id;
    // Bow the front around sheltered patches.
    age+=.86*(noise(patch)-.5);
    Gust value={age,1.25+2.15*seed.z,delay,seed.y,gustDirection(shear),patch};
    g=value;
    return true;
}
float gustStrength(Gust g){
    float streak=noise(g.patch*2.1-float2(.63,-.25)*g.age);
    return (.68+.64*g.power)*(.45+.87*streak);
}

// Discarded if gustAt rejects the time slot. Initialize all fields
// for SM5's copy-in/copy-out parameters, also on the early return.
Gust quietGust(){
    Gust g={0.,0.,0.,0.,float2(0.,0.),float2(0.,0.)};
    return g;
}
