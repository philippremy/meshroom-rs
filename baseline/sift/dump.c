/* Runs upstream's VLFeat as AliceVision's SIFT describers do and writes every stage, for
 * comparison with crates/av-features/examples/sift_dump.rs, which writes the same.
 *
 *   dump <width> <height> <image.f32> <out> <first octave> <levels> <peak> <edge>
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vl/covdet.h"
#include "vl/imopv.h"
#include "vl/sift.h"

#define MAX_PATCH_DUMPS 100

/* Sets up VLFeat's allocator; upstream calls it before using the library. */
void vl_constructor(void);

static FILE *out;

typedef struct {
    char *data;
    size_t size, capacity;
} Section;

static void append(Section *section, const void *data, size_t size)
{
    if (section->size + size > section->capacity) {
        section->capacity = 2 * (section->size + size);
        section->data = realloc(section->data, section->capacity);
    }
    memcpy(section->data + section->size, data, size);
    section->size += size;
}

static void write_section(const char *name, Section *section)
{
    char header[16] = {0};
    uint64_t size = section->size;
    strncpy(header, name, sizeof header - 1);
    fwrite(header, 1, sizeof header, out);
    fwrite(&size, sizeof size, 1, out);
    fwrite(section->data, 1, section->size, out);
    free(section->data);
    *section = (Section){0};
}

static void dump_features(const char *name, VlCovDet *covdet, int oriented)
{
    Section section = {0};
    VlCovDetFeature const *features = vl_covdet_get_features(covdet);
    for (vl_size i = 0; i < vl_covdet_get_num_features(covdet); ++i) {
        VlCovDetFeature const *f = &features[i];
        float values[10] = {f->frame.x,   f->frame.y,   f->frame.a11, f->frame.a12,
                            f->frame.a21, f->frame.a22, f->sigma,     f->peakScore,
                            f->edgeScore, f->orientationScore};
        append(&section, values, (oriented ? 10 : 9) * sizeof(float));
    }
    write_section(name, &section);
}

static void dsp_sift(float const *image, int width, int height, int first_octave, int levels,
                     double peak, double edge)
{
    VlCovDet *covdet = vl_covdet_new(VL_COVDET_METHOD_DOG);
    vl_covdet_set_first_octave(covdet, first_octave);
    vl_covdet_set_octave_resolution(covdet, levels);
    vl_covdet_set_peak_threshold(covdet, peak);
    vl_covdet_set_edge_threshold(covdet, edge);
    vl_covdet_put_image(covdet, image, width, height);
    vl_covdet_detect(covdet);
    dump_features("detected", covdet, 0);
    vl_covdet_drop_features_outside(covdet, 2.0);
    dump_features("inside", covdet, 0);

    VlCovDetBuffer buffer;
    vl_covdetbuffer_init(&buffer);
    vl_covdet_extract_orientations(covdet, &buffer);
    dump_features("oriented", covdet, 1);

    enum { RESOLUTION = 15, SIDE = 2 * RESOLUTION + 1 };
    double const extent = 7.5;
    double const sigma = 7.5 / (3.0 * (4 + 1) / 2) / (7.5 / RESOLUTION);
    double const scales[] = {1.0 / 6.0, 1.0, 3.0};
    VlSiftFilt *sift = vl_sift_new(16, 16, 1, levels, 0);
    static float patch[SIDE * SIDE], gradient[2 * SIDE * SIDE];
    float descriptor[128];
    Section patches = {0}, gradients = {0}, descriptors = {0};
    VlCovDetFeature const *features = vl_covdet_get_features(covdet);
    for (vl_size i = 0; i < vl_covdet_get_num_features(covdet); ++i) {
        for (int s = 0; s < 3; ++s) {
            VlFrameOrientedEllipse frame = features[i].frame;
            frame.a11 *= scales[s];
            frame.a12 *= scales[s];
            frame.a21 *= scales[s];
            frame.a22 *= scales[s];
            vl_covdet_extract_patch_for_frame(covdet, patch, RESOLUTION, &buffer, extent, 1.0,
                                              frame);
            vl_imgradient_polar_f(gradient, gradient + 1, 2, 2 * SIDE, patch, SIDE, SIDE, SIDE);
            memset(descriptor, 0, sizeof descriptor);
            vl_sift_calc_raw_descriptor(sift, gradient, descriptor, SIDE, SIDE, RESOLUTION,
                                        RESOLUTION, sigma, 0);
            if (i < MAX_PATCH_DUMPS) {
                append(&patches, patch, sizeof patch);
                append(&gradients, gradient, sizeof gradient);
            }
            append(&descriptors, descriptor, sizeof descriptor);
        }
    }
    write_section("patches", &patches);
    write_section("gradients", &gradients);
    write_section("dsp_descriptors", &descriptors);
    vl_sift_delete(sift);
    vl_covdetbuffer_clear(&buffer);
    vl_covdet_delete(covdet);
}

static void plain_sift(float const *image, int width, int height, int first_octave, int levels,
                       double peak, double edge)
{
    VlSiftFilt *sift = vl_sift_new(width, height, -1, levels, first_octave);
    vl_sift_set_edge_thresh(sift, edge);
    vl_sift_set_peak_thresh(sift, peak);
    Section keypoints = {0}, angles = {0}, descriptors = {0};
    int status = vl_sift_process_first_octave(sift, image);
    while (status == VL_ERR_OK) {
        vl_sift_detect(sift);
        VlSiftKeypoint const *keys = vl_sift_get_keypoints(sift);
        for (int i = 0; i < vl_sift_get_nkeypoints(sift); ++i) {
            VlSiftKeypoint const *k = &keys[i];
            int32_t ints[4] = {k->o, k->ix, k->iy, k->is};
            float floats[5] = {k->x, k->y, k->s, k->sigma, k->peak_value};
            append(&keypoints, ints, sizeof ints);
            append(&keypoints, floats, sizeof floats);

            double found[4];
            uint64_t count = vl_sift_calc_keypoint_orientations(sift, found, k);
            append(&angles, &count, sizeof count);
            append(&angles, found, count * sizeof(double));
            for (uint64_t a = 0; a < count; ++a) {
                float descriptor[128];
                memset(descriptor, 0, sizeof descriptor);
                vl_sift_calc_keypoint_descriptor(sift, descriptor, k, found[a]);
                append(&descriptors, descriptor, sizeof descriptor);
            }
        }
        status = vl_sift_process_next_octave(sift);
    }
    write_section("keypoints", &keypoints);
    write_section("angles", &angles);
    write_section("descriptors", &descriptors);
    vl_sift_delete(sift);
}

int main(int argc, char **argv)
{
    if (argc != 9) {
        fprintf(stderr, "usage: dump <width> <height> <image.f32> <out> <first octave> "
                        "<levels> <peak> <edge>\n");
        return 2;
    }
    int const width = atoi(argv[1]), height = atoi(argv[2]);
    int const first_octave = atoi(argv[5]), levels = atoi(argv[6]);
    double const peak = atof(argv[7]), edge = atof(argv[8]);
    vl_constructor();
    float *image = malloc(sizeof(float) * width * height);
    FILE *in = fopen(argv[3], "rb");
    if (!in || fread(image, sizeof(float), (size_t)width * height, in) != (size_t)width * height) {
        fprintf(stderr, "cannot read %s\n", argv[3]);
        return 1;
    }
    fclose(in);
    out = fopen(argv[4], "wb");
    if (!out) {
        fprintf(stderr, "cannot write %s\n", argv[4]);
        return 1;
    }
    dsp_sift(image, width, height, first_octave, levels, peak, edge);
    plain_sift(image, width, height, first_octave, levels, peak, edge);
    fclose(out);
    free(image);
    return 0;
}
