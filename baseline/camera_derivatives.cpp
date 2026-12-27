// The residual of one observation and its derivatives from upstream's CostIntrinsicsProject. A
// line of the input is one of baseline/camera_project.cpp's (the pixel is the observation)
// with the observation's scale at its end; the output is the 2 residuals, then the derivatives by
// the intrinsics, the distortion and the point, row after row. The port's side is
// crates/av-sfm/examples/camera_derivatives.rs; see compare_derivatives.py.

#include <aliceVision/camera/camera.hpp>
#include <aliceVision/camera/Equidistant.hpp>
#include <aliceVision/camera/Equirectangular.hpp>
#include <aliceVision/camera/Pinhole.hpp>
#include <aliceVision/sfm/bundle/costfunctions/intrinsicsProject.hpp>

#include <cstdio>
#include <iostream>
#include <sstream>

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
        double sensorWidth, sensorHeight, sx, sy, ox, oy, uox, uoy, ratio, radius;
        int desqueezed;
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
        double point[3], px, py, scale;
        in >> point[0] >> point[1] >> point[2] >> px >> py >> scale;
        if (!in)
        {
            std::fprintf(stderr, "bad line: %s\n", line.c_str());
            return 1;
        }

        std::shared_ptr<Distortion> distortion;
        if (distortionName != "none")
        {
            distortion = createDistortion(EDISTORTION_stringToEnum(distortionName));
            distortion->setParameters(d);
        }
        std::shared_ptr<Undistortion> undistortion;
        if (undistortionName != "none")
        {
            undistortion = createUndistortion(EUNDISTORTION_stringToEnum(undistortionName), width, height);
            undistortion->setParameters(u);
            undistortion->setOffset({uox, uoy});
            undistortion->setPixelAspectRatio(ratio);
            undistortion->setDesqueezed(desqueezed != 0);
        }
        std::shared_ptr<IntrinsicScaleOffset> camera;
        if (model == "pinhole")
            camera = std::make_shared<Pinhole>(width, height, sx, sy, ox, oy, distortion, undistortion);
        else if (model == "equidistant")
        {
            const auto fisheye = std::make_shared<Equidistant>(width, height, sx, ox, oy, distortion);
            fisheye->setCircleRadius(radius);
            camera = fisheye;
        }
        else
            camera = std::make_shared<Equirectangular>(width, height, sx, sy, ox, oy);
        camera->setSensorWidth(sensorWidth);
        camera->setSensorHeight(sensorHeight);

        const sfmData::Observation observation(Vec2(px, py), 0, scale);
        const sfm::CostIntrinsicsProject cost(observation, camera);
        const std::vector<double> own = camera->getParameters();
        const std::vector<double> bent = d.empty() ? std::vector<double>{0.0} : d;
        const double* parameters[3] = {own.data(), bent.data(), point};
        double residuals[2];
        std::vector<double> a(2 * own.size()), b(2 * bent.size()), c(6);
        double* jacobians[3] = {a.data(), b.data(), c.data()};
        cost.Evaluate(parameters, residuals, jacobians);
        std::printf("%.17g %.17g", residuals[0], residuals[1]);
        for (const auto& block : {a, b, c})
            for (const double value : block)
                std::printf(" %.17g", value);
        std::printf("\n");
    }
}
