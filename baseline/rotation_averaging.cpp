// Upstream's side of baseline/compare_rotation_averaging.py: its L2 rotation averaging, with the
// refinement, on relations read from a file. The port's is crates/av-multiview/examples/rotation_averaging.rs.

#include <aliceVision/multiview/rotationAveraging/l2.hpp>

#include <cstdio>
#include <fstream>

using namespace aliceVision;
using namespace aliceVision::rotationAveraging;

int main(int, char** argv)
{
    std::ifstream file(argv[1]);
    RelativeRotations relations;
    RelativeRotation relation;
    std::size_t count = 0;
    while (file >> relation.i >> relation.j >> relation.weight)
    {
        for (int k = 0; k < 9; ++k)
            file >> relation.Rij(k / 3, k % 3);
        relations.push_back(relation);
        count = std::max<std::size_t>(count, std::max(relation.i, relation.j) + 1);
    }
    std::vector<Mat3> rotations;
    if (!l2::L2RotationAveraging(count, relations, rotations) || !l2::L2RotationAveraging_Refine(relations, rotations))
        return 1;
    const Mat3 first = rotations[0].transpose();
    for (std::size_t i = 0; i < count; ++i)
    {
        const Mat3 rotation = rotations[i] * first;
        std::printf("%zu", i);
        for (int k = 0; k < 9; ++k)
            std::printf(" %.17g", rotation(k / 3, k % 3));
        std::printf("\n");
    }
}
