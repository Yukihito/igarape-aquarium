// Windows Imaging Component keeps PNG decoding/encoding in the OS.
struct Images {
    Ref<IWICImagingFactory> factory;
    Images() {
        CHECK(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                               IID_PPV_ARGS(factory.put())));
    }
    void load(const AquaPng &png, UINT &w, UINT &h, BYTE *&pixels) {
        Ref<IWICStream> stream;
        Ref<IWICBitmapDecoder> decoder;
        Ref<IWICBitmapFrameDecode> frame;
        Ref<IWICFormatConverter> rgba;
        CHECK(factory->CreateStream(stream.put()));
        CHECK(stream->InitializeFromMemory(const_cast<BYTE *>(png.data), (DWORD)png.len));
        CHECK(
            factory->CreateDecoderFromStream(stream.p, nullptr, WICDecodeMetadataCacheOnLoad, decoder.put()));
        CHECK(decoder->GetFrame(0, frame.put()));
        CHECK(factory->CreateFormatConverter(rgba.put()));
        CHECK(rgba->Initialize(frame.p, GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, nullptr, 0,
                               WICBitmapPaletteTypeCustom));
        CHECK(rgba->GetSize(&w, &h));
        if (!w || !h || w > 16384 || h > 16384)
            fail("cuticle dimensions", E_INVALIDARG);
        pixels = (BYTE *)malloc(w * h * 4);
        if (!pixels)
            fail("cuticle", E_OUTOFMEMORY);
        CHECK(rgba->CopyPixels(nullptr, 4 * w, w * h * 4, pixels));
    }
    void save(const char *path, UINT w, UINT h, UINT stride, BYTE *pixels) {
        wchar_t file[32768];
        if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, file, 32768))
            fail("output path", E_INVALIDARG);
        Ref<IWICStream> stream;
        Ref<IWICBitmapEncoder> encoder;
        Ref<IWICBitmapFrameEncode> frame;
        CHECK(factory->CreateStream(stream.put()));
        CHECK(stream->InitializeFromFilename(file, GENERIC_WRITE));
        CHECK(factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, encoder.put()));
        CHECK(encoder->Initialize(stream.p, WICBitmapEncoderNoCache));
        CHECK(encoder->CreateNewFrame(frame.put(), nullptr));
        CHECK(frame->Initialize(nullptr));
        CHECK(frame->SetSize(w, h));
        WICPixelFormatGUID fmt = GUID_WICPixelFormat32bppBGRA;
        CHECK(frame->SetPixelFormat(&fmt));
        if (fmt != GUID_WICPixelFormat32bppBGRA)
            fail("PNG format", E_FAIL);
        CHECK(frame->WritePixels(h, stride, h * stride, pixels));
        CHECK(frame->Commit());
        CHECK(encoder->Commit());
    }
};
