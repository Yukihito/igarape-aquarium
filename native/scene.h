#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include "gpu.h"

typedef struct {
    const uint8_t *canopy;
    size_t canopyBytes;
    void *state;
    const AquaVertex *vertices;
    size_t vertexBytes;
    const uint32_t *indices;
    size_t indexCount;
    size_t sandEnd;
    size_t opaqueEnd;
    size_t shellStart;
    size_t translucentStart;
    size_t tetraTailEnd;
    size_t reflectionStart, outerStart;
    size_t bubbleCount;
    const char *shader;
    const uint8_t *pigment;
    size_t pigmentWidth, pigmentHeight, pigmentLayers;
} AquaScene;
typedef struct {
    AquaFrame frame;
    AquaWaves waves;
    const AquaPose *poses;
    size_t poseBytes;
    const AquaShrimpRig *rigs;
    size_t rigBytes;
} AquaDraw;
// count == 0 for the overview. Otherwise fishKey is 1..3 for fish, 0 for shrimp.
typedef struct { uint32_t fishKey, number, count; } AquaSelection;
typedef struct { double cpuMS, gpuMS; uint64_t allocated; } AquaMeasurement;
typedef struct {
    uint32_t width, height;
    char model[128], gpu[128], os[128];
    AquaMeasurement frames[35];
} AquaBenchmark;
typedef struct { const uint8_t *data; size_t len; } AquaPng;
typedef struct { AquaPng concrete, zinc, plates, asphalt, silt, humus, bark, sprigs, danchi, cuticle, fallen; } AquaShoreImages;

#include "layout.h"

// Borrowed slices in out are valid until the next mutating call on state.
bool aqua_frame(void *state, double dt, float aspect, AquaDraw *out, size_t capacity);
AquaSelection aqua_selection(const void *state);
void aqua_focus_fish(void *state, uint32_t key);
void aqua_step_individual(void *state, bool next);
bool aqua_recording(const void *state);
void aqua_finish_recording(void *state);
bool aqua_mark(void *state);
bool aqua_white_light(const void *state);
void aqua_toggle_lighting(void *state);
uint32_t aqua_plant(const void *state);
void aqua_show_plant(void *state, uint32_t key);
bool aqua_ssao(const void *state);
void aqua_toggle_ssao(void *state);
uint32_t aqua_food_count(const void *state);
uint32_t aqua_feed(void *state);
bool aqua_feed_shrimp(void *state);
void aqua_focus_shrimp(void *state);
bool aqua_outside(const void *state);
void aqua_toggle_outside(void *state);
void aqua_pan(void *state, float x, float y);
void aqua_camera(void *state, float dx, float dy, float zoom, bool reset);
int aquarium_run(const AquaScene *scene, const char *snapshot, bool smoke, uint32_t samples, bool lightweight, AquaBenchmark *benchmark);
// Measure decoded differences only for the app's own 8-bit RGBA captures.
bool aqua_pixel_diff(const char *before, const char *after, uint64_t *pixels, uint8_t *maxDelta);
