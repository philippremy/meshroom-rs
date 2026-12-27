// Upstream's side of baseline/compare_panorama.py: the distances to borders, filling around an
// image, the first labels, the graph cut and all of panoramaCompositing's processImage, on images
// of raw numbers. The port's side is crates/av-panorama/examples/panorama_stages.rs, which writes
// the same files.

#include <aliceVision/panorama/distance.hpp>
#include <aliceVision/panorama/feathering.hpp>
#include <aliceVision/panorama/seams.hpp>

#include "processImage.hpp"

#include <fstream>

template<class T>
static void read(const std::string& path, image::Image<T>& out)
{
    std::ifstream file(path, std::ios::binary);
    std::uint32_t size[2];
    file.read((char*)size, 8);
    out.resize(size[0], size[1]);
    file.read((char*)out.data(), std::streamsize(size[0]) * size[1] * sizeof(T));
    if (!file)
        throw std::runtime_error("cannot read " + path);
}

template<class T>
static void write(const std::string& path, const image::Image<T>& image)
{
    std::ofstream file(path, std::ios::binary);
    const std::uint32_t size[2] = {std::uint32_t(image.width()), std::uint32_t(image.height())};
    file.write((const char*)size, 8);
    file.write((const char*)image.data(), std::streamsize(size[0]) * size[1] * sizeof(T));
}

namespace aliceVision::image {
void readImage(const std::string& path, Image<RGBfColor>& out, const ImageReadOptions&) { ::read(path, out); }
void readImage(const std::string& path, Image<float>& out, const ImageReadOptions&) { ::read(path, out); }
void readImageDirect(const std::string& path, Image<unsigned char>& out) { ::read(path, out); }
void readImageDirect(const std::string& path, Image<IndexT>& out) { ::read(path, out); }
void writeImage(const std::string& path, const Image<RGBAfColor>& image, const ImageWriteOptions&, const oiio::ParamValueList&)
{
    ::write(path, image);
}
}

int main(int argc, char** argv)
{
    const std::string folder = std::string(argv[1]) + "/", output = std::string(argv[2]) + "/";
    std::ifstream list(folder + "list.txt");
    int width, height, levels, count;
    list >> width >> height >> levels >> count;

    sfmData::SfMData sfm;
    std::vector<BoundingBox> boxes(count);
    WTASeams first(width, height);
    for (int k = 0; k < count; ++k)
    {
        list >> boxes[k].left >> boxes[k].top;
        const std::string name = std::to_string(k);
        sfm.views[k] = std::make_shared<sfmData::View>(name);
        image::Image<unsigned char> mask;
        image::Image<float> weights;
        image::Image<image::RGBfColor> colors, filled;
        read(folder + name + "_mask.exr", mask);
        read(folder + name + "_weight.exr", weights);
        read(folder + name + ".exr", colors);
        boxes[k].width = mask.width();
        boxes[k].height = mask.height();

        feathering(filled, colors, mask);
        write(output + "feather_" + name, filled);
        image::Image<int> distances(mask.width(), mask.height());
        computeDistanceMap(distances, mask);
        write(output + "distance_" + name, distances);
        first.appendWithLoop(mask, weights, k, boxes[k].left, boxes[k].top);
    }
    write(output + "labels_first", first.getLabels());

    for (int l = 1; l <= levels; l += levels - 1)
    {
        HierarchicalGraphcutSeams seams(width, height, l);
        seams.initialize(first.getLabels());
        for (int k = 0; k < count; ++k)
        {
            image::Image<unsigned char> mask;
            image::Image<image::RGBfColor> colors;
            read(folder + std::to_string(k) + "_mask.exr", mask);
            read(folder + std::to_string(k) + ".exr", colors);
            seams.append(colors, mask, k, boxes[k].left, boxes[k].top);
        }
        seams.process();
        write(output + "labels_cut" + std::to_string(l), seams.getLabels());
    }

    std::size_t scale = 0;
    for (const BoundingBox& box : boxes)
        scale = std::max(scale, getCompositingOptimalScale(box.width, box.height));
    for (const std::string type : {"replace", "alpha", "multiband"})
    {
        const bool blended = type == "multiband";
        PanoramaMap map(width, height, blended ? scale : 0, blended ? 2 : 0);
        for (int k = 0; k < count; ++k)
            map.append(k, boxes[k]);
        std::filesystem::create_directories(output + type);
        for (int k = 0; k < count; ++k)
        {
            BoundingBox box;
            map.getBoundingBox(box, k);
            // Blended by the port's labels, so that these images can be compared if the labels are not equal.
            if (!processImage(map, sfm, type, folder, folder + "labels", output + type, image::EStorageDataType::Float, k, box, false, false))
                return 1;
        }
    }
}
