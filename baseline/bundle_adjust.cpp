// Runs one bundle adjustment of upstream AliceVision on a scene, as sfmExpanding sets it up, and
// reports every iteration of Ceres. It is the reference for the port's solver; see
// compare_bundle_adjustment.py, which builds and runs it.
//
// bundle_adjust <input> <output> <threads> [<jacobian dump or -> [<iterations>]]

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <memory>
#include <string>
#include <vector>

#include <ceres/ceres.h>

#include <aliceVision/sfmData/SfMData.hpp>
#include <aliceVision/sfmDataIO/sfmDataIO.hpp>

// Upstream only offers the whole adjustment. The steps of it are needed to see the iterations.
#define private public
#include <aliceVision/sfm/bundle/BundleAdjustmentCeres.hpp>
#undef private

using namespace aliceVision;
using aliceVision::sfm::BundleAdjustment;
using aliceVision::sfm::BundleAdjustmentCeres;

namespace {

template<class T>
void write(std::FILE* file, const std::vector<T>& values)
{
    std::fwrite(values.data(), sizeof(T), values.size(), file);
}

/// The corrected residuals and their Jacobian, with residual and parameter blocks in an order
/// that the port can follow: landmarks by ID and their observations by view ID; poses,
/// intrinsics, distortions, then landmarks.
void dump(const char* path, const sfmData::SfMData& scene, BundleAdjustmentCeres& adjuster, ceres::Problem& problem,
          const std::vector<ceres::ResidualBlockId>& created)
{
    std::map<std::pair<IndexT, IndexT>, ceres::ResidualBlockId> sorted;
    std::size_t index = 0;
    for (const auto& [landmarkId, landmark] : scene.getLandmarks())
        for (const auto& [viewId, observation] : landmark.getObservations())
            sorted[{landmarkId, viewId}] = created.at(index++);

    ceres::Problem::EvaluateOptions options;
    for (const auto& [key, block] : sorted)
        options.residual_blocks.push_back(block);
    const auto add = [&](double* block) {
        if (!problem.IsParameterBlockConstant(block))
            options.parameter_blocks.push_back(block);
    };
    for (auto& [id, block] : adjuster._posesBlocks)
        add(block.data());
    for (auto& [id, block] : adjuster._intrinsicsBlocks)
        add(block.data());
    for (auto& [id, block] : adjuster._distortionsBlocks)
        add(block.data());
    for (auto& [id, block] : adjuster._landmarksBlocks)
        add(block.data());

    double cost = 0.0;
    std::vector<double> residuals;
    ceres::CRSMatrix jacobian;
    problem.Evaluate(options, &cost, &residuals, nullptr, &jacobian);

    std::FILE* file = std::fopen(path, "wb");
    const std::vector<std::uint64_t> header = {static_cast<std::uint64_t>(jacobian.num_rows),
                                               static_cast<std::uint64_t>(jacobian.num_cols),
                                               jacobian.values.size()};
    write(file, header);
    write(file, jacobian.rows);
    write(file, jacobian.cols);
    write(file, jacobian.values);
    write(file, residuals);
    std::fclose(file);
}

}  // namespace

int main(int argc, char** argv)
{
    if (argc < 4)
    {
        std::fprintf(stderr, "usage: bundle_adjust <input> <output> <threads> [<jacobian dump or -> [<iterations>]]\n");
        return 1;
    }

    sfmData::SfMData scene;
    if (!sfmDataIO::load(scene, argv[1], sfmDataIO::ESfMData::ALL))
        return 1;

    // As SfmBundle builds them, with sfmExpanding's defaults.
    BundleAdjustmentCeres::CeresOptions options(false, true, argc > 5 ? std::atoi(argv[5]) : 50, 16.0);
    options.nbThreads = std::atoi(argv[3]);
    options.setSparseBA();
    BundleAdjustmentCeres adjuster(options, 3);
    const auto refine = BundleAdjustment::ERefineOptions(BundleAdjustment::REFINE_ROTATION | BundleAdjustment::REFINE_CENTER
                                                         | BundleAdjustment::REFINE_STRUCTURE | BundleAdjustment::REFINE_INTRINSICS_ALL);

    ceres::Problem::Options problemOptions;
    // A C-style cast, as the base class is private.
    problemOptions.evaluation_callback = (ceres::EvaluationCallback*)&adjuster;
    ceres::Problem problem(problemOptions);
    std::vector<ceres::ResidualBlockId> landmarkBlocks, temporalBlocks;
    adjuster.createProblem(scene, refine, problem, landmarkBlocks, temporalBlocks);

    if (argc > 4 && std::string(argv[4]) != "-")
        dump(argv[4], scene, adjuster, problem, landmarkBlocks);

    ceres::Solver::Options solverOptions;
    adjuster.setSolverOptions(solverOptions);
    solverOptions.minimizer_progress_to_stdout = false;
    ceres::Solver::Summary summary;
    ceres::Solve(solverOptions, &problem, &summary);

    for (const auto& it : summary.iterations)
    {
        std::printf("iteration %d cost %.17g change %.17g gradient %.17g step %.17g quality %.17g radius %.17g valid %d successful %d\n",
                    it.iteration, it.cost, it.cost_change, it.gradient_max_norm, it.step_norm, it.relative_decrease,
                    it.trust_region_radius, int(it.step_is_valid), int(it.step_is_successful));
    }
    std::printf("termination %s: %s\n", ceres::TerminationTypeToString(summary.termination_type), summary.message.c_str());
    std::printf("residuals %d initial %.17g final %.17g seconds %.3f jacobian %.3f residual %.3f linear %.3f search %.3f\n",
                summary.num_residuals, summary.initial_cost, summary.final_cost, summary.total_time_in_seconds,
                summary.jacobian_evaluation_time_in_seconds, summary.residual_evaluation_time_in_seconds,
                summary.linear_solver_time_in_seconds, summary.line_search_total_time_in_seconds);

    adjuster.updateFromSolution(scene, refine);
    return sfmDataIO::save(scene, argv[2], sfmDataIO::ESfMData::ALL) ? 0 : 1;
}
