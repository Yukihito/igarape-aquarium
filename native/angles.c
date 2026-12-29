#include <math.h>

// Use the SDK's inline wrapper so the compiler handles the platform ABI.
void aqua_sin_cos(float angle, float *sine, float *cosine) {
    __sincosf(angle, sine, cosine);
}
