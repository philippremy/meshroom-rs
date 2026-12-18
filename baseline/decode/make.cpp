// make <photo> <folder>: variants of a photo, written by the baseline's OpenImageIO.
// Built and run by ../compare_decode.py.
#include <OpenImageIO/imagebuf.h>
#include <OpenImageIO/imagebufalgo.h>
#include <cstdio>
#include <string>
namespace oiio = OIIO;

int main(int, char** argv)
{
    oiio::ImageBuf source(argv[1]);
    const std::string out = argv[2];
    auto write = [&](const oiio::ImageBuf& image, const std::string& name, oiio::TypeDesc type, auto set) {
        oiio::ImageSpec spec(image.spec().width, image.spec().height, image.spec().nchannels, type);
        spec.channelnames = image.spec().channelnames;
        spec.alpha_channel = image.spec().alpha_channel;
        set(spec);
        auto output = oiio::ImageOutput::create(out + "/" + name);
        if (!output || !output->open(out + "/" + name, spec) || !image.write(output.get()))
            std::fprintf(stderr, "cannot write %s: %s\n", name.c_str(), output ? output->geterror().c_str() : "no writer");
    };
    auto plain = [](oiio::ImageSpec&) {};

    // Odd sizes show how edges are upsampled.
    oiio::ImageBuf rgb = oiio::ImageBufAlgo::cut(source, oiio::ROI(1000, 2001, 1000, 1751, 0, 1, 0, 3));
    oiio::ImageBuf tiny = oiio::ImageBufAlgo::cut(source, oiio::ROI(1500, 1517, 1500, 1513, 0, 1, 0, 3));
    const float weights[3] = {0.3f, 0.6f, 0.1f};
    oiio::ImageBuf gray = oiio::ImageBufAlgo::channel_sum(rgb, weights);
    const int order[4] = {0, 1, 2, -1};
    const float values[4] = {0, 0, 0, 0.6f};
    const std::string names[4] = {"R", "G", "B", "A"};
    oiio::ImageBuf rgba = oiio::ImageBufAlgo::channels(rgb, 4, order, values, names);

    const oiio::TypeDesc u8 = oiio::TypeDesc::UINT8, u16 = oiio::TypeDesc::UINT16, f32 = oiio::TypeDesc::FLOAT,
                         half = oiio::TypeDesc::HALF;
    for (const char* s : {"4:4:4", "4:2:2", "4:2:0", "4:1:1"})
    {
        std::string tag = s;
        for (char& c : tag)
            if (c == ':')
                c = '-';
        auto sub = [&](oiio::ImageSpec& spec) { spec.attribute("jpeg:subsampling", s); spec.attribute("Compression", "jpeg:85"); };
        write(rgb, "sub_" + tag + ".jpg", u8, sub);
        write(tiny, "tiny_" + tag + ".jpg", u8, sub);
        write(rgb, "progressive_" + tag + ".jpg", u8, [&](oiio::ImageSpec& spec) { sub(spec); spec.attribute("jpeg:progressive", 1); });
    }
    write(rgb, "quality_30.jpg", u8, [](oiio::ImageSpec& s) { s.attribute("Compression", "jpeg:30"); });
    write(rgb, "quality_100.jpg", u8, [](oiio::ImageSpec& s) { s.attribute("Compression", "jpeg:100"); });
    write(gray, "gray.jpg", u8, plain);

    write(rgb, "rgb8.png", u8, plain);
    write(gray, "gray8.png", u8, plain);
    write(rgb, "rgb16.png", u16, plain);
    write(gray, "gray16.png", u16, plain);
    write(rgba, "rgba8.png", u8, plain);
    write(rgba, "rgba16.png", u16, plain);

    for (const char* c : {"none", "lzw", "zip", "packbits"})
        write(rgb, std::string("rgb8_") + c + ".tif", u8, [&](oiio::ImageSpec& s) { s.attribute("Compression", c); });
    write(rgb, "rgb16.tif", u16, plain);
    write(rgb, "rgb16_lzw_predictor.tif", u16, [](oiio::ImageSpec& s) { s.attribute("Compression", "lzw"); s.attribute("tiff:Predictor", 2); });
    write(rgb, "float.tif", f32, plain);
    write(rgb, "half.tif", half, plain);
    write(gray, "gray8.tif", u8, plain);
    write(gray, "gray16.tif", u16, plain);
    write(rgba, "rgba8.tif", u8, plain);
    write(rgb, "tiled.tif", u8, [](oiio::ImageSpec& s) { s.tile_width = 64; s.tile_height = 64; });
    write(rgb, "planar.tif", u8, [](oiio::ImageSpec& s) { s.attribute("planarconfig", "separate"); });
    write(rgb, "bigendian.tif", u16, [](oiio::ImageSpec& s) { s.attribute("tiff:bigendian", 1); });

    // Linear images, which upstream converts to sRGB.
    for (const char* c : {"none", "rle", "zips", "zip", "piz", "pxr24", "b44", "dwaa", "dwab"})
        write(rgb, std::string("half_") + c + ".exr", half, [&](oiio::ImageSpec& s) { s.attribute("compression", c); });
    // Values far outside 0 to 1, where the conversion's matrices mix the channels most.
    oiio::ImageBuf wide = oiio::ImageBufAlgo::mad(oiio::ImageBufAlgo::pow(rgb, 3.0f), 400.0f, -3.0f);
    write(wide, "wide.exr", f32, plain);
    write(gray, "gray.exr", half, plain);
    write(rgba, "rgba.exr", half, plain);
    const float none[4] = {0, 0, 0, 0}, full[4] = {1, 1, 1, 1};
    oiio::ImageBuf ramp = oiio::ImageBufAlgo::fill(none, full, oiio::ROI(0, 1001, 0, 751, 0, 1, 0, 4));
    write(oiio::ImageBufAlgo::mul(rgba, ramp), "alpha_ramp.exr", f32, plain);
    write(rgb, "tiled.exr", half, [](oiio::ImageSpec& s) { s.tile_width = 64; s.tile_height = 64; });
    auto tagged = [](const char* space) {
        return [space](oiio::ImageSpec& s) { s.attribute("AliceVision:ColorSpace", space); };
    };
    write(rgb, "tagged_srgb.exr", half, tagged("sRGB"));
    write(rgb, "tagged_acescg.exr", half, tagged("acescg"));
    write(rgb, "tagged_unknown.exr", half, tagged("no such space"));
    write(rgb, "shot_ACEScg.exr", half, plain);
    write(rgb, "shot_aces.exr", half, plain);
    // AliceVision writes this attribute into other formats too.
    write(rgb, "tagged_linear.tif", u8, tagged("linear"));
    write(rgb, "tagged_linear.png", u8, tagged("linear"));

    write(rgb, "lossy.webp", u8, plain);
    write(rgb, "lossless.webp", u8, [](oiio::ImageSpec& s) { s.attribute("Compression", "lossless:100"); });
    write(rgba, "rgba.webp", u8, plain);
}
