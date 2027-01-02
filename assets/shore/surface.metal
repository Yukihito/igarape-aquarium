fragment float4 surface(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        BANK_ARGUMENT SHELL_INPUTS
                        constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                        constant uint& reflection [[buffer(4)]],
                        depth2d<float> wideSun [[texture(28)]],depth2d<float> shadow [[texture(0)]],
                        texture2d<float> flats [[texture(1)]],
                        texture2d<half> dawn [[texture(2)]],texture2d<half> nextSky [[texture(3)]],
                        texture2d<float> poleColor [[texture(4)]],
                        texture2d<float> poleDetail [[texture(5)]],
                        texture2d<float> zinc [[texture(6)]],texture2d<float> plates [[texture(7)]],
                        texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                        texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]],
                        texture2d<half> beams [[texture(14)]],
                        texture2d<float> barkColor [[texture(16)]],
                        texture2d<float> barkDetail [[texture(17)]],
                        texture2d<float> pigmentMap [[texture(18)]],
#ifdef PROBE_LIGHT
                        texture3d<half> probes [[texture(26)]],constant uint& probeOn [[buffer(8)]],
#endif
                        texture2d_array<half> micro [[texture(27)]],
                        texture2d<float> fallen [[texture(23)]]) {
    float3 p=v.world;
    // Only the direct view needs physical height. In the mirror, opaque
    // samples resolve against transparent black to give premultiplied RGB.
    float alpha=reflection?1.:p.y;
    float3 n=normalize(v.normal);
    float3 view=normalize(f.eyeTime.xyz-p),light=f.light.xyz;
    float3 indirect=0.;
    if(v.kind==ShoreUnderstorey){
        // Shaded ground through small gaps in the distant tree line.
        float3 grass=v.tint*(.76+.42*fbm(p.xz*.87)+.22*noise(p.xz*5.));
        return float4(morningHaze(grass,p,f,bool(reflection)),alpha);
    }
    if(v.kind==ShoreBuilding || v.kind==ShoreWindow || v.kind==ShoreRailing || v.kind==ShoreLaundry){
        // These blocks stand beyond the street shadow map.
        float3 eye=f.eyeTime.xyz;
        if(reflection)eye.y=-eye.y;
        float sun=saturate(dot(n,light));
        float3 wall=v.tint*(float3(.705,.762,.825)+sun*float3(.48,.40,.32));
        if(v.kind==ShoreWindow || v.kind==ShoreRailing){
            float3 rear=balconyWall(v,n,eye,f,flats,dawn,nextSky);
            if(v.kind==ShoreRailing){
                // Integrate coverage over the pixel, including the coarser
                // reflection, instead of sampling each picket at its centre.
                float x=v.uv.x*24.;
                float w=max(.02,fwidth(x));
                float bars=(railIntegral(x+.5*w)-railIntegral(x-.5*w))/w;
                bars=mix(bars,.25,smoothstep(.35,.92,w));
                float top=smoothstep(.81,1.,v.uv.y);
                wall*=.92-.21*top+.065*sun;
                wall=mix(rear,wall,bars);
            }else wall=rear;
        }else if(v.kind==ShoreBuilding){
            wall*=agedPaint(p,n,v.uv)*(1.-.28*smoothstep(.0,1.35,v.local.z));
        }
#ifdef BANK_LIGHT
        if(bank.get_width()==1024 && v.kind!=ShoreLaundry && v.local.x>0.)
            wall+=wall*.19*bounceGain(bank,v.local.xy+float2(0,1664),.041,.16);
#endif
        return float4(morningHaze(wall,p,f,bool(reflection)),alpha);
    }
    float3 halfway=normalize(light+view);
    float diffuse=saturate(dot(n,light)),spec=saturate(dot(n,halfway));
    float3 c=v.tint;
    float pixel=max(.00006,length(fwidth(p.xz))*.64);
    float shadeAmount=shade(p,n,v.kind==ShoreBark || v.kind==ShorePole,shadow,f SUN_ARG);
    if(v.kind==ShoreCrownLeaf || v.kind==ShoreTwig){
        shadeAmount=branchShade(shadeAmount,saturate(float(v.trunkAxis.x)));
    }
    if(v.kind==ShoreCrownLeaf){
        c=crownLeaf(v,n,leafView(p,f,bool(reflection)),light,shadeAmount);
        c*=branchFill(saturate(float(v.trunkAxis.y)),shadeAmount);
        return float4(morningHaze(c,p,f,bool(reflection)),alpha);
    }else if(v.kind==ShoreTwig){
        float fibre=noise(v.local.xz*145.+v.local.y*87.)-.5;
        c=(c+.097*fibre)*(.695+.16*n.y+.38*diffuse);
        c*=branchFill(saturate(float(v.trunkAxis.y)),shadeAmount);
    }else if(v.kind==ShoreManhole){
        c=ironCover(v,n,view,light,pixel,zinc);
    }else if(v.kind==ShoreCurb){
        // Match the colour and slope projections on the cast skin. A
        // broken face exposes the coarser aggregate trapped in the paste.
        float raw=step(90.,v.uv.y);
        float3 castUV=p/.82;
        float3 flecks=stoneFace(castUV,n,poleColor)-float3(.683,.655,.62);
        float3 face=stoneNormal(castUV,n,poleDetail);
        if(raw>0.){
            float3 q=p/.265;
            flecks=.54*flecks+.98*(stoneFace(q,n,asphalt)-roadMean);
            face=normalize(face+1.72*(stoneNormal(q,n,asphaltDetail)-n));
            c=c*float3(.93,.917,.89)+.043*(noise((p.xz+p.y*float2(.37,.84))*134.)-.5);
        }
        float direct=saturate(dot(face,light));
        float sky=.085*dot(face-n,float3(-.38,1.,-.23));
        float wet=1.-smoothstep(.006,.082,v.uv.x+.022*(noise(p.xz*32.)-.5));
        float joint=1.-smoothstep(0.,.014,abs(fract(v.uv.y)-.5));
        c=(c+flecks*1.24)*(.665+sky+.49*direct)*(1.-.18*joint);
        c+=(.014+.044*wet)*(1.-.7*raw)*pow(saturate(dot(face,halfway)),28.);
        c*=mix(float3(1.),float3(.59,.65,.56),wet);
        c=kerbMoss(c,p,n,joint,flecks.g,humus,light,micro);
    }else if(v.kind==ShoreBark){
        c=barkSurface(v,n,light,view,barkColor,barkDetail);
    }else if(v.kind==ShoreShootLeaf){
        float x=v.uv.x-step(2.,v.uv.x)*2.;
        float rib=(1.-smoothstep(.0,.055+fwidth(x),abs(x-.5)))*(1.-smoothstep(.14,.6,fwidth(x)));
        if(v.uv.x>=2.){
            float back=saturate(dot(-view,light));
            float fleck=noise(p.xz*106.+p.y*78.);
            // Cool skylight fills the folds most where direct light falls away.
            float skyFill=1.-abs(dot(n,light))*(1.-shadeAmount);
            c=foliageTint(c)+float3(-.008,-.002,.036)*skyFill;
            c*=(.61+.34*abs(dot(n,light))+.19*v.uv.y+.13*back)*(.73+.27*smoothstep(.03,.61,v.uv.y));
            c+=.054*rib+.071*(fleck-.5)+.054*pow(spec,25.);
        }else{
            c*=.71+.31*abs(dot(n,light))+.11*v.uv.y;
            c+=.083*rib+.047*(noise(v.local.xz*173.)-.5)+.038*pow(spec,21.);
        }
    }else if(v.kind==ShoreCutWood){
        // Weathered end grain, radial checks and a raised dark bark collar.
        float2 q=v.uv;
        float r=length(q);
        float grain=noise(q*17.+p.xz);
        float ring=length(q+float2(.11,-.06))+.032*grain;
        float detail=1.-smoothstep(.012,.065,fwidth(ring));
        float checks=abs(q.x+.46*q.y+.038*(grain-.5));
        float split=(1.-smoothstep(.007,.024,checks))*smoothstep(.18,.54,r);
        float wood=1.+detail*(.047*sin(63.*ring)-.39*split)+.14*(grain-.5);
        float rim=smoothstep(.62,.80,r+.09*(grain-.5));
        c=mix(c*wood,float3(.315,.275,.208)*(.81+.32*grain),rim);
        c*=(.73+.37*diffuse)*(1.-.29*exp(-18.*abs(r-.69)));
    }else if(v.kind==ShoreSoil){
        c=forestFloor(p,n,light,v.uv,v.local.y,humus,soilDetail);
    }else if(v.kind==ShoreButterbur){
        float ribs=pow(saturate(1.-abs(sin(5.5*v.uv.x))),5.);
        c*=.66+.36*abs(dot(n,light))+.20*v.uv.y;
        c+=.08*ribs+.04*pow(spec,24.)+.08*(noise(v.local.xz*140.)-.5);
    }else if(v.kind==ShorePole){
        c=poleSurface(v,n,view,light,poleColor,poleDetail);
    }else if(v.kind==ShoreSteel || v.kind==ShoreCable || v.kind==ShorePorcelain ||
             v.kind==ShoreEnamel || v.kind==ShoreTransformer){
        c=hardware(v,n,view,f,dawn,nextSky,zinc,plates);
    }else if(v.kind==ShoreStone || v.kind==ShoreGrit){
        bool grit=v.kind==ShoreGrit;
        float3 q=p/(grit?.16:.21);
        float3 grain=stoneFace(q,n,asphalt)-roadMean;
        float3 face=stoneNormal(q,n,asphaltDetail);
        float sun=saturate(dot(face,light));
        float glint=pow(saturate(dot(face,halfway)),28.);
        if(grit){
            c=mix(c,float3(.69,.635,.56),.34)+.6*grain;
            c*=(.66+.41*sun+.11*face.y)*(.75+.25*smoothstep(0.,.016,p.y));
        }else{
            c=(c+.74*grain)*(.68+.46*sun);
        }
        c+=.044*glint;
        c*=.71+.29*smoothstep(.43,.81,v.uv.y);
    }else if(v.kind==ShoreLitter){
        // The serrated outline and the fold along the midrib are
        // part of the mesh, so the atlas needs no alpha test.
        float3 lamina=fallen.sample(leafSampler,v.uv).rgb;
        float3 wet=max(lamina,float3(.22,.162,.064));
        float through=.085*saturate(dot(-n,light));
        c*=wet*(.62+.49*diffuse+.056*n.y+through);
        c+=float3(.06,.068,.07)*pow(spec,35.);
    }else if(trilobitePart(v)){
        c=trilobiteColor(v,n,view,light,pigmentMap);
    }else if(v.kind==ShoreAppendage || v.kind==ShoreEye || freeBlade(v.kind) ||
             v.kind==ShoreCuticle || v.kind==ShoreLobeRoot || v.kind==ShoreTailRoot ||
             v.kind==ShoreDorsalPlate || v.kind==ShoreSidePlate || v.kind==ShoreMouth){
        if(v.kind==ShoreCuticle && micro.get_width()>1)n=skinRelief(v,n,micro);
        c=radiodontColor(v,n,view,light,pigmentMap,f,shadow,true,alpha,shadeAmount);
    }else if(v.kind==ShorePikaia){
        c=pikaiaColor(v,n,view,light,alpha);
    }
#ifdef BANK_LIGHT
    float3 bounce=0.;
    if(v.kind==ShoreSoil)bounce=c*groundGain(p.xz,bank)*mix(.34,.48,shadeAmount);
    else if(v.kind==ShoreCurb || v.kind==ShoreBark)bounce=c*chartGain(v,bank)*mix(.34,.48,shadeAmount);
#endif
#ifdef PROBE_LIGHT
    if(probeOn && (trilobitePart(v) || v.kind==ShorePikaia || v.kind==ShoreCuticle ||
       v.kind==ShoreAppendage || v.kind==ShoreMouth || v.kind==ShoreDorsalPlate ||
       v.kind==ShoreSidePlate || v.kind==ShoreLobeRoot || v.kind==ShoreTailRoot || freeBlade(v.kind))
       && v.kind!=ShoreEye){
        float tissue=freeBlade(v.kind)?.40:(v.kind==ShorePikaia?.31:(trilobitePart(v)?.035:.115));
        indirect=swimmerFill(probes,p,n,c,tissue);
    }
#endif
    bool bed=v.kind==ShoreLitter || v.kind==ShoreStone || v.kind==ShoreGrit;
    if(!reflection && bed && p.y<0.)indirect-=crawlerLoss(p,n,c,float3(0.) SHELL_ARGS);
    c+=refractedLight(p,f,pixel,beams);
    bool crawler=trilobitePart(v);
    if(p.y<0. && (bed || crawler || v.kind==ShorePikaia))
        c*=swimmerLighting(p,f,swimmers,film,bed,shadeAmount);
    c*=mix(float3(1.),float3(.51,.575,.665),shadeAmount*(v.kind==ShoreButterbur?.43:.65));
#ifdef BANK_LIGHT
    c+=bounce;
#endif
    c=morningHaze(c+indirect,p,f,bool(reflection));
    return float4(c,alpha);
}
