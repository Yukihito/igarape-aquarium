// Independent wire order. Read by name so swapping even equal-sized fields is observable.
// Only this entry point binds u0 during the probe.
[numthreads(1,1,1)]
void verifyPackets() {
    uint row = 0;
    verifiedRows[row++] = f.eyeTime;
    verifiedRows[row++] = f.rightAspect;
    verifiedRows[row++] = f.upTan;
    verifiedRows[row++] = f.forward;
    verifiedRows[row++] = f.light;
    verifiedRows[row++] = f.lightRight;
    verifiedRows[row++] = f.lightUp;
    verifiedRows[row++] = f.focus;
    [loop] for(uint i=0; i<AquaShorePoses; i++){
        verifiedRows[row++] = poses[i].center;
        verifiedRows[row++] = poses[i].attitude;
        verifiedRows[row++] = poses[i].breathing;
        verifiedRows[row++] = poses[i].pelvic;
        verifiedRows[row++] = poses[i].gaze;
    }
    [loop] for(uint c=0; c<AquaCrawlers; c++)
        for(uint t=0; t<AquaTips; t++) verifiedRows[row++] = feet.tips[c][t];
    [loop] for(uint c=0; c<AquaCrawlers; c++)
        for(uint t=0; t<AquaPlateCount; t++) verifiedRows[row++] = plates.frames[c][t];
    [loop] for(uint c=0; c<AquaCrawlers; c++)
        for(uint j=0; j<AquaProbes; j++)
            for(uint n=0; n<AquaProbeNodes; n++) verifiedRows[row++] = plates.probes[c][j][n];

    for(uint t=0; t<AquaWaveCount; t++) verifiedRows[row++] = steps.trains[t];
    verifiedRows[row++] = steps.ring;
    for(uint t=0; t<AquaSplashes; t++) verifiedRows[row++] = steps.splashes[t];
    for(uint i=0; i<AquaSwimWakes; i++){
        verifiedRows[row++] = wakes[i].body;
        verifiedRows[row++] = wakes[i].axis;
        for(uint j=0; j<AquaWakeArcs; j++) verifiedRows[row++] = wakes[i].arcs[j];
        for(uint j=0; j<AquaWakeArcs; j++) verifiedRows[row++] = wakes[i].rays[j];
    }

    for(uint i=0; i<AquaSwimWakes; i++){
        verifiedRows[row++] = swimmers[i].center;
        for(uint j=0; j<AquaBellyStations; j++) verifiedRows[row++] = swimmers[i].belly[j];
    }
    for(uint c=0; c<AquaCrawlers; c++) verifiedRows[row++] = patches[c];
    verifiedRows[row++] = printTime;
    [loop] for(uint i=0; i<AquaSiltCapacity; i++){
        verifiedRows[row++] = plumes[i].origin;
        verifiedRows[row++] = plumes[i].axis;
        verifiedRows[row++] = plumes[i].floor;
        verifiedRows[row++] = plumes[i].load;
    }
    for(uint i=0;i<AquaSwimWakes;i++) verifiedRows[row++]=mud.lower[i];
    for(uint i=0;i<AquaSwimWakes;i++) verifiedRows[row++]=mud.upper[i];
    [loop] for(uint i=0;i<AquaSiltLobes;i++) verifiedRows[row++]=mud.centers[i];
    [loop] for(uint i=0;i<AquaSiltLobes;i++) verifiedRows[row++]=mudShape[i];
}
