#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include "gpu.h"
typedef struct { const uint8_t *data; size_t len; } AquaRawMap;

typedef struct {
    const uint8_t *canopy;
    size_t canopyBytes;
    AquaRawMap ambient;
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
typedef struct { AquaPng concrete, zinc, plates, asphalt, silt, humus, bark, sprigs, danchi, cuticle, fallen, canopy; AquaRawMap probes, relief, powerShadow; } AquaShoreImages;

// The host owns the fixed-size result. Upload its fields separately, never
// the entire packet. Only plumes[0..plumeCount) are active.
enum { AquaShorePoses = 51 };
typedef struct {
    AquaFrame frame;
    AquaPose poses[AquaShorePoses];
    AquaFeet feet;
    AquaPlates plates;
} AquaModelDraw;
typedef struct {
    AquaModelDraw model;
    AquaWaves waves;
    AquaWake wakes[AquaSwimWakes];
    AquaSwimmerShadow shadows[AquaSwimWakes];
    AquaPlume plumes[AquaSiltCapacity];
    size_t plumeCount;
} AquaShoreDraw;
typedef struct {
    AquaFloat4 patches[AquaCrawlers];
    const AquaImprint *imprints;
    size_t imprintCount;
} AquaTracks;
typedef struct {
    size_t foliageStart, pavementStart, detailsStart, animalsStart, translucentStart, end;
} AquaShoreRanges;
typedef size_t AquaIndexSpan[2]; // [start, end) in uint32_t indices
typedef struct { const AquaIndexSpan *spans; size_t spanCount; } AquaVisible;

typedef enum { AquaViewShadow=0, AquaViewMirror=1, AquaViewWorld=2 } AquaView;

#include "layout.h"

// Synchronous on the main thread. Supply a live exclusive state and a
// separate, aligned output with capacityBytes == sizeof(*out). On false,
// no output was written and no simulation time was consumed.
bool shore_tick(void *state, float dt, float aspect, AquaShoreDraw *out, size_t capacityBytes);
bool specimen_frame(void *state, float dt, float aspect, AquaModelDraw *out, size_t capacityBytes);

// Element counts, not byte lengths. Empty slices have NULL data. Consume
// before ANY other callback on state. Never retain a borrowed pointer for
// GPU execution. Neither query changes a previously returned frame.
bool shore_tracks(void *state, AquaTracks *out, size_t capacityBytes);
bool shore_visible(void *state, const AquaFrame *frame, uint32_t pass, size_t start, size_t end,
                   AquaVisible *out, size_t capacityBytes);
// Publish the tap/inspection camera only after the whole frame encodes.
void shore_accept_view(void *state);
bool shore_event(void *, uint32_t, float, float);
bool shore_can_resume(const void *);
bool shore_effect_enabled(const void *, uint32_t);
float shore_focus_mix(const void *);
float shore_focus_distance(const void *);
uint32_t specimen_species(const void *);
bool specimen_ivory(const void *);
bool specimen_event(void *, uint32_t, float, float, float, float);

int shore_run(void *state, const char *shader, const AquaVertex *vertices, size_t vertexCount,
              const uint32_t *indices, const AquaShoreRanges *ranges, const AquaShoreImages *images,
              const uint8_t *line, size_t width, size_t height,
              const uint8_t *bounce, size_t bounceBytes, const char *path, void *recorder);
bool specimen_landmarks(const char *source, const AquaModelDraw *model, const AquaVertex *points,
                        size_t count, float *out, size_t floats);
int specimen_run(void *state, const char *shader, const AquaVertex *vertices, size_t vertexBytes,
                 const uint32_t *indices, const AquaShoreRanges *ranges, const AquaPng *texture,
                 const char *path, void *recorder);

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
