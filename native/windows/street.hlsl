float2 mapSize(Texture2D tex){
    uint w,h;
    tex.GetDimensions(w,h);
    return float2(w,h);
}
