// Projects points and back-projects pixels with upstream's camera models. Each line of the input
// is one camera, one point in its frame and one pixel:
//
//   model distortion undistortion  width height sensorWidth sensorHeight  sx sy ox oy
//   uox uoy pixelAspectRatio desqueezed circleRadius  n d...  m u...  X Y Z  U V
//
// and gives `px py rx ry rz`: the point's pixel and the pixel's ray. The port's side is
// crates/av-camera/examples/project.rs; see compare_projection.py.

#include <aliceVision/camera/camera.hpp>
#include <aliceVision/camera/Equidistant.hpp>
#include <aliceVision/camera/Equirectangular.hpp>
#include <aliceVision/camera/Pinhole.hpp>

#include <cstdio>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

using namespace aliceVision;
using namespace aliceVision::camera;

int main()
{
    std::string line;
    while (std::getline(std::cin, line))
    {
        std::istringstream in(line);
        std::string model, distortionName, undistortionName;
        in >> model >> distortionName >> undistortionName;
        unsigned int width, height;
        double sensorWidth, sensorHeight, sx, sy, ox, oy, uox, uoy, ratio;
        int desqueezed;
        double radius;
        in >> width >> height >> sensorWidth >> sensorHeight >> sx >> sy >> ox >> oy >> uox >> uoy >> ratio >> desqueezed >> radius;
        const auto list = [&in]() {
            std::size_t count = 0;
            in >> count;
            std::vector<double> values(count);
            for (double& value : values)
                in >> value;
            return values;
        };
        const std::vector<double> d = list();
        const std::vector<double> u = list();
        double x, y, z, px, py;
        in >> x >> y >> z >> px >> py;
        if (!in)
        {
            std::fprintf(stderr, "bad line: %s\n", line.c_str());
            return 1;
        }

        const auto distortion =
          distortionName == "none" ? nullptr : createDistortion(EDISTORTION_stringToEnum(distortionName));
        const auto undistortion = undistortionName == "none"
                                    ? nullptr
                                    : createUndistortion(EUNDISTORTION_stringToEnum(undistortionName), width, height);
        std::shared_ptr<IntrinsicScaleOffsetDisto> distorted;
        std::shared_ptr<IntrinsicScaleOffset> camera;
        if (model == "pinhole")
            camera = distorted = std::make_shared<Pinhole>(width, height, sx, sy, ox, oy, distortion, undistortion);
        else if (model == "equidistant")
            camera = distorted = std::make_shared<Equidistant>(width, height, sx, ox, oy, radius, distortion);
        else
            camera = std::make_shared<Equirectangular>(width, height, sx, sy, ox, oy);
        camera->setSensorWidth(sensorWidth);
        camera->setSensorHeight(sensorHeight);
        camera->setScale(Vec2(sx, sy));
        if (distortion)
            distorted->setDistortionParams(d);
        if (undistortion)
        {
            undistortion->setParameters(u);
            undistortion->setOffset(Vec2(uox, uoy));
            undistortion->setPixelAspectRatio(ratio);
            undistortion->setDesqueezed(desqueezed != 0);
        }

        const Vec2 seen = camera->project(Vec4(x, y, z, 1.0), true);
        const Vec3 ray = camera->toUnitSphere(camera->removeDistortion(camera->ima2cam(Vec2(px, py))));
        std::printf("%.17g %.17g %.17g %.17g %.17g\n", seen.x(), seen.y(), ray.x(), ray.y(), ray.z());
    }
    return 0;
}
