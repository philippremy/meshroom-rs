// Upstream's side of baseline/compare_hdr.py: every stage of its HDR library on images of raw
// floats. The port's side is crates/av-hdr/examples/hdr_stages.rs, which writes the same files.

#include <aliceVision/hdr/DebevecCalibrate.hpp>
#include <aliceVision/hdr/GrossbergCalibrate.hpp>
#include <aliceVision/hdr/LaguerreBACalibration.hpp>
#include <aliceVision/hdr/hdrMerge.hpp>
#include <aliceVision/hdr/sampling.hpp>

#include <fstream>
#include <string>

using namespace aliceVision;
using namespace aliceVision::hdr;
using Img = image::Image<image::RGBfColor>;

static int width, height;

namespace aliceVision::image {
void readImage(const std::string& path, Img& out, const ImageReadOptions&)
{
    out.resize(width, height);
    std::ifstream file(path, std::ios::binary);
    file.read((char*)out.data(), std::streamsize(width) * height * 12);
    if (!file)
        throw std::runtime_error("cannot read " + path);
}
}

static void save(const std::string& path, const std::vector<ImageSample>& samples)
{
    std::ofstream file(path, std::ios::binary);
    const std::size_t size = samples.size();
    file.write((const char*)&size, sizeof(size));
    for (const ImageSample& sample : samples)
        file << sample;
}

static void save(const std::string& path, const rgbCurve& curve)
{
    std::ofstream file(path, std::ios::binary);
    for (int c = 0; c < 3; ++c)
        file.write((const char*)curve.getCurve(c).data(), curve.getSize() * 4);
}

static void save(const std::string& path, const Img& image)
{
    std::ofstream(path, std::ios::binary).write((const char*)image.data(), std::streamsize(width) * height * 12);
}

int main(int argc, char** argv)
{
    const std::string folder = std::string(argv[2]) + "/", output = std::string(argv[3]) + "/";
    width = std::stoi(argv[4]);
    height = std::stoi(argv[5]);
    std::vector<double> times;
    for (int i = 6; i < argc; ++i)
        times.push_back(std::stod(argv[i]));
    const std::size_t quantization = 1024;

    Sampling sampling;
    std::vector<std::vector<ImageSample>> samples(2), used(2);
    std::vector<std::vector<double>> groupedTimes(2, times);
    std::vector<Img> images(times.size());
    for (int group = 0; group < 2; ++group)
    {
        std::vector<std::string> paths;
        std::vector<IndexT> views;
        for (std::size_t k = 0; k < times.size(); ++k)
        {
            paths.push_back(folder + std::to_string(group) + "_" + std::to_string(k) + ".raw");
            views.push_back(group * 100 + k);
            if (group == 0)
                image::readImage(paths.back(), images[k], {});
        }
        std::vector<ImageSample> grid;
        Sampling::extractSamplesFromImages(samples[group], paths, views, times, width, height, quantization, {}, Sampling::Params{}, false);
        Sampling::extractSamplesFromImages(grid, paths, views, times, width, height, quantization, {}, Sampling::Params{}, true);
        save(output + "even_" + std::to_string(group) + ".dat", samples[group]);
        save(output + "grid_" + std::to_string(group) + ".dat", grid);
        sampling.analyzeSource(samples[group], quantization, group);
    }
    sampling.filter(60000);
    for (int group = 0; group < 2; ++group)
    {
        sampling.extractUsefulSamples(used[group], samples[group], group);
        save(output + "used_" + std::to_string(group) + ".dat", used[group]);
    }

    rgbCurve triangle(quantization), response(quantization), linear(quantization);
    triangle.setTriangular();
    DebevecCalibrate().process(used, groupedTimes, quantization, triangle, quantization, response);
    response.exponential();
    response.scale();
    save(output + "debevec.curve", response);
    GrossbergCalibrate(5).process(used, groupedTimes, quantization, response);
    save(output + "grossberg.curve", response);
    // Upstream looks the exposures up in single precision, and only finds those it holds.
    std::vector<std::vector<double>> rounded = groupedTimes;
    for (auto& group : rounded)
        for (double& time : group)
            time = float(time);
    LaguerreBACalibration().process(used, rounded, quantization, false, response);
    save(output + "laguerre.curve", response);
    linear.setLinear();
    save(output + "linear.curve", linear);

    for (const std::string name : {"gaussian", "triangle", "plateau"})
    {
        rgbCurve weight(quantization);
        weight.setFunction(EFunctionType_stringToEnum(name));
        save(output + name + ".curve", weight);
        for (std::size_t reference = 0; reference < times.size(); ++reference)
        {
            MergingParams params;
            params.targetCameraExposure = times[reference];
            params.refImageIndex = reference;
            params.computeLightMasks = true;
            Img radiance, low, high, noMid;
            hdrMerge merge;
            merge.process(images, times, weight, linear, radiance, low, high, noMid, params);
            const std::string start = output + name + "_" + std::to_string(reference) + "_";
            save(start + "radiance.image", radiance);
            save(start + "low.image", low);
            save(start + "high.image", high);
            save(start + "nomid.image", noMid);
            merge.postProcessHighlight(images, times, weight, linear, radiance, times[reference], 0.7f, 120000.f);
            save(start + "highlights.image", radiance);
        }
    }
}
