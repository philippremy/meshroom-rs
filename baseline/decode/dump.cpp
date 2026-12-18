// dump <input> <gray.f32>: the gray values upstream's readImage hands to feature extraction, in
// its default sRGB working color space. Built and run by ../compare_decode.py.
#include <aliceVision/image/io.hpp>
#include <cstdio>
using namespace aliceVision;

int main(int argc, char** argv)
{
    if (argc != 3)
        return 2;
    try
    {
        image::Image<float> gray;
        image::readImage(argv[1], gray, image::EImageColorSpace::SRGB);
        FILE* f = std::fopen(argv[2], "wb");
        std::fwrite(gray.data(), sizeof(float), std::size_t(gray.width()) * gray.height(), f);
        std::fclose(f);
        std::printf("%d %d\n", int(gray.width()), int(gray.height()));
    }
    catch (const std::exception& e)
    {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
