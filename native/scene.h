#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

typedef struct {
    void *state;
    const void *vertices;
    size_t vertexBytes;
    const uint32_t *indices;
    size_t indexCount;
    size_t shellStart;
    size_t translucentStart;
    size_t poseBytes;
    const char *shader;
    const uint8_t *pigment;
    size_t pigmentWidth, pigmentHeight, pigmentLayers;
} AquaScene;
typedef struct { float values[28]; float focus[4]; float legs[24][4][4]; float feeding[4][2][4]; } AquaFrame;
const void *aqua_frame(void *state, double dt, float aspect, AquaFrame *out);
typedef struct { uint32_t species, number, count; } AquaFishSelection;
AquaFishSelection aqua_fish_selection(const void *state);
void aqua_focus_fish(void *state, uint32_t key);
void aqua_step_fish(void *state, bool next);
bool aqua_recording(const void *state);
void aqua_finish_recording(void *state);
bool aqua_mark(void *state);
bool aqua_ssao(const void *state);
void aqua_toggle_ssao(void *state);
uint32_t aqua_food_count(const void *state);
uint32_t aqua_feed(void *state);
bool aqua_feed_shrimp(void *state);
void aqua_focus_shrimp(void *state);
void aqua_camera(void *state, float dx, float dy, float zoom, bool reset);
int aquarium_run(const AquaScene *scene, const char *snapshot, bool smoke, bool ssao);
