"""D3D12 view inventory. The register belongs to the shader; the heap is packed separately.
Rows are (shader name, register, HLSL type, purpose). Only the first two views
are needed by the specimen viewer. A repeated UAV number is local to a root signature.
"""

MODEL = (
    ("pigment", "t0", "Texture2D", "Animal cuticle"),
    ("shadow", "t1", "Texture2D<float>", "Sun depth"),
)

DRAW = MODEL + (
    ("leavesMap", "t2", "Texture2D", "Foliage atlas"),
    ("silt", "t3", "Texture2D", "Sand"),
    ("asphalt", "t4", "Texture2D", "Pavement"),
    ("poleColor", "t5", "Texture2D", "Concrete"),
    ("humus", "t6", "Texture2D", "Forest floor"),
    ("barkColor", "t7", "Texture2D", "Bark"),
    ("siltDetail", "t8", "Texture2D", "Sand relief"),
    ("asphaltDetail", "t9", "Texture2D", "Pavement relief"),
    ("poleDetail", "t10", "Texture2D", "Concrete relief"),
    ("soilDetail", "t11", "Texture2D", "Forest floor relief"),
    ("barkDetail", "t12", "Texture2D", "Bark relief"),
    ("zinc", "t13", "Texture2D", "Hardware"),
    ("env_plates", "t14", "Texture2D", "Enamel signs"),
    ("flats", "t15", "Texture2D", "Housing blocks"),
    ("fallen", "t16", "Texture2D", "Leaf litter"),
    ("cracks", "t17", "Texture2D", "Pavement distance bounds"),
    ("bank", "t18", "Texture2D", "Baked indirect light"),
    ("micro", "t19", "Texture2DArray", "Fine surface relief"),
    ("dawn", "t20", "Texture2D", "Current sky"),
    ("nextSky", "t21", "Texture2D", "Following sky"),
    ("savedRoad", "t22", "Texture2DMS<float4,SCENE_SAMPLES>", "Cached road"),
    ("sceneColor", "t23", "Texture2D", "Resolved scene and height"),
    ("sceneZ", "t24", "Texture2D<float>", "Nearest depth"),
    ("mirror", "t25", "Texture2D", "Reflection"),
    ("branches", "t26", "Texture2D", "Grass and twig response"),
    ("slopes", "t27", "Texture2D", "Wave normals"),
    ("curvature", "t28", "Texture2D", "Caustics"),
    ("shoreMap", "t29", "Texture2D", "Shoreline distance"),
    ("waveTable", "t30", "StructuredBuffer<AquaWindPacket>", "Wave trains"),
    ("membraneMap", "t37", "Texture2D", "Fin transmission"),
    ("printMap", "t38", "Texture2D", "Trilobite tracks"),
    ("cloudField", "t39", "Texture3D", "Cloud noise used by sediment"),
    ("probes", "t40", "Texture3D", "Animal irradiance"),
    ("air", "t42", "Texture2D", "Sun shafts"),
    ("glow", "t43", "Texture2D", "Solar bloom"),
    ("lensImage", "t44", "Texture2D", "Image before depth blur"),
    ("wideSun", "t48", "Texture2D<float>", "Fixed street sun depth"),
    ("powerShadow", "t49", "Texture2D", "Distant line coverage"),
)

RESOLVE = (
    ("colorSamples", "t35", "Texture2DMS<float4,SCENE_SAMPLES>", "Scene samples"),
    ("zSamples", "t36", "Texture2DMS<float,SCENE_SAMPLES>", "Reversed depth samples"),
    ("sceneOut", "u0", "RWTexture2D<float4>", "Resolve colour"),
    ("nearestOut", "u1", "RWTexture2D<float>", "Resolve depth"),
)
TILE = (
    ("src", "t32", "Texture2D", "Previous albedo mip"),
    ("detailSrc", "t33", "Texture2D", "Previous detail mip"),
    ("albedoOut", "u2", "RWTexture2D<unorm float4>", "Next albedo mip"),
    ("detailOut", "u3", "RWTexture2D<unorm float4>", "Next detail mip"),
)
BAKE = (
    ("field", "t34", "Texture3D", "Cloud noise for integration"),
    ("boundsOut", "u4", "RWTexture2D<unorm float>", "Crack bounds"),
    ("noiseOut", "u5", "RWTexture3D<unorm float2>", "Cloud noise"),
)
DOME = (
    ("domeOut", "u6", "RWTexture2D<unorm float4>", "Rotating sky"),
)
WIND = (
    ("packetOut", "u7", "RWStructuredBuffer<AquaWindPacket>", "Wind packet preparation"),
    ("gridOut", "u0", "RWTexture2D<float4>", "Plants, water slope or reduced mip"),
    ("curvatureOut", "u1", "RWTexture2D<float4>", "Water curvature"),
    ("mirrorSource", "t31", "Texture2D", "Mirror or bloom mip"),
)
DIRECT = (
    ("cullBoxes", "t46", "StructuredBuffer<float4>", "Static bounds or pose ID"),
    ("cullJobs", "t47", "StructuredBuffer<uint4>", "Per-view mesh intervals"),
    ("cullArgs", "u0", "RWStructuredBuffer<uint>", "DrawIndexed counts and arguments"),
    ("marks", "t41", "StructuredBuffer<AquaImprint>", "Track instances"),
    ("eye", "t45", "StructuredBuffer<float4>", "Accepted exposure"),
    ("historyBuffer", "u0", "RWStructuredBuffer<float4>", "Exposure update"),
)
PROBE = ("verifiedRows", "u0", "RWStructuredBuffer<float4>", "Offline packet readback")
MODEL_SAMPLERS = (
    ("skin", "s0", "SamplerState", "Cuticle"),
    ("pcf", "s1", "SamplerComparisonState", "Shadow test"),
)
STREET_SAMPLERS = (
    ("groundTile", "s2", "SamplerState", "Repeating ground"),
    ("edgeSampler", "s3", "SamplerState", "Clamped images"),
    ("volumeSampler", "s4", "SamplerState", "Cloud volume"),
    ("waterSampler", "s5", "SamplerState", "Wave grid and mip filters"),
    ("nearestLens", "s6", "SamplerState", "Depth and metering"),
    ("darkBorder", "s7", "SamplerState", "Bloom border"),
)
SAMPLERS = MODEL_SAMPLERS + STREET_SAMPLERS
BUFFERS = (
    ("Model", "b0", "cbuffer", "Camera and articulated poses"),
    ("Bake", "b1", "cbuffer", "Cloud time, row and bark flag"),
    ("Contacts", "b2", "cbuffer", "Contact waves"),
    ("Bed", "b3", "cbuffer", "Bed shadows and tracks"),
    ("Optics", "b4", "cbuffer", "Lens options"),
    ("Meter", "b5", "cbuffer", "Exposure history selection"),
)
# The DXR transform and traversal have separate entry points, sharing one root.
RAY = (
    ("mesh", "t100", "StructuredBuffer<AquaVertex>", "Original vertex attributes"),
    ("faces", "t101", "StructuredBuffer<uint>", "Triangle indices and moving vertex IDs"),
    ("posed", "t102", "StructuredBuffer<float3>", "Animated positions"),
    ("world", "t103", "RaytracingAccelerationStructure", "Top-level scene"),
    ("hits", "u0", "RWStructuredBuffer<uint2>", "Hit records or pose output"),
    ("CameraSize", "b13", "cbuffer", "Image dimensions or moving vertex interval"),
)
VIEWS = RAY + DRAW + RESOLVE + TILE + BAKE + DOME + WIND + DIRECT + SAMPLERS + BUFFERS + (PROBE,)


def names(rows):
    return tuple(row[0] for row in rows)


# Each row in a table is contiguous in the heap. Register gaps split ranges.
TABLES = {
    "exhibit": names(MODEL),
    "street": names(DRAW),
    "samples": names(RESOLVE),
    "tileInput": ("src", "detailSrc"),
    "tileOutput": ("albedoOut", "detailOut"),
    "cloud": ("field",),
    "bounds": ("boundsOut",),
    "noise": ("noiseOut",),
    "sky": ("domeOut",),
    "packet": ("packetOut",),
    "waves": ("shoreMap", "waveTable"),
    "grid": ("gridOut",),
    "mip": ("mirrorSource",),
    "curve": ("curvatureOut",),
    "exposure": ("sceneColor", "sceneZ", "mirror"),
    "windField": ("branches",),
    "leafAtlas": ("leavesMap",),
    "readback": ("verifiedRows",),
}
# Parameters in call order. Non-table names are direct bindings.
ROOTS = {
    "specimen": ("Model", "exhibit"),
    "draw": ("Model", "street", "Contacts", "Bed", "marks", "Optics", "eye"),
    "resolve": ("samples",),
    "bake": ("tileInput", "tileOutput", "cloud", "bounds", "noise", "sky", "Bake"),
    "wind": ("Model", "packet", "waves", "grid", "mip", "curve", "Contacts"),
    "meter": ("Model", "exposure", "historyBuffer", "Meter"),
    "cull": ("Model", "cullBoxes", "cullJobs", "cullArgs"),
    "ray": ("Model", "CameraSize", "mesh", "faces", "posed", "world", "hits", "windField", "leafAtlas"),
    "probe": ("Model", "Contacts", "Bed", "readback"),
}
ROOTS["reflection"] = ROOTS["draw"] + ("mesh", "faces", "world", "CameraSize", "mip")
CONSTANTS = {"CameraSize": 3, "Bake": 6, "Optics": 4, "Meter": 4}
VISIBILITY = {"marks": "VERTEX", "eye": "PIXEL", "exhibit": "PIXEL"}

# Different dispatches can bind different heap locations to the same table.
# Mips keep both views alive until the last dispatch finishes.
TILE_LEVELS, SKY_COUNT, MIRROR_LEVELS, SUN_LEVELS = 16, 3, 4, 6
# Every entry is one heap slot. The two grid outputs are bound separately
# for plant and wave dispatches. A mip's source and output stay live together.
MIP_PAIR = ("mirrorSource", "gridOut")
HEAP = (names(DRAW + RESOLVE) + names(TILE) * TILE_LEVELS
        + names(BAKE) + names(DOME) * SKY_COUNT
        + ("packetOut", "gridOut", "gridOut", "curvatureOut")
        + MIP_PAIR * (MIRROR_LEVELS + SUN_LEVELS - 2))
RTV = ("world", "display", "road", "mirror", "membranes", "tracks", "glow", "shafts", "film")
DSV = ("shadow", "world", "mirror", "wideSun")
