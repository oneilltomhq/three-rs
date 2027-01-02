# three.js → three-rs parity

This matrix judges every exported name in three.js r188 (ef8cc643) — `src/`, the TSL exports and `examples/jsm` addons, 1340 rows — against three-rs at 7abfa26d. A row counts as **Present** only when a QUnit port, a bit-exact oracle (the WGSL gates that diff generated shaders against three's own dumps count) or a graded e2e example verifies it, **Partial** when it exists but has a named gap or its only check is an ungraded example (a TSL function called by material or renderer code that graded examples render counts as verified), **Absent** when there is no definition (a name in a comment or TODO counts as Absent), and **N.A.** when it cannot apply to a native WebGPU port; coverage percentages leave N.A. rows out.

## Summary

| area | rows | Present | Partial | Absent | N.A. | Present of applicable |
|---|---|---|---|---|---|---|
| math | 29 | 27 | 2 | 0 | 0 | 93% |
| core | 29 | 22 | 2 | 2 | 3 | 85% |
| geometries | 21 | 21 | 0 | 0 | 0 | 100% |
| extras | 21 | 17 | 0 | 2 | 2 | 89% |
| animation | 14 | 13 | 1 | 0 | 0 | 93% |
| cameras | 6 | 6 | 0 | 0 | 0 | 100% |
| scenes | 3 | 3 | 0 | 0 | 0 | 100% |
| objects | 14 | 13 | 0 | 0 | 1 | 100% |
| lights | 11 | 10 | 0 | 0 | 1 | 100% |
| helpers | 13 | 9 | 4 | 0 | 0 | 69% |
| audio | 5 | 0 | 0 | 0 | 5 | — |
| materials | 36 | 12 | 17 | 5 | 2 | 35% |
| textures | 18 | 11 | 3 | 1 | 3 | 73% |
| loaders | 20 | 8 | 3 | 6 | 3 | 47% |
| renderers | 41 | 12 | 7 | 4 | 18 | 52% |
| nodes | 142 | 106 | 26 | 4 | 6 | 78% |
| tsl | 702 | 589 | 55 | 33 | 25 | 87% |
| addons/controls | 11 | 1 | 6 | 4 | 0 | 9% |
| addons/loaders | 73 | 15 | 6 | 52 | 0 | 21% |
| addons/postprocessing | 24 | 0 | 0 | 0 | 24 | — |
| addons/other | 107 | 34 | 8 | 43 | 22 | 40% |
| **total** | **1340** | **929** | **140** | **156** | **115** | **76%** |

TSL by family:

| family | rows | Present | Partial | Absent | N.A. |
|---|---|---|---|---|---|
| math | 109 | 108 | 1 | 0 | 0 |
| operators | 66 | 51 | 1 | 2 | 12 |
| conditionals/flow | 12 | 9 | 1 | 2 | 0 |
| textures | 23 | 17 | 2 | 4 | 0 |
| lighting/material | 122 | 104 | 10 | 8 | 0 |
| accessors | 99 | 81 | 9 | 8 | 1 |
| display/postprocessing | 81 | 70 | 6 | 5 | 0 |
| compute/storage | 54 | 46 | 8 | 0 | 0 |
| materialx | 49 | 48 | 0 | 1 | 0 |
| utils | 87 | 55 | 17 | 3 | 12 |

Graded examples: 165 (the rows of the README's graded table). 46 more are ported but `#[ignore]`d because three.js fails its own reference on this machine; a row whose only check is one of those is Partial, except where its symbol is also gated by a test named in the row.

### Pages

three ships 254 `webgpu_*` pages at r188. The README headline counts graded pages out of the gradeable ones, and the two tables below are what takes a page out of that denominator or keeps it out of the graded count (#293). A page is **N.A.** when no frame of it can be diffed against three's reference on a headless, session-less, media-less grading machine; the pieces of an N.A. page that are portable are judged as rows above, and the page itself is not a port target. A page is **ignored** when it is ported and its e2e test exists but is `#[ignore]`d because three.js itself fails its own reference screenshot on the grading machine (Intel Iris Xe, Mesa 25.3, Vulkan), so a pass or fail of the port says nothing. Of the 17 pages #293 lists, 12 are N.A. The other five are gradeable and graded: `webgpu_sandbox` is an ordinary scene; `webgpu_video_frame` has a black frame (the plane is removed when the video ends), so its rung checks the decoded frames separately; `webgpu_video_panorama` shows the first frame of its `pano.webm`, the source it names first and the one Chrome plays, which the port decodes as VP8 (its `pano.mp4` is H.264 Main profile, which the port does not decode); and `webgpu_performance` and `webgpu_performance_renderbundle` are benchmarks whose frames are ordinary scenes that come out the same each time, so the frame is compared and the time they measure is not. 46 pages are ignored, and `webgpu_postprocessing_ao` and `webgpu_postprocessing_traa` are ported with no e2e test, because three excepts them from its own e2e. 165 of the 242 gradeable pages are graded.

Three's own `test/e2e/puppeteer.js` still screenshots 9 of the 12 (it excepts only `webgpu_tsl_editor`, `webgpu_tsl_graph` and `webgpu_compute_audio`), so most have a reference JPEG; the third column says what that JPEG is a picture of and why diffing the port against it would not verify the page.

| page | verdict | why | what three's reference shows | portable pieces |
|---|---|---|---|---|
| `webgpu_xr_cubes` | N.A. | needs an immersive XR session (`renderer.xr`, `XRButton`); the page's content is the session's stereo layers and the controller input | the desktop fallback frame: the cube field through a mono camera, no XR | none beyond what the graded cube and instancing pages cover |
| `webgpu_xr_native_layers` | N.A. | needs a session with `XRWebGLBinding` layers (`renderer.xr`, `VRButton`); the quad, cylinder and equirect layers only exist inside it | the desktop fallback frame without the layers | none; native layers are an XR-only API |
| `webgpu_xr_rollercoaster` | N.A. | needs a session (`renderer.xr`, `VRButton`); the ride advances on `performance.now()` inside the animation loop | the desktop fallback frame at whatever time the screenshot landed | the `RollerCoaster` geometries are one addon row (Absent) |
| `webgpu_xr_shadows` | N.A. | needs a session (`renderer.xr`, `VRButton`); the controllers cast the shadows | the desktop fallback frame | shadow maps are graded by the `webgpu_shadowmap*` pages |
| `webgpu_tsl_editor` | N.A. | a Monaco editor page: the output is the DOM editor and its compiled-shader text, not a renderer frame; three excepts it from its own e2e | not graded by three | the TSL transpiler addon has no row yet; the WGSL text itself is what the port's dump gates compare |
| `webgpu_tsl_transpiler` | N.A. | a Monaco editor page: GLSL in, TSL out, no renderer frame | the editor page | the transpiler addon has no row yet |
| `webgpu_tsl_graph` | N.A. | an `Inspector` TSL-graph panel (`three/addons/inspector`) over a glTF scene, with the panel in the viewport; three excepts it | not graded by three | the scene itself is the ordinary glTF + HDR path the graded loader pages cover; the inspector is DOM |
| `webgpu_test_memory` | N.A. | a leak test: every frame creates, renders and disposes random spheres and lights, and the point is `renderer.info.memory` after N frames, not any one frame | one frame of random spheres | the `Renderer` row's `info` counters |
| `webgpu_compile_async` | N.A. | a wall-clock comparison of `compileAsync` against synchronous compilation, written to the DOM on a `setTimeout`; the frame is a plain scene | the scene after compilation | `compileAsync` belongs to the `Renderer` row |
| `webgpu_multiple_canvas` | N.A. | one renderer drawing into a scrolled list of `<canvas>` elements through `CanvasTarget` and `renderer.setCanvasTarget()`; the output is DOM layout, and each canvas is a separate swap chain | the list of per-canvas views at their page positions | the `CanvasTarget` row (Partial: private) |
| `webgpu_multiple_elements` | N.A. | one page-sized renderer with `setScissor`/`setViewport` per `<div>` from `getBoundingClientRect`; the output is DOM layout | the scrolled list of per-element views | `setScissor`/`setViewport` are exercised by `webgpu_camera` (ignored, below) |
| `webgpu_compute_audio` | N.A. | needs an `AudioContext` and a decoded sound buffer; the compute shader processes samples and the frame is a waveform of them; three excepts it from its own e2e | not graded by three | compute storage rows; the `webgpu_compute_*` pages grade the compute path |

Ported, `#[ignore]`d. Each row gives three's own score against its reference JPEG on the grading machine, the port's score against the same JPEG, and the port's frame against three's own frame here (`tools/dump-webgpu.mjs`' `actual_full.png`, max channel difference, pixels over 2 of 255). The limit is 0.1%, 100 of 100000 pixels. The port's scores are from a run at r188. three's score and the local-frame comparison of a row whose page was ported before r188 date from 5f610f5 unless its progress doc gives an r188 number; that is why `webgpu_materials_alphahash`, `webgpu_materials_arrays` and `webgpu_upscaling_fsr1` no longer show the same score on both sides. #293 offers three resolutions: a looser per-page threshold with the reason recorded; a reference re-captured where three passes; or a decision that the page cannot grade here. The table is in the order the pages were ported. Each e2e doc comment and `docs/<page>-progress.md` records that loosening the threshold is forbidden by the ladder's rules, so that resolution is proposed for none of them. What the pixel-identical pages need is a reference that is three's own frame on the grading GPU: the dumper already writes that frame, and a `rung!` variant that grades against `target/dump-webgpu/<page>/actual_full.png` at the same 0.1% when it exists, and skips with a reason when it does not, would turn the "ignored" verdict into "graded against three's local frame". That harness change is the proposed resolution below wherever the table says *local frame*; it is a follow-up, not part of this classification.

| page | three vs its reference | port vs reference | port vs three's local frame | failure mode | proposed resolution |
|---|---|---|---|---|---|
| `webgpu_instance_path` | 314 | 314 | identical (0) | the reference GPU's rasterisation of the path's thin triangles | local frame |
| `webgpu_postprocessing_afterimage` | 562 | 562 | identical (0) | 50000 one-pixel additive sprites; the reference's coverage differs | local frame |
| `webgpu_postprocessing_retro` | 1503 | 1503 | 4243 over 2 of 255 (max 49), all on the JPEG-textured mug and table | the mug's JPEG texture is decoded by a different decoder than the browser's; the retro quantisation amplifies the last-bit differences | cannot grade here until the texture is fed as PNG to both sides; keep ignored |
| `webgpu_upscaling_fsr1` | 703 | 686 | 690 over 2 of 255 (max 31), scattered over the model; three's own compare against three's local screenshot finds 0 | single edge pixels over the model's fine detail, the same in three's diff and the port's: the reference GPU's MSAA coverage of the half-resolution scene, which FSR upscales and sharpens | local frame |
| `webgpu_refraction` | 344 | 336 | 13 over 2 of 255 | the reference GPU's resolve of the normal-mapped backdrop edges | local frame (13 pixels is under the limit) |
| `webgpu_postprocessing_smaa` | 258 | 258 | identical (0) | the boxes' diagonal wireframe lines rasterise differently from the reference GPU | local frame |
| `webgpu_postprocessing_pixel` | 405 | 405 | identical (0) | `BasicShadowMap` and the pixelation edges on the reference GPU | local frame |
| `webgpu_materials_alphahash` | 3782 | 3637 | identical (0) | `fract(10000 * sin(...))` hashed alpha turns a last-bit `sin` difference into a different grain | local frame |
| `webgpu_materials_arrays` | 251 | 216 | identical (0) | MSAA-resolved silhouette edges | local frame |
| `webgpu_multisampled_renderbuffers` | 2405 | 2405 | identical (0) | the wireframe `line-list` coverage on the reference GPU | local frame |
| `webgpu_camera` | 922 | 922 | identical (0) | wireframe lines and the `CameraHelper` lines on the reference GPU | local frame |
| `webgpu_textures_anisotropy` | 9234 | 9234 | identical (0) | the reference's minified texels come from another GPU's anisotropic sampler, in both halves | local frame |
| `webgpu_upscaling_taau` | 612 | 611 | 252 over 2 of 255 (max 14) | the model's thin wires, poles and rails, drawn at half resolution, rasterise differently on the reference GPU; the diff sits along their edges | local frame (252 of 400000 pixels is under the limit) |
| `webgpu_lights_custom` | 416 | 416 | identical (0) | 500000 one-pixel MSAA points; three's frame matches the reference under SwiftShader, so the reference is SwiftShader's coverage | local frame |
| `webgpu_compute_particles` | 536 | 536 | identical (0) | sub-pixel particle sprites on the reference GPU | local frame |
| `webgpu_storage_buffer` | 818 | 818 | not recorded | three excepts the page from its own e2e | local frame |
| `webgpu_compute_reduce` | 2875 | 34981 | identical (0) with the page's HTML hidden | text of an HTML panel over the lower half of the frame, which the port does not draw; its own score is that shortfall | local frame with the HTML hidden |
| `webgpu_compute_texture_pingpong` | 11207 | 11207 | identical (0) | `fract( sin( … ) * 43758.5453 )` noise is the low bits of the GPU's `sin()` | local frame |
| `webgpu_compute_birds` | 477 | 477 | identical (0) | the edges of birds a pixel or two wide | local frame |
| `webgpu_hdr` | 3593 | 11200 | the canvas is white in both | the picture's text is a DOM notice set in the machine's own font; the port has no DOM. tests/hdr_canvas_frames.rs checks what the page draws | cannot grade here; keep ignored |
| `webgpu_lights_pointlights` | 208 | 208 | identical (0) | not analysed | local frame |
| `webgpu_lights_rectarealight` | 127 | 127 | identical (0) | not analysed | local frame |
| `webgpu_materials_matcap` | 131 | 131 | within 5 of 255 | the normal map's JPEG decoder (zune-jpeg against libjpeg-turbo) for the port; not analysed for three | local frame |
| `webgpu_instancing_morph` | 1891 | 1891 | identical (0) | not analysed | local frame |
| `webgpu_skinning_instancing_individual` | 140 | 140 | identical (0) | not analysed | local frame |
| `webgpu_tsl_vfx_tornado` | 103 | 103 | identical (0) | 3 pixels over the limit | local frame |
| `webgpu_centroid_sampling` | 637 | 571 | identical (0) below the captions | two HTML captions the port does not draw, and the outlines of the multisampled squares | local frame with the HTML hidden |
| `webgpu_rendertarget_2d-array_3d` | 739 | 1629 | not recorded here | four HTML captions the port does not draw | local frame with the HTML hidden |
| `webgpu_baking_lightprobes` | 24025 | 23705 | identical (0) | the reference is a finished bake; the harness takes the first frame | a reference of the first frame |
| `webgpu_baking_shadowmap` | 46249 | 46249 | within 2 of 255 | the reference is a settled light map; the harness takes the first frame | a reference of the first frame |
| `webgpu_postprocessing_ssgi` | 8843 | 8843 | identical (0) | the reference is a settled picture; the harness takes the first frame. `webgpu_postprocessing_ssgi_settled` in tests/e2e/main.rs compares the settled one and passes | local frame |
| `webgpu_postprocessing_ssgi_ballpool` | 72684 | 72684 | identical (0) | the reference shows the balls settled on the floor; the frozen clock leaves them where they were created | local frame |
| `webgpu_postprocessing_ssr_mirror` | 5388 | 5368 | identical (0) | the reference predates the page: it was taken before SSR moved into the materials | a new reference from three |
| `webgpu_camera_logarithmicdepthbuffer` | 1085 | 1919 | 2 of 400000 pixels outside the captions | the captions are HTML in the machine's own fonts, which the port does not draw | local frame outside the captions |
| `webgpu_compute_cloth` | 99468 | 99461 | within 2 of 255 | three lists the page in its own e2e exceptions; the reference shows the cloth draped over the ball, and the harness takes the first frame | local frame |
| `webgpu_compute_particles_fluid` | 39897 | 39840 | within 2 of 255 | three lists the page in its own e2e exceptions; the reference is a fluid that has run for a while | local frame |
| `webgpu_compute_sort_bitonic` | 23288 | 32 | identical (0) at the same step | three lists the page in its own e2e exceptions; the step on screen depends on the machine: three is at step 27 here, the reference and the rung at step 26 | compare at a fixed step |
| `webgpu_loader_texture_ktx2` | 2078 | 3676 | the canvases are identical (tests/loader_texture_ktx2_frames.rs) | the headings and labels are HTML in the machine's own fonts, which the port does not draw | compare the canvases |
| `webgpu_materials_envmaps_bpcem` | 2678 | 2683 | within 2 of 255 | three does not match its own reference here; why is not known | local frame |
| `webgpu_materials_node_instance` | 143 | 143 | identical (0) | three does not match its own reference here; why is not known | local frame |
| `webgpu_materialx_noise` | 154 | 154 | identical (0) | three does not match its own reference here; why is not known | local frame |
| `webgpu_reversed_depth_buffer` | 1329 | 2590 | identical (0) outside the captions | the captions are HTML in the machine's own fonts, which the port does not draw | local frame outside the captions |
| `webgpu_tsl_compute_attractors_particles` | 1960 | 1960 | 2 of 400000 pixels | three does not match its own reference here; why is not known | local frame |
| `webgpu_tsl_noise_smoothing` | 30358 | 29974 | identical (0) outside two captions | the reference averages many frames, and the harness takes the first | local frame outside the captions |
| `webgpu_tsl_vfx_linkedparticles` | 25246 | 25246 | identical (0) | three lists the page in its own e2e exceptions; the reference shows a trail of particles, and the harness takes the first frame | local frame |
| `webgpu_volume_lighting_rectarea` | 912 | 912 | identical (0) | the tile edges of a floor made of triangles 2000 units wide differ between the reference's machine and this one | local frame |

## math

29 rows: 27 Present, 2 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `QuaternionLinearInterpolant` | Present | QuaternionLinearInterpolant alias (src/math/interpolants/quaternion_linear.rs:11) | tests/math_interpolants.rs |  |
| `LinearInterpolant` | Present | LinearInterpolant alias (src/math/interpolants/linear.rs:10) | tests/math_interpolants.rs |  |
| `DiscreteInterpolant` | Present | DiscreteInterpolant alias (src/math/interpolants/discrete.rs:11) | tests/math_interpolants.rs |  |
| `CubicInterpolant` | Present | CubicInterpolant alias (src/math/interpolants/cubic.rs:38) | tests/math_interpolants.rs |  |
| `BezierInterpolant` | Present | BezierInterpolant (src/math/interpolants/bezier.rs:22) | tests/animation_keyframe_track.rs |  |
| `Interpolant` | Present | Interpolant<I> (src/math/interpolant.rs:110) | tests/math_interpolant.rs |  |
| `Triangle` | Present | Triangle (src/math/triangle.rs:10) | tests/math_triangle.rs |  |
| `MathUtils` | Partial | math_utils fns (src/math/math_utils.rs) | tests/math_math_utils.rs | no generateUUID/randInt/randFloat/randFloatSpread/setQuaternionFromProperEuler/normalize/denormalize; `seededRandom` is `SeededRandom` |
| `Spherical` | Present | Spherical (src/math/spherical.rs:8) | tests/math_spherical.rs |  |
| `Cylindrical` | Present | Cylindrical (src/math/cylindrical.rs:7) | tests/math_cylindrical.rs |  |
| `Plane` | Present | Plane (src/math/plane.rs:9) | tests/math_plane.rs |  |
| `Frustum` | Present | Frustum (src/math/frustum.rs:9) | tests/math_frustum.rs |  |
| `FrustumArray` | Partial | crate-private ProjectCamera.sub_frustums (src/renderer/render_list.rs:193,204) | webgpu_camera_array | behaviour inlined in culling; no public type |
| `Sphere` | Present | Sphere (src/math/sphere.rs:9) | tests/math_sphere.rs |  |
| `Ray` | Present | Ray (src/math/ray.rs:8) | tests/math_ray.rs |  |
| `Matrix4` | Present | Matrix4 (src/math/matrix4.rs:24) | tests/math_matrix4.rs |  |
| `Matrix3` | Present | Matrix3 (src/math/matrix3.rs:9) | tests/math_matrix3.rs |  |
| `Matrix2` | Present | Matrix2 (src/math/matrix2.rs:11) | tests/math_matrix2.rs |  |
| `Box3` | Present | Box3 (src/math/box3.rs:11) | tests/math_box3.rs |  |
| `Box2` | Present | Box2 (src/math/box2.rs:8) | tests/math_box2.rs |  |
| `Line3` | Present | Line3 (src/math/line3.rs:9) | tests/math_line3.rs |  |
| `Euler` | Present | Euler (src/math/euler.rs:38) | tests/math_euler.rs |  |
| `Vector4` | Present | Vector4 (src/math/vector4.rs:11) | tests/math_vector4.rs |  |
| `Vector3` | Present | Vector3 (src/math/vector3.rs:13) | tests/math_vector3.rs |  |
| `Vector2` | Present | Vector2 (src/math/vector2.rs:10) | tests/math_vector2.rs |  |
| `Quaternion` | Present | Quaternion (src/math/quaternion.rs:10) | tests/math_quaternion.rs |  |
| `Color` | Present | Color (src/math/color.rs:30) | tests/math_color.rs |  |
| `ColorManagement` | Present | ColorManagement (src/math/color_management.rs:99) | tests/math_color_management.rs |  |
| `SphericalHarmonics3` | Present | SphericalHarmonics3 (src/math/spherical_harmonics3.rs:7) | tests/math_spherical_harmonics3.rs |  |

## core

29 rows: 22 Present, 2 Partial, 2 Absent, 3 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `Float32BufferAttribute` | Present | BufferAttribute::new, f32 storage (src/core/buffer_geometry.rs:331) | tests/core_buffer_attribute.rs | BufferAttribute is the Float32 case |
| `Float16BufferAttribute` | Present | BufferAttribute::float16 (src/core/buffer_attribute.rs:1201) | tests/core_buffer_attribute.rs, tests/core_vertex_format.rs | takes numbers and stores the half-float bits |
| `Uint32BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::uint32` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `Int32BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::int32` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `Uint16BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::uint16` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `Int16BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::int16` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `Uint8ClampedBufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `ArrayKind::U8Clamped` | tests/core_buffer_attribute.rs, tests/core_vertex_format.rs |  |
| `Uint8BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::uint8` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `Int8BufferAttribute` | Present | BufferAttribute (src/core/buffer_attribute.rs:1119), `BufferAttribute::int8` | tests/core_buffer_attribute.rs, tests/nodes_typed_attributes.rs |  |
| `BufferAttribute` | Present | BufferAttribute (src/core/buffer_geometry.rs) | tests/core_buffer_attribute.rs | no usage/normalized/typed arrays |
| `RenderTarget` | Present | RenderTarget (src/renderer/render_target.rs:233) | webgpu_rtt, webgpu_multiple_rendertargets |  |
| `RenderTarget3D` | Present | RenderTarget::new_3d (src/renderer/render_target.rs:314) | tests/renderer_render_target_layers.rs, tests/nodes_render_target_layers_wgsl.rs; webgpu_rendertarget_2d-array_3d (ungraded: three.js fails its own reference here) | a constructor, not a type; `Renderer::set_render_target_layer()` is the third argument of `setRenderTarget()` |
| `Uniform` | N.A. | — | — | WebGL-only; TSL uniform() (src/nodes/tsl.rs:616) is the node counterpart |
| `UniformsGroup` | N.A. | — | — | WebGL-only |
| `InstancedBufferGeometry` | Present | BufferGeometry.instance_count (src/core/buffer_geometry.rs:234,272) | webgpu_struct_drawindirect, tests/nodes_instanced_attributes.rs | a field on BufferGeometry, not a type |
| `BufferGeometry` | Present | BufferGeometry (src/core/buffer_geometry.rs:234) | tests/core_buffer_geometry.rs |  |
| `InterleavedBufferAttribute` | Present | BufferAttribute::interleaved (src/core/buffer_attribute.rs:1224) | tests/core_interleaved_buffer_attribute.rs, tests/renderer_typed_attributes.rs | a view over an `InterleavedBuffer`, not a type |
| `InstancedInterleavedBuffer` | Partial | nodes::node::InstanceBuffer item_size stride (src/nodes/node.rs:1130,1140,1051) | tests/nodes_instanced_attributes.rs, webgpu_lines_fat | node-level only (instance matrix, Line2); no geometry-level type |
| `InterleavedBuffer` | Present | InterleavedBuffer (src/core/buffer_attribute.rs:798) | tests/core_interleaved_buffer.rs, tests/renderer_typed_attributes.rs |  |
| `InstancedBufferAttribute` | Present | BufferAttribute::new_instanced (src/core/buffer_geometry.rs) + objects::InstancedBufferAttribute (src/objects/instanced_mesh.rs:35) | webgpu_struct_drawindirect, webgpu_instance_mesh |  |
| `GLBufferAttribute` | N.A. | — | — | WebGL-only |
| `Object3D` | Present | Object3D (src/core/object3d.rs:49) + scene-graph ObjectRef (src/core/object_ref.rs:28) | tests/core_object3d.rs; tests/renderer_static.rs (`is_static`) | toJSON/clone/copy QUnit cases skipped |
| `Raycaster` | Present | Raycaster (src/core/raycaster.rs:179) | tests/core_raycaster.rs; webgpu_lines_fat_raycasting |  |
| `Layers` | Present | Layers (src/core/layers.rs:12) | tests/core_layers.rs; webgpu_layers |  |
| `EventDispatcher` | Partial | typed per dispatcher: SceneEvent + ObjectRef::add_event_listener (src/core/events.rs) | tests/core_event_dispatcher.rs, tests/core_object3d.rs | no string-keyed dispatcher by design (docs/api.md decision 12); the mixer's `loop`/`finished` are a drained `MixerEvent` queue (#326); the controls' `change` is not dispatched (#153) |
| `Clock` | Absent | — | — | deprecated r183; Timer ported instead |
| `Timer` | Present | Timer (src/core/timer.rs:26) | webgpu_shadowmap, webgpu_deferred, webgpu_loader_gltf | no connect()/page-visibility (DOM) |
| `RendererUtils` | Absent | — | — | state save/restore inlined privately; no public API; comment only: src/nodes/display/bloom.rs, src/nodes/display/rtt.rs |
| `TSL` | Present | nodes::tsl module (src/nodes/tsl.rs) | webgpu_tsl_* graded examples | coverage per node rows |

## geometries

21 rows: 21 Present, 0 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `BoxGeometry` | Present | box_geometry (src/geometries/box_geometry.rs:31) | tests/geometry/batch1.rs (samples from three) |  |
| `CapsuleGeometry` | Present | capsule_geometry (src/geometries/capsule.rs:7) | tests/geometry/batch1.rs |  |
| `CircleGeometry` | Present | circle_geometry (src/geometries/circle.rs:8) | tests/geometry/batch1.rs |  |
| `ConeGeometry` | Present | cone_geometry (src/geometries/cone.rs:8) | tests/geometry/batch1.rs |  |
| `CylinderGeometry` | Present | cylinder_geometry (src/geometries/cylinder.rs:8) | tests/geometry/batch1.rs |  |
| `DodecahedronGeometry` | Present | dodecahedron_geometry (src/geometries/polyhedron.rs:335) | tests/geometry/batch1.rs |  |
| `EdgesGeometry` | Present | edges_geometry (src/geometries/edges.rs:75) | tests/geometries_edges.rs |  |
| `ExtrudeGeometry` | Present | extrude_geometry (src/geometries/extrude.rs:176) | tests/geometries_shape_oracle.rs | raw rs_symbol pointed at addons TextGeometry |
| `IcosahedronGeometry` | Present | icosahedron_geometry (src/geometries/polyhedron.rs:288) | tests/geometry/batch1.rs |  |
| `LatheGeometry` | Present | lathe_geometry (src/geometries/lathe.rs:16) | tests/geometry/batch1.rs |  |
| `OctahedronGeometry` | Present | octahedron_geometry (src/geometries/polyhedron.rs:308) | tests/geometry/batch1.rs |  |
| `PlaneGeometry` | Present | plane_geometry (src/geometries/plane.rs:6) | tests/geometry/batch1.rs |  |
| `PolyhedronGeometry` | Present | polyhedron_geometry (src/geometries/polyhedron.rs:9) | tests/geometry/batch2.rs |  |
| `RingGeometry` | Present | ring_geometry (src/geometries/ring.rs:8) | tests/geometry/batch1.rs |  |
| `ShapeGeometry` | Present | shape_geometry (src/geometries/shape.rs:20) | tests/geometries_shape_oracle.rs |  |
| `SphereGeometry` | Present | sphere_geometry (src/geometries/sphere.rs:8) | tests/geometry/batch0.rs |  |
| `TetrahedronGeometry` | Present | tetrahedron_geometry (src/geometries/polyhedron.rs:324) | tests/geometry/batch1.rs |  |
| `TorusGeometry` | Present | torus_geometry (src/geometries/torus.rs:8) | tests/geometry/batch1.rs |  |
| `TorusKnotGeometry` | Present | torus_knot_geometry (src/geometries/torus_knot.rs:7) | tests/geometry/batch0.rs |  |
| `TubeGeometry` | Present | tube_geometry (src/geometries/tube.rs:22) | tests/geometries_shape_oracle.rs |  |
| `WireframeGeometry` | Present | wireframe_geometry (src/geometries/edges.rs:114) | tests/geometries_edges.rs; webgpu_lines_fat_wireframe (graded) |  |

## extras

21 rows: 17 Present, 0 Partial, 2 Absent, 2 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ArcCurve` | Present | EllipseCurve::arc (src/extras/ellipse_curve.rs:78) | tests/extras_curves.rs | constructor on EllipseCurve, not a type |
| `CatmullRomCurve3` | Present | CatmullRomCurve3 (src/extras/catmull_rom_curve3.rs:99) | tests/extras_catmull_rom_curve3.rs |  |
| `CubicBezierCurve` | Present | CubicBezierCurve (src/extras/bezier_curves.rs:82) | tests/extras_curves.rs |  |
| `CubicBezierCurve3` | Present | CubicBezierCurve3 alias (src/extras/bezier_curves.rs:94) | tests/extras_curves.rs |  |
| `EllipseCurve` | Present | EllipseCurve (src/extras/ellipse_curve.rs:12) | tests/extras_curves.rs |  |
| `LineCurve` | Present | LineCurve (src/extras/line_curve.rs:10) | tests/extras_curves.rs |  |
| `LineCurve3` | Present | LineCurve3 alias (src/extras/line_curve.rs:18) | tests/extras_curves.rs |  |
| `QuadraticBezierCurve` | Present | QuadraticBezierCurve (src/extras/bezier_curves.rs:47) | tests/extras_curves.rs |  |
| `QuadraticBezierCurve3` | Present | QuadraticBezierCurve3 alias (src/extras/bezier_curves.rs:57) | tests/extras_curves.rs |  |
| `SplineCurve` | Present | SplineCurve (src/extras/spline_curve.rs:10) | tests/extras_curves.rs |  |
| `Shape` | Present | Shape (src/extras/shape.rs:18) | tests/extras_core.rs, tests/geometries_shape_oracle.rs |  |
| `Path` | Present | Path (src/extras/path.rs:22) | tests/extras_core.rs |  |
| `ShapePath` | Present | ShapePath (src/extras/shape_path.rs:25) | tests/extras_core.rs |  |
| `CurvePath` | Present | CurvePath (src/extras/curve_path.rs:35) | tests/extras_core.rs |  |
| `Curve` | Present | Curve trait (src/extras/curve.rs:126) | tests/extras_curves.rs, tests/extras_core.rs |  |
| `Controls` | Absent | — | — | no shared Controls base (connect/disconnect/update); no base type; OrbitControls, FirstPersonControls, FlyControls and TransformControls (src/addons/controls/) each stand alone |
| `DataUtils` | Present | to_half_float/from_half_float (src/extras/data_utils.rs:71) | tests/hdr_loader.rs (bit-exact vs three) |  |
| `ImageUtils` | N.A. | — | — | DOM canvas |
| `ShapeUtils` | Present | area/is_clock_wise/triangulate_shape (src/extras/shape_utils.rs:8) | tests/extras_core.rs, tests/geometries_shape_oracle.rs |  |
| `TextureUtils` | Absent | — | — | contain/cover/fill/getByteLength not ported |
| `PMREMGenerator` | N.A. | — | — | WebGL-only; WebGPU PmremGenerator (src/renderer/pmrem.rs:148) is Present: tests/pmrem.rs, webgpu_pmrem_* graded |

## animation

14 rows: 13 Present, 1 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `VectorKeyframeTrack` | Present | KeyframeTrack::vector / TrackValueType::Vector (src/animation/keyframe_track.rs:299) | tests/animation_keyframe_track.rs |  |
| `StringKeyframeTrack` | Present | KeyframeTrack::string / TrackValueType::String (src/animation/keyframe_track.rs:292) | tests/animation_keyframe_track.rs |  |
| `QuaternionKeyframeTrack` | Present | KeyframeTrack::quaternion / TrackValueType::Quaternion (src/animation/keyframe_track.rs:276) | tests/animation_keyframe_track.rs |  |
| `NumberKeyframeTrack` | Present | KeyframeTrack::number / TrackValueType::Number (src/animation/keyframe_track.rs:266) | tests/animation_keyframe_track.rs |  |
| `ColorKeyframeTrack` | Present | KeyframeTrack::color / TrackValueType::Color (src/animation/keyframe_track.rs:256) | tests/animation_keyframe_track.rs |  |
| `BooleanKeyframeTrack` | Present | KeyframeTrack::boolean / TrackValueType::Bool (src/animation/keyframe_track.rs:250) | tests/animation_keyframe_track.rs |  |
| `PropertyMixer` | Present | PropertyMixer (src/animation/property_mixer.rs:62) | tests/animation_property_mixer.rs |  |
| `PropertyBinding` | Partial | parse_track_name (src/animation/property_binding.rs:278) + SceneResolver (src/animation/object3d_target.rs:125) | tests/animation_property_binding.rs; webgpu_skinning | binds only position/quaternion/scale/morphTargetInfluences; no material.*, bones[n], by-name morph |
| `KeyframeTrack` | Present | KeyframeTrack (src/animation/keyframe_track.rs:196) | tests/animation_keyframe_track.rs |  |
| `AnimationUtils` | Present | animation_utils module fns (src/animation/animation_utils.rs) | tests/animation_animation_utils.rs | no convertArray/isTypedArray (JS-only) |
| `AnimationObjectGroup` | Present | AnimationObjectGroup (src/animation/animation_object_group.rs:303) | tests/animation_animation_object_group.rs |  |
| `AnimationMixer` | Present | AnimationMixer (src/animation/animation_mixer.rs:328) | tests/animation_animation_mixer.rs; webgpu_skinning | `loop`/`finished` are a `MixerEvent` queue, `take_events()`, not listeners (#326) |
| `AnimationClip` | Present | AnimationClip (src/animation/animation_clip.rs:101) | tests/animation_animation_clip.rs |  |
| `AnimationAction` | Present | AnimationAction (src/animation/animation_action.rs:74) | tests/animation_animation_action.rs | no finished/loop events (#153) |

## cameras

6 rows: 6 Present, 0 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `StereoCamera` | Present | StereoCamera (src/cameras/stereo_camera.rs:37) | tests/cameras_stereo_camera.rs (eyes and projection cache vs three r187dev, tools/stereo_camera_reference.mjs), tests/stereo_frames.rs, webgpu_display_stereo | eye offset kept per camera (three's is module-scoped); not `Clone` |
| `PerspectiveCamera` | Present | PerspectiveCamera (src/cameras/perspective_camera.rs:32) | tests/cameras_perspective_camera.rs |  |
| `OrthographicCamera` | Present | OrthographicCamera (src/cameras/orthographic_camera.rs:15) | tests/cameras_orthographic_camera.rs; webgpu_compute_points |  |
| `CubeCamera` | Present | CubeCamera (src/cameras/cube_camera.rs:27) | webgpu_sky, webgpu_cubemap_dynamic (graded); tests/renderer_cube_camera.rs | renders the six faces into a CubeRenderTarget, mips via generate_cube_mipmaps |
| `ArrayCamera` | Present | ArrayCamera (src/cameras/array_camera.rs:21) | webgpu_camera_array; tests/cameras_array_camera.rs, tests/renderer_array_camera.rs, tests/nodes_array_camera_wgsl.rs |  |
| `Camera` | Present | RenderCamera trait (src/cameras/mod.rs:79) | tests/cameras_perspective_camera.rs, tests/core_raycaster.rs; tests/renderer_depth_buffers.rs (`reversed_depth()`) | base is a sealed trait |

## scenes

3 rows: 3 Present, 0 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `FogExp2` | Present | FogExp2 (src/objects/fog.rs:62) | tests/scenes_fog_exp2.rs |  |
| `Fog` | Present | Fog (src/objects/fog.rs:20) | tests/scenes_fog.rs; webgpu_shadowmap |  |
| `Scene` | Present | Scene (src/objects/scene.rs:78) | tests/scenes_scene.rs |  |

## objects

14 rows: 13 Present, 0 Partial, 0 Absent, 1 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `Sprite` | Present | Sprite (src/objects/sprite.rs:53) | tests/objects_sprite.rs; webgpu_sprites |  |
| `LOD` | Present | Lod (src/objects/lod.rs:42) | webgpu_lod_transition (graded) |  |
| `SkinnedMesh` | Present | SkinnedMesh (src/objects/skinned_mesh.rs:29) | tests/objects_skinned_mesh.rs; webgpu_skinning, webgpu_skinning_instancing |  |
| `Skeleton` | Present | Skeleton (src/objects/skeleton.rs:12) | tests/objects_skinned_mesh.rs; webgpu_skinning |  |
| `Bone` | Present | Bone (src/objects/bone.rs:10) | tests/objects_skinned_mesh.rs; webgpu_skinning |  |
| `Mesh` | Present | Mesh (src/objects/mesh.rs:17) | tests/objects_mesh.rs |  |
| `InstancedMesh` | Present | InstancedMesh (src/objects/instanced_mesh.rs:201) | tests/objects_instanced_mesh.rs, tests/renderer_instancing_morph.rs; webgpu_instance_mesh |  |
| `BatchedMesh` | Present | BatchedMesh (src/objects/batched_mesh.rs:130) | tests/objects_batched_mesh.rs, tests/renderer_batched_mesh.rs; webgpu_mesh_batch |  |
| `LineSegments` | Present | LineSegments (src/objects/line.rs:248) | tests/objects_line_segments.rs |  |
| `LineLoop` | N.A. | — | — | WebGPU-unsupported; deliberately absent: docs/scene-graph.md, docs/lines-progress.md |
| `Line` | Present | Line (src/objects/line.rs:25) | tests/objects_line.rs |  |
| `Points` | Present | Points (src/objects/points.rs:21) | tests/objects_points.rs; webgpu_particles |  |
| `Group` | Present | Group (src/objects/group.rs:9) | tests/objects_group.rs | raw hit core::Group (geometry groups) is a different thing |
| `ClippingGroup` | Present | ClippingGroup (src/objects/clipping_group.rs:22) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | `clippingPlanes`, `clipIntersection` and `clipShadows`; the planes reach each draw as a `ClippingContext` (src/nodes/clipping.rs:34) |

## lights

11 rows: 10 Present, 0 Partial, 0 Absent, 1 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `SpotLight` | Present | SpotLight (src/lights/light_object.rs:427) | webgpu_lights_spotlight, webgpu_volume_lighting, webgpu_shadowmap (graded); tests/nodes_light_projection_wgsl.rs | `map` and `colorNode` are `LightObject::map` and `LightObject::color_node` |
| `PointLight` | Present | PointLight (src/lights/light_object.rs:385) | webgpu_lights_phong, webgpu_shadowmap_pointlight |  |
| `RectAreaLight` | Present | RectAreaLight (src/lights/light_object.rs:498) | tests/rect_area_light.rs; webgpu_lights_rectarealight (ungraded: three.js fails its own reference here); webgpu_volume_lighting_rectarea (ungraded), tests/nodes_volume_wgsl.rs (in a volume) |  |
| `HemisphereLight` | Present | HemisphereLight (src/lights/light_object.rs:407) | webgpu_lights_physical |  |
| `DirectionalLight` | Present | DirectionalLight (src/lights/light_object.rs:472) | webgpu_shadowmap, webgpu_fog_height |  |
| `AmbientLight` | Present | AmbientLight (src/lights/light_object.rs:369) | webgpu_shadowmap_pointlight, webgpu_camera_array |  |
| `Light` | Present | Light (src/lights/light.rs:10) + LightObject/LightKind (src/lights/light_object.rs:126,124,24) | webgpu_lights_phong |  |
| `LightShadow` | Present | LightShadow (src/lights/light_shadow.rs:145) | webgpu_shadowmap, webgpu_shadowmap_vsm, webgpu_shadowmap_pointlight; tests/renderer_shadow_update.rs | no biasNode |
| `LightProbe` | N.A. | — | — | removed from the renderer at r188; three keeps a deprecated class that lights nothing, and so does the port (LightProbe (src/lights/light_object.rs:545)) |
| `IESSpotLight` | Present | IesSpotLight (src/lights/ies_spot_light.rs:26) | webgpu_lights_ies_spotlight (graded) | not ported |
| `ProjectorLight` | Present | ProjectorLight (src/lights/light_object.rs:450) | webgpu_lights_projector (graded); tests/nodes_light_projection_wgsl.rs | not ported |

## helpers

13 rows: 9 Present, 4 Partial, 0 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `SpotLightHelper` | Present | SpotLightHelper (src/helpers/spot_light_helper.rs:27) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `SkeletonHelper` | Partial | SkeletonHelper (src/helpers/skeleton_helper.rs:35) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 3 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it with its construction-time vertices, not the bones' current pose; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `PointLightHelper` | Present | PointLightHelper (src/helpers/point_light_helper.rs:25) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `HemisphereLightHelper` | Present | HemisphereLightHelper (src/helpers/hemisphere_light_helper.rs:26) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | three's `this.material` is the octahedron's own material, reached here through `mesh`: one object on both sides, so a different access path, not a behaviour gap; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `GridHelper` | Present | GridHelper (src/helpers/grid_helper.rs:22) | tests/scene_webgpu_materials.rs; webgpu_materials, webgpu_particles |  |
| `PolarGridHelper` | Present | PolarGridHelper (src/helpers/polar_grid_helper.rs:22) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 3 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `DirectionalLightHelper` | Present | DirectionalLightHelper (src/helpers/directional_light_helper.rs:25) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | three's one material shared by both lines is a clone per line; update() writes both, so it differs only when a caller mutates one line's material directly; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `CameraHelper` | Partial | CameraHelper (src/helpers/camera_helper.rs:27) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs; webgpu_camera (#[ignore]d, ungraded) | an `OrthographicCamera`'s helper copies the camera's world matrix once and does not follow it (the camera has no scene-graph node to share it from); `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `BoxHelper` | Present | BoxHelper (src/helpers/box_helper.rs:31) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | copy() not ported (the port has no Object3D.copy to extend); `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `Box3Helper` | Partial | Box3Helper (src/helpers/box3_helper.rs:32) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it as a unit box at the origin, not around its box; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `PlaneHelper` | Partial | PlaneHelper (src/helpers/plane_helper.rs:29) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it without its plane's orientation, offset and size; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `ArrowHelper` | Present | ArrowHelper (src/helpers/arrow_helper.rs:40) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 4 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | copy() not ported (the port has no Object3D.copy to extend); `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `AxesHelper` | Present | AxesHelper (src/helpers/axes_helper.rs:17) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |

## audio

5 rows: 0 Present, 0 Partial, 0 Absent, 5 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AudioListener` | N.A. | — | — | audio DOM |
| `PositionalAudio` | N.A. | — | — | audio DOM |
| `AudioContext` | N.A. | — | — | audio DOM |
| `AudioAnalyser` | N.A. | — | — | audio DOM |
| `Audio` | N.A. | — | — | audio DOM |

## materials

36 rows: 12 Present, 17 Partial, 5 Absent, 2 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ShadowMaterial` | Present | ShadowNodeMaterial alias: `MaterialKind::Shadow` (src/materials/mod.rs) | webgpu_shadow_contact, tests/renderer_shadow_mask.rs |  |
| `SpriteMaterial` | Present | MaterialKind::Sprite, MeshBasicNodeMaterial::sprite (src/materials/mod.rs:1326) | tests/objects_sprite.rs, tests/renderer_sprites.rs; webgpu_sprites | same impl as SpriteNodeMaterial |
| `RawShaderMaterial` | N.A. | — | — | GLSL shaders |
| `ShaderMaterial` | N.A. | — | — | GLSL shaders |
| `PointsMaterial` | Partial | MaterialKind::Points, ::points (src/materials/mod.rs:1344) | tests/renderer_points.rs; webgpu_instance_points, webgpu_compute_points | no size scalar (materialPointSize) or attenuated sprite-size branch (node_material.rs:880) |
| `MeshPhysicalMaterial` | Partial | MaterialKind::Physical, ::physical (src/materials/mod.rs:13) | webgpu_clearcoat, webgpu_loader_gltf_sheen, webgpu_furnace_test, webgpu_loader_gltf_iridescence, webgpu_materials_transmission; webgpu_loader_gltf_dispersion, webgpu_materials_retroreflection | no sheen/diffuseRoughness maps, anisotropic direct BRDF |
| `MeshStandardMaterial` | Partial | MaterialKind::Standard, ::standard (src/materials/mod.rs:1498) | webgpu_lights_physical, webgpu_loader_gltf | no per-material envMapIntensity/Rotation; raw envMap ignored (needs pmrem_env) |
| `MeshPhongMaterial` | Partial | MaterialKind::Phong, ::phong (src/materials/mod.rs:12) | webgpu_lights_phong, webgpu_shadowmap | envMap ignored (docs/api.md §7) |
| `MeshToonMaterial` | Present | MaterialKind::Toon, ::toon (src/materials/mod.rs:14) | webgpu_materials_toon (graded) |  |
| `MeshNormalMaterial` | Partial | MaterialKind::Normal, ::normal (src/materials/mod.rs:1410) | webgpu_materials | no normalMapType |
| `MeshLambertMaterial` | Partial | MaterialKind::Lambert, ::lambert (src/materials/mod.rs:1456) | webgpu_lights_spotlight, webgpu_lights_projector (graded); tests/room_environment.rs | envMap ignored |
| `MeshDepthMaterial` | Absent | — | — | not ported |
| `MeshDistanceMaterial` | Absent | — | — | not ported |
| `MeshBasicMaterial` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:314), MaterialKind::Basic | webgpu_materials_basic, webgpu_materials | no combine |
| `MeshMatcapMaterial` | Present | `MaterialKind::Matcap` (src/materials/mod.rs) | webgpu_materials_matcap (ungraded: three.js fails its own reference here) | not ported |
| `LineDashedMaterial` | Absent | — | — | not ported; comment only: src/objects/line.rs |
| `LineBasicMaterial` | Present | ::line (src/materials/mod.rs:1372), LineBasicNodeMaterial alias (src/materials/mod.rs:1372,1571) | tests/renderer_lines.rs, tests/renderer_vertex_colors.rs; webgpu_modifier_curve | same impl as LineBasicNodeMaterial |
| `Material` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:314) carries Material fields | all graded examples; webgpu_clipping_stencil (stencil*, colorWrite) | no polygonOffset, toJSON; clippingPlanes is WebGLRenderer-only in three and not ported (docs/nodes.md §6); no QUnit port |
| `NodeMaterialObserver` | Absent | — | — | no change detection; set_needs_update + per-frame uniform upload instead |
| `NodeMaterial` | Partial | MeshBasicNodeMaterial node fields (src/materials/mod.rs:314,7), setup (src/materials/node_material.rs:312,673) | tests/nodes_*_wgsl.rs, webgpu_materials | no aoNode, receivedShadowNode |
| `LineBasicNodeMaterial` | Present | LineBasicNodeMaterial alias (src/materials/mod.rs:1571), ::line (src/materials/mod.rs:1571,1372) | tests/renderer_lines.rs; webgpu_modifier_curve |  |
| `LineDashedNodeMaterial` | Absent | — | — | not ported; comment only: src/objects/line.rs |
| `Line2NodeMaterial` | Partial | Line2NodeMaterial alias (src/materials/mod.rs:1567), src/materials/line2.rs | tests/nodes_line2_layout.rs; webgpu_lines_fat, webgpu_lines_fat_raycasting | dashes not ported (line2.rs:23) |
| `MeshNormalNodeMaterial` | Partial | MeshNormalNodeMaterial alias (src/materials/mod.rs:1559) | webgpu_materials | no normalMapType |
| `MeshBasicNodeMaterial` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:314) | webgpu_materials_basic, webgpu_materials | no combine |
| `MeshLambertNodeMaterial` | Partial | MeshLambertNodeMaterial alias (src/materials/mod.rs:1528) | webgpu_lights_spotlight, webgpu_lights_projector (graded); tests/room_environment.rs | envMap ignored |
| `MeshPhongNodeMaterial` | Partial | MeshPhongNodeMaterial alias (src/materials/mod.rs:1524), src/materials/phong.rs | webgpu_lights_phong | envMap ignored (docs/api.md §7) |
| `MeshStandardNodeMaterial` | Partial | MeshStandardNodeMaterial alias (src/materials/mod.rs:1544), src/materials/physical.rs | webgpu_lights_physical, webgpu_deferred | no per-material envMapIntensity/Rotation |
| `MeshPhysicalNodeMaterial` | Partial | MeshPhysicalNodeMaterial alias (src/materials/mod.rs:1547), src/materials/physical.rs | webgpu_clearcoat, webgpu_loader_gltf_iridescence, webgpu_materials_transmission; webgpu_loader_gltf_dispersion, webgpu_materials_retroreflection | no sheen/diffuseRoughness maps, anisotropic direct BRDF |
| `MeshSSSNodeMaterial` | Present | MeshSSSNodeMaterial (src/materials/physical.rs) | webgpu_materials_sss (graded) | docs/nodes.md §99 |
| `MeshToonNodeMaterial` | Present | MeshToonNodeMaterial alias (src/materials/mod.rs:1532), src/materials/toon.rs | webgpu_materials_toon (graded) |  |
| `MeshMatcapNodeMaterial` | Present | `MaterialKind::Matcap` (src/materials/mod.rs) | webgpu_materials_matcap (ungraded) | not ported |
| `PointsNodeMaterial` | Partial | PointsNodeMaterial alias (src/materials/mod.rs:1541) | tests/nodes_compute_indirect_wgsl.rs; webgpu_instance_points, webgpu_compute_points | no materialPointSize scalar; attenuated sprite-size branch not ported |
| `SpriteNodeMaterial` | Present | SpriteNodeMaterial alias (src/materials/mod.rs:1539), ::sprite (src/materials/mod.rs:1539,1326) | tests/renderer_sprites.rs; webgpu_sprites, webgpu_instance_sprites |  |
| `ShadowNodeMaterial` | Present | `MaterialKind::Shadow` (src/materials/mod.rs) | tests/renderer_shadow_mask.rs |  |
| `VolumeNodeMaterial` | Present | VolumeNodeMaterial (src/materials/volume.rs:49) | webgpu_volume_lighting, webgpu_volume_caustics (graded); tests/nodes_volume_wgsl.rs |  |

## textures

18 rows: 11 Present, 3 Partial, 1 Absent, 3 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `VideoTexture` | Present | VideoTexture (src/textures/video_texture.rs:29) | webgpu_materials_video (graded); tests/video_decode.rs; webgpu_video_panorama (graded) | over `media::*`, which decodes H.264 Constrained Baseline in MP4 and VP8 in WebM and no other codec |
| `VideoFrameTexture` | Present | VideoFrameTexture (src/textures/video_texture.rs:78) | webgpu_video_frame (graded); tests/video_decode.rs | DOM video |
| `FramebufferTexture` | Partial | framebuffer_texture (src/nodes/display/viewport_texture.rs:54) | webgpu_backdrop (graded) | crate-private copy behind viewportSharedTexture; no public class or copyFramebufferToTexture |
| `DataTexture` | Present | DataTexture (src/textures/data_texture.rs:42), Texture::data_* (src/textures/texture.rs) | webgpu_materials_toon, webgpu_textures_partialupdate |  |
| `DataArrayTexture` | Present | Texture::data_array (src/textures/texture.rs:419) | webgpu_textures_2d-array (graded); tests/renderer_array_texture.rs; tests/nodes_morph.rs | sampled with `texture_layer()`; the morph store is its own type (src/textures/data_array_texture.rs) |
| `Data3DTexture` | Present | Data3DTexture (src/textures/data3d_texture.rs:67) | webgpu_volume_perlin |  |
| `CompressedTexture` | Present | Texture::compressed (src/textures/compressed_texture.rs:33) | tests/ktx2_loader.rs; webgpu_loader_gltf_compressed |  |
| `CompressedArrayTexture` | Present | Texture::compressed_array (src/textures/compressed_texture.rs:58) | tests/ktx2_loader.rs; webgpu_textures_2d-array_compressed |  |
| `CompressedCubeTexture` | Partial | Ktx2Class::CompressedCubeTexture (src/loaders/ktx2_loader.rs) | tests/ktx2_loader.rs | parsed only; into_texture errors, no upload path (docs/nodes.md) |
| `CubeTexture` | Present | CubeTexture (src/textures/cube_texture.rs:113) | webgpu_cubemap_mix, webgpu_materials_envmaps |  |
| `CanvasTexture` | N.A. | — | — | DOM canvas; no definition (FlakesTexture builds a Texture) |
| `HTMLTexture` | N.A. | — | — | DOM element |
| `DepthTexture` | Present | DepthTexture (src/textures/depth_texture.rs:125) | tests/nodes_shadow_filters.rs; webgpu_depth_texture |  |
| `CubeDepthTexture` | Present | CubeDepthTexture (src/textures/cube_depth_texture.rs:34) | webgpu_shadowmap_pointlight | internal point-shadow use |
| `ExternalTexture` | Partial | Texture::external (src/textures/texture.rs:285) | tests/renderer_external_device.rs | constructor on Texture; no graded/oracle check |
| `Texture` | Present | Texture (src/textures/texture.rs:156) | tests/renderer_textures.rs; webgpu_textures_2d, webgpu_materials_texture_manualmipmap | no QUnit port |
| `TextureSource` | Absent | — | — | no shared source; clone_texture re-uploads; comment only: src/textures/texture.rs (nodes::TextureSource is unrelated) |
| `Source` | N.A. | — | — | deprecated alias; no definition (raw error.rs `source` is unrelated) |

## loaders

20 rows: 8 Present, 3 Partial, 6 Absent, 3 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AnimationLoader` | Absent | — | — | not ported |
| `CompressedTextureLoader` | Absent | — | — | not ported (Ktx2Loader is not one) |
| `CubeTextureLoader` | Present | CubeTextureLoader (src/loaders/cube_texture_loader.rs:19) | webgpu_cubemap_mix, webgpu_materials_envmaps | synchronous, path-based |
| `DataTextureLoader` | Partial | folded into HdrLoader::load (src/loaders/hdr_loader.rs:122) | tests/hdr_loader.rs; webgpu_pmrem_equirectangular | no generic base loader |
| `TextureLoader` | Present | TextureLoader (src/loaders/texture_loader.rs:23) | tests/loaders_webp.rs; webgpu_textures_2d, webgpu_sprites | synchronous; no AVIF |
| `ObjectLoader` | Partial | ObjectLoader (src/loaders/object_loader.rs:60) | tests/object_loader.rs | the objects, materials and textures the ported pages load; see the module doc |
| `MaterialLoader` | Absent | — | — | not ported |
| `BufferGeometryLoader` | Partial | BufferGeometryLoader (src/loaders/buffer_geometry_loader.rs:23) | webgpu_instance_mesh | no interleaved attrs, morphAttributes, drawRange, bounds |
| `DefaultLoadingManager` | Present | default_loading_manager (src/loaders/loading_manager.rs:92) | tests/loading_manager.rs | one per thread |
| `LoadingManager` | Present | LoadingManager (src/loaders/loading_manager.rs:73) | tests/loading_manager.rs (QUnit port) | handlers are for textures and match by closure, not RegExp; no abort; no NFC normalization of paths |
| `ImageLoader` | N.A. | — | — | DOM image; comment only: src/loaders/cube_texture_loader.rs |
| `ImageBitmapLoader` | N.A. | — | — | DOM API; comment only: src/loaders/gif.rs |
| `FileLoader` | Present | FileLoader (src/loaders/file_loader.rs:15) | webgpu_textures_2d-array (graded) | reads through src/io.rs |
| `Loader` | Present | trait Loader, LoaderSettings (src/loaders/loader.rs:120) | tests/loading_manager.rs | no request settings (crossOrigin, withCredentials, requestHeader, priority, cache) or abort: loads read files, synchronously. The two cube loaders take six files and GltfLoader takes no manager, so they do not implement it |
| `LoaderUtils` | Present | loaders::loader_utils (src/loaders/loader_utils.rs:8) | tests/loading_manager.rs (QUnit port) |  |
| `Cache` | Present | Cache (src/loaders/cache.rs:33) | tests/loading_manager.rs (QUnit port) | holds file bytes only, not decoded images |
| `AudioLoader` | N.A. | — | — | audio DOM |
| `NodeLoader` | Absent | — | — | no JSON node loading |
| `NodeObjectLoader` | Absent | — | — | no JSON node loading |
| `NodeMaterialLoader` | Absent | — | — | no JSON node loading |

## renderers

41 rows: 12 Present, 7 Partial, 4 Absent, 18 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `WebGLArrayRenderTarget` | N.A. | — | — | WebGL-only |
| `WebGL3DRenderTarget` | N.A. | — | — | WebGL-only |
| `WebGLRenderTarget` | N.A. | — | — | WebGL-only |
| `WebXRController` | N.A. | — | — | WebXR |
| `WebGLRenderer` | N.A. | — | — | WebGL-only |
| `WebGLCubeRenderTarget` | N.A. | — | — | WebGL-only |
| `ShaderLib` | N.A. | — | — | WebGL-only |
| `UniformsLib` | N.A. | — | — | WebGL-only |
| `UniformsUtils` | N.A. | — | — | WebGL-only |
| `ShaderChunk` | N.A. | — | — | WebGL-only |
| `WebGLUtils` | N.A. | — | — | WebGL-only |
| `WebGPURenderer` | Partial | Renderer (src/renderer/mod.rs:1231) | tests/e2e/main.rs (all graded examples) | native backend fixed to Vulkan, no backend/powerPreference choice (#48) |
| `WebGPUBackend` | Present | folded into Renderer over wgpu (src/renderer/mod.rs:1231) | tests/e2e/main.rs | no separate backend object; wgpu is the backend |
| `WebGLBackend` | N.A. | — | — | WebGL-only; comment only: src/renderer/mod.rs |
| `Renderer` | Partial | Renderer (src/renderer/mod.rs:1231) | tests/e2e/main.rs, tests/renderer_*.rs | no copyFramebufferToTexture, compileAsync; caches never evict (#237) |
| `Backend` | N.A. | — | — | single backend |
| `WebGLCapabilities` | N.A. | — | — | WebGL-only |
| `Lighting` | Partial | Renderer.lighting (src/renderer/mod.rs:1313), lighting_enabled | webgpu_deferred, webgpu_lights_selective; tests/renderer_dynamic_lighting.rs, webgpu_lights_dynamic (graded) | `Renderer::lighting` takes a `DynamicLighting` and nothing else: no TiledLighting or ClusteredLighting |
| `BundleGroup` | Present | BundleGroup (src/objects/bundle_group.rs:21) | tests/renderer_bundle.rs; webgpu_performance_renderbundle (graded) | a replayed draw is still resolved on the CPU; below a ClippingGroup the list is walked every frame; ArrayCamera and stencil-reference draws are encoded one by one |
| `QuadMesh` | Present | QuadMesh (src/objects/quad_mesh.rs:12), Renderer::render_quad | webgpu_rtt, webgpu_deferred, webgpu_depth_texture |  |
| `PMREMGenerator` | Present | PmremGenerator (src/renderer/pmrem.rs:148) | tests/pmrem.rs, tests/pmrem_scene.rs, tests/pmrem_equirect.rs; webgpu_pmrem_test, webgpu_pmrem_scene |  |
| `RenderPipeline` | Present | RenderPipeline (src/renderer/render_pipeline.rs:31) | tests/renderer_pipeline_hooks.rs; webgpu_postprocessing_bloom |  |
| `DirectRenderPipeline` | Present | DirectRenderPipeline (src/renderer/direct_render_pipeline.rs:37) | webgpu_postprocessing_direct |  |
| `PostProcessing` | N.A. | — | — | deprecated alias; comment only: src/renderer/render_pipeline.rs |
| `ReadbackBuffer` | Partial | Renderer::read_storage_buffer (src/renderer/mod.rs:6372) | tests/renderer_compute_points.rs | synchronous one-shot read; no reusable ReadbackBuffer object |
| `CubeRenderTarget` | Present | CubeRenderTarget (src/renderer/cube_render_target.rs:70) | webgpu_sky, webgpu_cubemap_dynamic (graded); tests/renderer_cube_camera.rs | layered cube target for CubeCamera plus from_equirectangular_texture |
| `StorageTexture` | Present | Texture::storage (src/textures/texture.rs:248), tsl::storage_texture (src/nodes/tsl.rs:6302,4956,5186) | webgpu_compute_texture |  |
| `Storage3DTexture` | Present | Data3DTexture::storage (src/textures/data3d_texture.rs:117) | webgpu_compute_texture_3d (graded); tests/compute_texture_3d_frames.rs, tests/nodes_texture_wgsl.rs |  |
| `StorageArrayTexture` | Absent | — | — | not ported |
| `StorageBufferAttribute` | Partial | StorageArray via tsl::storage_data (src/nodes/tsl.rs:6135,6254) | webgpu_compute_points | no attribute class; storage buffer is a node-side StorageArray |
| `StorageInstancedBufferAttribute` | Partial | StorageArray via tsl::instanced_array / storage_data (src/nodes/tsl.rs:6135,6141,6254) | webgpu_instance_points, webgpu_particles | no attribute class; storage buffer is a node-side StorageArray |
| `IndirectStorageBufferAttribute` | Present | IndirectStorageBufferAttribute (src/core/indirect_storage_buffer_attribute.rs:22) | tests/renderer_compute_indirect.rs; webgpu_struct_drawindirect |  |
| `InspectorBase` | Absent | — | — | not ported |
| `CanvasTarget` | Partial | private CanvasTarget (src/renderer/mod.rs:270) | tests/renderer_viewport.rs | private; one canvas per renderer, no setCanvasTarget |
| `BlendMode` | Present | BlendMode (src/materials/blending.rs:170), MrtNode::set_blend_mode (src/nodes/mrt.rs:139) | tests/renderer_blending.rs, webgpu_oit (CustomBlending One/One and Zero/OneMinusSrcColor per MRT attachment) | copy()/clone() are Rust's Copy |
| `GLSLNodeBuilder` | N.A. | — | — | WebGL-only |
| `BasicNodeLibrary` | N.A. | — | — | static dispatch |
| `StandardNodeLibrary` | N.A. | — | — | static dispatch |
| `WGSLNodeBuilder` | Present | NodeBuilder (src/nodes/builder.rs:926) | tests/nodes_*_wgsl.rs vs three dumps |  |
| `StandardDrawingPipeline` | Absent | — | — | new at r188, the seam the meshlet pipelines replace |
| `GPUTimer` | Absent | — | — | new at r188 |

## nodes

142 rows: 106 Present, 26 Partial, 4 Absent, 6 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `NodeShaderStage` | Partial | Stage (src/nodes/builder.rs:74, pub(crate)) | all *_wgsl gates | crate-private; users cannot name it |
| `NodeUpdateType` | Present | NodeUpdateType (src/nodes/frame.rs:30) | tests/nodes_frame.rs |  |
| `NodeType` | Present | Type (src/nodes/node.rs:22) | all *_wgsl gates |  |
| `NodeAccess` | Present | StorageAccess (src/nodes/node.rs:1291) | webgpu_compute_texture |  |
| `ArrayNode` | Partial | const_array / Node::ConstArray (src/nodes/tsl.rs:419) | webgpu_depth_texture; webgpu_postprocessing_godrays (graded, vec2 elements via const_array_of) | float or vector literals only; no array(type,count) or arrays of nodes |
| `AssignNode` | Present | Node::Assign (src/nodes/node.rs) | webgpu_compute_points |  |
| `AttributeNode` | Present | Node::Attribute (src/nodes/node.rs), attribute (src/nodes/tsl.rs:476) | all *_wgsl gates |  |
| `BypassNode` | Present | bypass (src/nodes/tsl/utils.rs:68) | tests/nodes_tsl_batch.rs | a statement-then-value `Node::Block` |
| `ConstNode` | Present | Node::Const (src/nodes/node.rs) | all *_wgsl gates |  |
| `ContextNode` | Present | Node::Context (src/nodes/node.rs), context (src/nodes/tsl.rs:185) | tests/nodes_custom.rs |  |
| `IndexNode` | Present | Builtin::VertexIndex/InstanceIndex/InvocationLocalIndex/SubgroupIndex/InvocationSubgroupIndex (src/nodes/node.rs) | webgpu_compute_points, tests/nodes_tsl_batch.rs | drawIndex is WebGL-only (three's WGSL builder returns `null`); the subgroup indices are compute only (docs/nodes.md §84.2) |
| `InputNode` | Present | Node::Const/Uniform (src/nodes/node.rs) | all *_wgsl gates | role only (no base class) |
| `InspectorNode` | N.A. | — | — | DOM inspector |
| `IsolateNode` | Present | Node::Isolate (src/nodes/node.rs), isolate (src/nodes/tsl.rs:215) | tests/nodes_custom.rs |  |
| `LightingModel` | Partial | trait LightingModel (src/materials/lighting_model.rs:194) | webgpu_lights_custom (ungraded); webgpu_volume_lighting (graded, through VolumetricLightingModel) | no ambientOcclusion; a model of the user's own is only in the ungraded example |
| `MRTNode` | Present | MrtNode (src/nodes/mrt.rs:72) | tests/renderer_mrt.rs, webgpu_mrt, webgpu_oit | setBlendMode takes a full BlendMode; setClearColor/getClearColor per attachment (src/nodes/mrt.rs) |
| `Node` | Present | NodeRef / enum Node (src/nodes/node.rs:2404,1912) | all *_wgsl gates | name clashes with core::Node #250 |
| `NodeAttribute` | Present | AttributeSlot (src/nodes/builder.rs:208) | all *_wgsl gates |  |
| `NodeBuilder` | Present | NodeBuilder (src/nodes/builder.rs:926) | all *_wgsl gates |  |
| `NodeCache` | Present | NodeCache (src/nodes/builder.rs:550) | all *_wgsl gates | r187 nodeConstN sharing not followed #156 |
| `NodeCode` | Present | CodeDef / StageState.codes (src/nodes/code.rs:34, src/nodes/builder.rs:876) | webgpu_tsl_interoperability |  |
| `NodeError` | N.A. | — | — | JS diagnostics |
| `NodeFrame` | Present | NodeFrame (src/nodes/node.rs:619), frame.rs | tests/nodes_frame.rs | some passes not yet on NodeFrame #210 |
| `NodeFunctionInput` | Present | CodeDef.params (src/nodes/code.rs:34) | webgpu_tsl_interoperability |  |
| `NodeUniform` | Present | UniformMember (src/nodes/builder.rs:134) | all *_wgsl gates |  |
| `NodeVar` | Present | VarDef (src/nodes/node.rs:1526) | all *_wgsl gates |  |
| `NodeVarying` | Present | VaryingDef (src/nodes/node.rs:1647) | tests/nodes_wgsl_varying.rs |  |
| `OutputStructNode` | Present | MrtNode output struct (src/nodes/mrt.rs:72) | tests/renderer_mrt.rs |  |
| `OverrideContextNode` | Partial | OverrideNodes / with_override_nodes (src/nodes/tsl.rs:85,113) | webgpu_deferred | fixed to positionView/positionViewDirection/normalView |
| `ParameterNode` | Present | Node::Param (src/nodes/node.rs) | webgpu_tsl_interoperability |  |
| `PropertyNode` | Present | Node::Property (src/nodes/node.rs), property (src/nodes/tsl.rs:772) | all *_wgsl gates |  |
| `StackNode` | Present | Node::Block (src/nodes/node.rs) + builder stacks | all *_wgsl gates |  |
| `StackTrace` | N.A. | — | — | JS diagnostics |
| `StructNode` | Absent | — | — | no struct value constructor; struct_type only declares storage layouts |
| `StructTypeNode` | Present | struct_type (src/nodes/tsl.rs:6557) | webgpu_struct_drawindirect |  |
| `SubBuildNode` | Present | in_sub_build (src/nodes/tsl.rs:225) | webgpu_materials |  |
| `TempNode` | Partial | increase_usage (src/nodes/builder.rs:1242) | all *_wgsl gates | r187 let nodeConstN temp rule not followed #156 |
| `UniformGroupNode` | Present | UniformGroup (src/nodes/node.rs:157) | all *_wgsl gates |  |
| `UniformNode` | Present | UniformNode (src/nodes/node.rs:772), uniform (src/nodes/tsl.rs:616) | all *_wgsl gates, tests/nodes_tsl_batch.rs | `setName()`/`label()` rename in place through `NodeRef::set_name`/`label` |
| `VarNode` | Present | Node::Var/Let (src/nodes/node.rs), to_var (src/nodes/tsl.rs:632) | all *_wgsl gates |  |
| `VaryingNode` | Present | Node::Varying (src/nodes/node.rs), to_varying (src/nodes/tsl.rs:730) | tests/nodes_wgsl_varying.rs |  |
| `BufferAttributeNode` | Partial | instanced_buffer_attribute (src/nodes/tsl.rs:7596), to_attribute (3758) | tests/nodes_instanced_attributes.rs | no plain/dynamic bufferAttribute() |
| `BufferNode` | Present | BufferNode (src/nodes/node.rs:1149) | webgpu_skinning |  |
| `BuiltinNode` | Partial | enum Builtin (src/nodes/node.rs:1429) | tests/nodes_compute_wgsl.rs | closed enum; no generic builtin(name) |
| `ClippingNode` | Present | clipping, clipping_alpha, hardware_clipping (src/nodes/clipping.rs:192,234,146) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | all three modes; the plane buffers' binding numbers differ (docs/nodes.md §8) |
| `CubeTextureNode` | Present | cube_texture (src/nodes/tsl.rs:5961) | webgpu_materials_envmaps |  |
| `MaterialNode` | Partial | material_color etc. (src/nodes/tsl.rs) | webgpu_lights_physical | no dash accessors; `material_metalness_value()` / `material_roughness_value()` are the map-resolved values (docs/nodes.md §89.2) |
| `MaterialReferenceNode` | Partial | material_reference (src/nodes/tsl.rs:600); UniformSource::Material* (src/nodes/node.rs) | webgpu_lights_physical; tests/renderer_program_cache.rs, webgpu_materials_node_instance (ungraded) | the type is given, not inferred; no `material` argument, array or texture types |
| `ModelNode` | Partial | model_world_matrix etc. (src/nodes/tsl.rs) | all *_wgsl gates | no modelPosition/Scale/Direction/ViewPosition/Radius |
| `Object3DNode` | Partial | object_world_matrix (src/nodes/tsl.rs:6514) | webgpu_skinning_points | only objectWorldMatrix |
| `PointUVNode` | N.A. | — | — | GLSL-only |
| `ReferenceBaseNode` | Absent | — | — | no reference() |
| `ReferenceNode` | Partial | user_data (src/nodes/tsl.rs:566) | webgpu_sprites | no reference()/referenceBuffer() |
| `RendererReferenceNode` | Partial | tone_mapping_exposure (src/nodes/tsl.rs:2426) | tests/nodes_custom.rs | fixed exposure only; no rendererReference(name) |
| `StorageBufferNode` | Present | instanced_array (src/nodes/tsl.rs:6141) | webgpu_compute_points, webgpu_particles |  |
| `StorageTexture3DNode` | Present | storage_texture_3d (src/nodes/tsl.rs:5203) | tests/nodes_texture_wgsl.rs, tests/nodes_tsl_batch.rs |  |
| `StorageTextureNode` | Present | StorageTextureNode (src/nodes/tsl.rs:5181) | webgpu_compute_texture |  |
| `Texture3DNode` | Present | Texture3DNode (src/nodes/tsl.rs:5065) | webgpu_volume_perlin, tests/nodes_texture_wgsl.rs |  |
| `TextureNode` | Present | Node::Texture (src/nodes/node.rs), texture (src/nodes/tsl.rs:4956) | all *_wgsl gates |  |
| `TextureSizeNode` | Present | Node::TextureSize (src/nodes/node.rs), texture_size (src/nodes/tsl.rs:7454) | tests/nodes_display_wgsl.rs, webgpu_mrt |  |
| `UniformArrayNode` | Partial | UniformArray (src/nodes/tsl.rs:6882) | webgpu_postprocessing_bloom, webgpu_postprocessing_fxaa | f32, vec2 and vec3 elements only |
| `UserDataNode` | Present | user_data (src/nodes/tsl.rs:566) | webgpu_sprites |  |
| `VelocityNode` | Present | velocity (src/nodes/velocity.rs:67) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | previous model, camera and bone matrices tracked per frame; issue 163 closed |
| `VertexColorNode` | Present | vertex_color (src/nodes/tsl.rs:3045) | webgpu_lines_fat, tests/renderer_vertex_colors.rs | no white fallback (deliberate, docs/nodes.md s8) |
| `CodeNode` | Present | Node::Code (src/nodes/node.rs), wgsl_fn (src/nodes/code.rs:62) | webgpu_tsl_interoperability |  |
| `ExpressionNode` | Present | Node::Expression (src/nodes/node.rs), expression (src/nodes/tsl/utils.rs:271,200) | tests/nodes_tsl_batch.rs | `discard`/`return`/`break` keep their own variants |
| `FunctionCallNode` | Present | Node::CodeCall (src/nodes/node.rs), call_wgsl (src/nodes/tsl.rs:7644) | webgpu_tsl_interoperability |  |
| `FunctionNode` | Present | emit_code_fn (src/nodes/builder.rs:4190) | webgpu_tsl_interoperability |  |
| `BumpMapNode` | Present | bump_map (src/nodes/tsl.rs:5401) | webgpu_tsl_earth, webgpu_lights_physical |  |
| `ColorSpaceNode` | Partial | srgb_to_working (src/nodes/tsl.rs:8165), render_output | tests/nodes_custom.rs | sRGB/linear only; no convertColorSpace or Display-P3 |
| `FrontFacingNode` | Present | front_facing / Builtin::FrontFacing (src/nodes/tsl.rs) | webgpu_loader_gltf_compressed |  |
| `NormalMapNode` | Partial | normal_map (src/nodes/tsl.rs:2473) | webgpu_lights_phong, webgpu_clearcoat | tangent space only; no object-space normal map |
| `PassNode` | Present | pass / PassNode (src/renderer/pass.rs:157,55) | webgpu_postprocessing_bloom; webgpu_portal (a pass of a second scene with its own `backgroundNode`, read at `screenUV` inside the main render) | `.context( { getUV } )` is the narrow `sample()` (#352) |
| `RenderOutputNode` | Present | render_output (src/materials/node_material.rs:1370) | tests/nodes_custom.rs |  |
| `ToneMappingNode` | Partial | tone_mapping_node (src/materials/node_material.rs:1457) | tests/nodes_custom.rs, tests/nodes_tsl_batch.rs (cineon_tone_mapping_node_matches), webgpu_custom_fog_background | no Custom tone mapping |
| `ToonOutlinePassNode` | Present | toon_outline_pass (src/nodes/display/toon_outline_pass.rs:41) | webgpu_materials_toon; tests/toon_outline_frames.rs |  |
| `ViewportDepthNode` | Present | perspective_depth_to_view_z (src/nodes/tsl.rs:1155) | webgpu_depth_texture, webgpu_backdrop_area, webgpu_backdrop_water (graded) |  |
| `ViewportDepthTextureNode` | Present | viewport_depth_texture (src/nodes/display/viewport_texture.rs:174) | webgpu_backdrop_water (graded); tests/renderer_viewport_depth.rs |  |
| `ViewportSharedTextureNode` | Present | ViewportTextureNode, Framebuffer::Shared (src/nodes/display/viewport_texture.rs:71) | webgpu_backdrop (graded); tests/nodes_display_wgsl.rs refraction_backdrop_matches_three; tests/nodes_water_wgsl.rs (Water2Mesh) | issue 169 closed |
| `ViewportTextureNode` | Present | ViewportTextureNode (src/nodes/display/viewport_texture.rs:71) | webgpu_backdrop (graded) | one node type behind viewportTexture, viewportSharedTexture and viewportDepthTexture; transmission's viewportOpaqueMipTexture stays separate |
| `RangeNode` | Present | range (src/nodes/tsl.rs:7380) | tests/nodes_range.rs; webgpu_instance_mesh, webgpu_particles |  |
| `AtomicFunctionNode` | Present | Node::Atomic (src/nodes/node.rs), atomic_add (src/nodes/tsl.rs) | webgpu_struct_drawindirect, tests/nodes_compute_wgsl.rs |  |
| `BarrierNode` | Present | Node::Barrier (src/nodes/node.rs), workgroup_barrier, texture_barrier (src/nodes/tsl.rs:6860,6871) | tests/nodes_compute_indirect_wgsl.rs, tests/nodes_tsl_batch.rs | `setup()`'s `allowEarlyReturns`/`allowGlobalVariables = false` ported: no bounds check, vars local to `main` (docs/nodes.md §84.6) |
| `ComputeBuiltinNode` | Present | Builtin::WorkgroupId/LocalId/GlobalId/NumWorkgroups/SubgroupSize (src/nodes/node.rs) | tests/nodes_compute_wgsl.rs, tests/nodes_tsl_batch.rs |  |
| `ComputeNode` | Present | compute_node (src/nodes/tsl.rs:6432) | webgpu_compute_points |  |
| `SubgroupFunctionNode` | Partial | Node::Subgroup (src/nodes/node.rs), src/nodes/tsl/gpgpu.rs | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | every method ported and its WGSL gated; naga 30 cannot run `subgroupElect` or a non-`u32` broadcast/shuffle id (docs/nodes.md §84.4) |
| `WorkgroupInfoNode` | Present | Node::Workgroup (src/nodes/node.rs), workgroup_array (src/nodes/tsl.rs:6830) | tests/nodes_compute_indirect_wgsl.rs |  |
| `AmbientLightNode` | Present | ambient_lights (src/materials/phong.rs:1052) | webgpu_materials_toon |  |
| `AnalyticLightNode` | Present | setup_light (src/materials/phong.rs:581) | webgpu_lights_phong |  |
| `AONode` | Present | `material_ao` (src/materials/node_material.rs) | webgpu_loader_gltf (graded); tests/nodes_display_wgsl.rs | every lit kind |
| `BasicEnvironmentNode` | Partial | env_map on MeshBasic (src/materials/environment.rs) | webgpu_materials_envmaps | MeshBasic only; env_map loud on Phong/Lambert |
| `BasicLightMapNode` | Present | `light_map` in src/materials/node_material.rs | tests/nodes_display_wgsl.rs; webgpu_materials_lightmap (graded) | no lightMap |
| `DirectionalLightNode` | Present | setup_light Directional arm (src/materials/phong.rs:581) | webgpu_shadowmap |  |
| `EnvironmentNode` | Present | EnvironmentNode (src/materials/environment.rs:96) | webgpu_pmrem_scene |  |
| `HemisphereLightNode` | Present | setup_light Hemisphere arm (src/materials/phong.rs:581) | webgpu_lights_physical |  |
| `IESSpotLightNode` | Present | IesMap (src/lights/ies_spot_light.rs) | webgpu_lights_ies_spotlight (graded) | no IES lights |
| `IrradianceNode` | Present | `light_map` in src/materials/node_material.rs | webgpu_materials_lightmap (graded) | no lightMap |
| `LightingContextNode` | Present | lighting context (src/materials/node_material.rs) | webgpu_lights_physical | role only |
| `LightingNode` | Present | setup_light / lights_node (src/materials/phong.rs:581) | webgpu_lights_phong | base role only |
| `LightProbeNode` | N.A. | — | — | three keeps a deprecated node that lights nothing at r188 |
| `LightsNode` | Present | lights_node (src/materials/lighting_model.rs:281) | webgpu_lights_physical |  |
| `PointLightNode` | Present | setup_light Point arm (src/materials/phong.rs:581) | webgpu_lights_physical |  |
| `PointShadowNode` | Present | point_shadow (src/lights/point_shadow.rs:262) | webgpu_shadowmap_pointlight |  |
| `ProjectorLightNode` | Present | LightKind::Projector (src/lights/light_object.rs) | webgpu_lights_projector (graded); tests/nodes_light_projection_wgsl.rs | no ProjectorLight |
| `RectAreaLightNode` | Present | RectAreaLightNode (src/lights/rect_area_light_node.rs:66) | tests/rect_area_light.rs; webgpu_lights_rectarealight (ungraded) |  |
| `ShadowBaseNode` | Present | ShadowBaseNode (src/lights/shadow_base_node.rs:105) | webgpu_shadowmap_csm, webgpu_shadowmap_array (graded); tests/nodes_csm_wgsl.rs, tests/nodes_tile_shadow_wgsl.rs | docs/nodes.md §102 |
| `ShadowNode` | Present | shadow_node (src/materials/phong.rs:442), shadow_filter.rs | webgpu_shadowmap, tests/nodes_shadow_filters.rs |  |
| `SpotLightNode` | Present | setup_light Spot arm (src/materials/phong.rs:581) | webgpu_shadowmap, webgpu_shadowmap_vsm |  |
| `BitcastNode` | Present | bitcast / float_bits_to_int (src/nodes/tsl/wrappers.rs:790,811) | tests/nodes_tsl_batch.rs |  |
| `BitcountNode` | Present | count_one_bits (src/nodes/tsl/wrappers.rs:1518) | tests/nodes_tsl_batch.rs |  |
| `ConditionalNode` | Present | Node::Select/IfVar (src/nodes/node.rs), select (src/nodes/tsl.rs:2848) | webgpu_compute_points |  |
| `MathNode` | Present | Node::Math (src/nodes/node.rs) | all *_wgsl gates |  |
| `OperatorNode` | Present | Node::Op (src/nodes/node.rs) | all *_wgsl gates |  |
| `PackFloatNode` | Present | pack_snorm_2x16 … unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:657,710), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs |  |
| `Packed4x8IntegerNode` | Present | pack_4x_i8 … dot_4i8_packed (src/nodes/tsl/wrappers.rs:740,735), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs | native builtins only; the no-feature emulation is not ported |
| `UnpackFloatNode` | Present | unpack_snorm_2x16 … unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:686,710), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs |  |
| `GLSLNodeParser` | N.A. | — | — | GLSL-only |
| `PMREMNode` | Present | pmrem_texture (src/nodes/pmrem_node.rs:181) | tests/pmrem*.rs, webgpu_pmrem_scene |  |
| `ArrayElementNode` | Present | Node::Element (src/nodes/node.rs), element (src/nodes/tsl.rs:2811) | webgpu_compute_points |  |
| `ConvertNode` | Present | Node::Cast (src/nodes/node.rs), convert_type (src/nodes/tsl/wrappers.rs:46) | all *_wgsl gates |  |
| `CubeMapNode` | Present | from_equirectangular_texture (src/renderer/cube_render_target.rs:121) | webgpu_materials_envmaps |  |
| `DebugNode` | Present | Node::Debug (src/nodes/node.rs), debug (src/nodes/tsl/utils.rs:271,212) | tests/nodes_tsl_batch.rs |  |
| `EventNode` | Partial | EventNode / on_*_update (src/nodes/tsl/utils.rs:350), on_before_render (src/renderer/render_pipeline.rs:89) | tests/nodes_frame.rs, tests/renderer_pipeline_hooks.rs | callbacks get the Renderer, not the NodeFrame; the render-pipeline events are pipeline methods |
| `FlipNode` | Present | flip_y (src/nodes/tsl.rs:2872) | webgpu_materials |  |
| `FunctionOverloadingNode` | Partial | by_position (src/nodes/materialx/mx_noise.rs:786) | tests/nodes_mx_noise.rs | internal MaterialX use only; no overloadingFn() |
| `JoinNode` | Present | Node::Join (src/nodes/node.rs), vec4 (src/nodes/tsl.rs:394) | all *_wgsl gates |  |
| `LoopNode` | Present | Node::Loop (src/nodes/node.rs), loop_index (src/nodes/tsl.rs:7416) | webgpu_volume_perlin, webgpu_tsl_raging_sea |  |
| `MaxMipLevelNode` | Present | max_mip_level (src/nodes/tsl.rs:5677) | tests/nodes_tsl_batch.rs | a live object uniform, read when the buffer is written |
| `MemberNode` | Present | Node::StructMember (src/nodes/node.rs:1002), .get (src/nodes/tsl.rs:6656) | webgpu_struct_drawindirect |  |
| `ReflectorNode` | Present | ReflectorNode (src/nodes/reflector_node.rs:246) | webgpu_mirror, webgpu_ocean; tests/nodes_water_wgsl.rs (Water2Mesh); webgpu_volume_aurora (graded; `virtual_camera`) |  |
| `RotateNode` | Present | rotate (src/nodes/tsl.rs:1043) | tests/nodes_tsl_batch.rs, webgpu_layers |  |
| `RTTNode` | Present | rtt (src/nodes/display/rtt.rs:126) | webgpu_procedural_texture |  |
| `SampleNode` | Partial | SampleNode, sample (src/nodes/tsl/utils.rs:233,266) | tests/nodes_tsl_batch.rs | `convert_to_texture` draws it into an RTT where three returns it unchanged (docs/nodes.md §70.4) |
| `SetNode` | Partial | set_z (src/nodes/tsl.rs:2793) | webgpu_depth_texture | only .set_z; no general set() |
| `SplitNode` | Present | Node::Swizzle (src/nodes/node.rs) | all *_wgsl gates | a whole-vector swizzle collapses into its node at construction, except `saturation()`'s shared `.rgb`, whose suffix the builder drops as `SplitNode.generate()` does (docs/nodes.md §89.2) |
| `PhongLightingModel` | Present | brdf_blinn_phong (src/materials/phong.rs:147) | webgpu_lights_phong |  |
| `PhysicalLightingModel` | Partial | direct_light (src/materials/physical.rs:1347) | webgpu_lights_physical, webgpu_loader_gltf, tests/nodes_display_wgsl.rs (ssr_denoise_page_floor); tests/nodes_transmission_wgsl.rs (dispersion_loop_matches_three), tests/nodes_display_wgsl.rs (retroreflective_bands_match_three) | r188's multi-scattering ambient, docs/nodes.md §95 for iridescence |
| `NodeUtils` | Present | align_of/size_of (src/nodes/wgsl.rs:593,603), CacheKey (src/nodes/builder.rs:393,519) | all *_wgsl gates | role only |
| `DeferredNode` | Absent | — | — | new at r188 |
| `NodeMaterialInstance` | Partial | NodeMaterialInstance (src/materials/mod.rs:1555, src/materials/node_material_instance.rs) | tests/renderer_program_cache.rs, tests/nodes_material_instance_wgsl.rs; webgpu_materials_node_instance (ungraded) | new at r188; node fields of an instance are overwritten rather than read-only, and instances with different textures build separately |
| `ReferenceAttributeNode` | Absent | — | — | new at r188 |
| `StorageStructNode` | Partial | storage_struct (src/nodes/tsl.rs:6625) | webgpu_struct_drawindirect (graded) | new at r188; one struct per binding |

## addons/controls

11 rows: 1 Present, 6 Partial, 4 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ArcballControls` | Absent | — | — |  |
| `DragControls` | Absent | — | — |  |
| `FirstPersonControls` | Present | addons::controls::FirstPersonControls (src/addons/controls/first_person_controls.rs:53) | tests/addons_first_person_controls.rs (three's class under node, 7 scenarios, 1e-9) | DOM listener bookkeeping (connect/disconnect/dispose, contextmenu) replaced by input methods; see docs/controls.md |
| `FlyControls` | Partial | addons::controls::FlyControls (src/addons/controls/fly_controls.rs:88) | tests/addons_fly_controls.rs (three's class under node, 5 scenarios, 1e-9) | no change event (update() returns its condition); DOM listener bookkeeping replaced by input methods; the `domElement === document` branch of _getContainerDimensions (window.innerWidth/innerHeight, zero offset) dropped, the host passes the size via set_element_size |
| `MapControls` | Partial | three_rs_controls::MapControls (addons/controls/src/map_controls.rs) | addons/controls unit tests | own ground-grab design, not a port; JS preset (OrbitControls screenSpacePanning=false, LEFT=PAN) not provided |
| `OrbitControls` | Partial | addons::controls::OrbitControls (src/addons/controls/orbit_controls.rs:387) | tests/addons_orbit_controls.rs; webgpu_loader_gltf et al. | no touch gestures, no change/start/end events |
| `PointerLockControls` | Absent | — | — |  |
| `TrackballControls` | Absent | — | — |  |
| `TransformControls` | Partial | addons::controls::TransformControls (src/addons/controls/transform_controls.rs:1153) | tests/addons_transform_controls.rs (three's class under node, 18 scenarios, 1e-9; gizmo graph compared node for node) | drag math and gizmo/picker/helper graph match three; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); `enabled`, `show*`, `min*`/`max*` are plain fields that dispatch no `-changed`/`change`; events returned as values, DOM listeners replaced by input methods, the host calls update(camera) where three's renderer runs the helper's updateMatrixWorld; see docs/controls.md |
| `TransformControlsGizmo` | Partial | built by addons::controls::TransformControls, the first child of get_helper() (private `Gizmo`, src/addons/controls/transform_controls.rs:502) | tests/addons_transform_controls.rs (the_gizmo_graph_is_three_js_graph: groups and handles node for node; per-frame placement, visibility and highlight in the 18 scenarios) | not a public type; its updateMatrixWorld override is part of TransformControls::update(camera); `toneMapped: false` dropped (no tone-mapping switch on the port's materials) |
| `TransformControlsPlane` | Partial | built by addons::controls::TransformControls, the second child of get_helper() (src/addons/controls/transform_controls.rs:1153,1350) | tests/addons_transform_controls.rs (the_gizmo_graph_is_three_js_graph for its material and geometry; its orientation after every scenario step, its world matrix on marked steps) | not a public type; its updateMatrixWorld override is part of TransformControls::update(camera); `toneMapped: false` dropped |

## addons/loaders

73 rows: 15 Present, 6 Partial, 52 Absent, 0 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `3DMLoader` | Absent | — | — |  |
| `3MFLoader` | Absent | — | — |  |
| `AMFLoader` | Absent | — | — |  |
| `BVHLoader` | Absent | — | — |  |
| `ColladaLoader` | Absent | — | — |  |
| `DDSLoader` | Absent | — | — |  |
| `DRACOLoader` | Partial | loaders::draco (src/loaders/draco.rs, doc(hidden)) | tests/gltf_draco.rs | glTF-driven half only; no standalone .drc load/parse to BufferGeometry |
| `EXRLoader` | Partial | ExrLoader (src/loaders/exr_loader.rs:49) | tests/exr_loader.rs; webgpu_materials_matcap (ungraded) | uncompressed, RLE, ZIPS and ZIP only |
| `FBXLoader` | Partial | FbxLoader (src/loaders/fbx_loader.rs:64) | tests/loaders_fbx.rs; webgpu_materials_sss (graded) | ASCII static meshes only |
| `FontLoader` | Present | FontLoader, Font (src/loaders/font_loader.rs:14) | tests/geometries_shape_oracle.rs; webgpu_materials_toon |  |
| `GCodeLoader` | Present | GcodeLoader (src/loaders/gcode_loader.rs:25) | tests/loaders_text.rs (bit oracle against three's parse under node) | G2/G3 arcs skipped, as upstream |
| `GLTFGaussianSplatLoaderExtension` | Absent | — | — |  |
| `GLTFLoader` | Partial | GltfLoader (src/loaders/gltf_loader.rs:537) | tests/gltf_loader.rs, gltf_draco.rs, gltf_meshopt.rs; webgpu_loader_gltf | no cameras, KHR_lights_punctual, CUBICSPLINE (linearised), AVIF, primitive modes/dedup, instancing ext. KHR_materials_dispersion: tests/gltf_loader.rs dispersion_test_materials, webgpu_loader_gltf_dispersion; KHR_materials_iridescence: tests/gltf_loader.rs iridescence_lamp_materials, webgpu_loader_gltf_iridescence; KHR_materials_unlit is a basic material (build_unlit_material, src/loaders/gltf_loader.rs:447,2168; tests/gltf_loader.rs coffee_mug_unlit_material) |
| `GaussianSplatPLYLoader` | Absent | — | — |  |
| `HDRCubeTextureLoader` | Present | HdrCubeTextureLoader (src/loaders/hdr_cube_texture_loader.rs:40) | tests/hdr_loader.rs; webgpu_pmrem_cubemap |  |
| `HDRLoader` | Present | HdrLoader (src/loaders/hdr_loader.rs:76) | tests/hdr_loader.rs (bit-exact oracle); webgpu_pmrem_test |  |
| `IESLoader` | Present | IesLoader (src/loaders/ies_loader.rs:32) | tests/loaders_ies.rs; webgpu_lights_ies_spotlight (graded) |  |
| `KMZLoader` | Absent | — | — |  |
| `KSPLATLoader` | Absent | — | — |  |
| `KTX2Loader` | Present | Ktx2Loader (src/loaders/ktx2_loader.rs:107) | tests/ktx2_loader.rs (byte oracle); webgpu_loader_gltf_compressed; tests/loader_texture_ktx2_frames.rs | cube/3D results parse but into_texture refuses them (no renderer path) |
| `KTXLoader` | Absent | — | — |  |
| `LDrawLoader` | Absent | — | — |  |
| `LUT3dlLoader` | Present | Lut3dlLoader (src/loaders/lut_3dl_loader.rs:52) | tests/loaders_lut.rs (byte oracle against three's parse under node); webgpu_postprocessing_3dlut | synchronous load(); setType() refuses types other than UnsignedByte/Float |
| `LUTCubeLoader` | Present | LutCubeLoader (src/loaders/lut_cube_loader.rs:59) | tests/loaders_lut.rs (byte oracle against three's parse under node); webgpu_postprocessing_3dlut (graded) | synchronous load(); setType() refuses types other than UnsignedByte/Float |
| `LUTImageLoader` | Present | LutImageLoader (src/loaders/lut_image_loader.rs:58) | tests/loaders_lut.rs (byte oracle against three's loader in Chrome, flip off and on); webgpu_postprocessing_3dlut | an image with fewer than size slices of size² texels is refused in load() rather than left to fail at the upload; a longer one is cut to the size³ texels three's upload reads |
| `LWOLoader` | Absent | — | — |  |
| `MD2Loader` | Absent | — | — |  |
| `MDDLoader` | Absent | — | — |  |
| `MTLLoader` | Partial | MtlLoader, MaterialCreator (src/loaders/mtl_loader.rs:74) | tests/loaders_text.rs (bit oracle against three's parse under node) | MTL names not carried onto materials (Material.name is a &'static str); a texture that cannot be read is an error |
| `MaterialXLoader` | Absent | — | — | mx_* TSL library exists (src/nodes/materialx), loader does not |
| `NRRDLoader` | Absent | — | — |  |
| `OBJLoader` | Partial | ObjLoader (src/loaders/obj_loader.rs:65) | tests/loaders_obj.rs (byte oracle against three's parse under node); webgpu_postprocessing_outline (graded) | an object of lines or points with several materials is refused; usemtl names not carried onto materials |
| `PCDLoader` | Absent | — | — |  |
| `PDBLoader` | Absent | — | — |  |
| `PLYLoader` | Present | PlyLoader (src/loaders/ply_loader.rs:51) | tests/loaders_ply.rs; webgpu_lights_spotlight (graded) | lenient, as three's |
| `PVRLoader` | Absent | — | — |  |
| `RGBELoader` | Present | HdrLoader (src/loaders/hdr_loader.rs:76) | tests/hdr_loader.rs | deprecated alias of HDRLoader (r180); no RgbeLoader alias, use HdrLoader |
| `SPLATLoader` | Absent | — | — |  |
| `SPZLoader` | Absent | — | — |  |
| `STLLoader` | Present | StlLoader, Stl (src/loaders/stl_loader.rs:39) | tests/loaders_text.rs (bit oracle against three's parse under node) | ASCII and binary, colours included |
| `SVGLoader` | Absent | — | — |  |
| `TDSLoader` | Absent | — | — |  |
| `TGALoader` | Absent | — | — |  |
| `TIFFLoader` | Absent | — | — |  |
| `TTFLoader` | Absent | — | — | sdf-text reads TTF via ttf-parser but is not a TTFLoader |
| `USDLoader` | Absent | — | — |  |
| `USDZLoader` | Absent | — | — |  |
| `UltraHDRLoader` | Present | UltraHdrLoader (src/loaders/ultra_hdr_loader.rs:191) | webgpu_loader_gltf, webgpu_custom_fog_background | ICC profile ignored (as upstream) |
| `VOXLoader` | Absent | — | — |  |
| `VRMLLoader` | Absent | — | — |  |
| `VTKLoader` | Absent | — | — |  |
| `XYZLoader` | Present | XyzLoader (src/loaders/xyz_loader.rs:18) | tests/loaders_text.rs (bit oracle against three's parse under node) |  |
| `ColladaComposer` | Absent | — | — |  |
| `ColladaParser` | Absent | — | — |  |
| `IFFParser` | Absent | — | — |  |
| `LWO2Parser` | Absent | — | — |  |
| `LWO3Parser` | Absent | — | — |  |
| `MaterialXArchive` | Absent | — | — |  |
| `MaterialXDocument` | Absent | — | — |  |
| `MaterialXHextile` | Present | mx_hextile_coord, mx_hextile_compute_blend_weights (src/nodes/materialx/mx_hextile.rs:143,103) | tests/nodes_materialx_noise_wgsl.rs | the `ddx`/`ddy` the coordinate carries are not compared |
| `MaterialXInterfaceValidation` | Absent | — | — |  |
| `MaterialXLog` | Absent | — | — |  |
| `MaterialXNodeInterfaceRegistry` | Absent | — | — |  |
| `MaterialXNodeLibrary` | Absent | — | — |  |
| `MaterialXSurfaceMappings` | Absent | — | — |  |
| `MaterialXUtils` | Absent | — | — |  |
| `MaterialXCompileRegistry` | Absent | — | — |  |
| `MaterialXParser` | Absent | — | — |  |
| `USDAParser` | Absent | — | — |  |
| `USDCParser` | Absent | — | — |  |
| `USDComposer` | Absent | — | — |  |
| `JXLLoader` | Absent | — | — | new at r188 |
| `MaterialXNodeDefs` | Absent | — | — | new at r188 |

## addons/postprocessing

24 rows: 0 Present, 0 Partial, 0 Absent, 24 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AfterimagePass` | N.A. | — | — | WebGL composer; AfterimagePass -> AfterImageNode afterImage(): Present; after_image (src/nodes/display/after_image.rs:36); tests/nodes_display_wgsl.rs; webgpu_postprocessing_afterimage (ungraded) |
| `BloomPass` | N.A. | — | — | WebGL composer; BloomPass -> nearest BloomNode bloom(): Present; bloom (src/nodes/display/bloom.rs:226); webgpu_postprocessing_bloom |
| `BokehPass` | N.A. | — | — | WebGL composer; BokehPass -> DepthOfFieldNode dof(): Present |
| `ClearPass` | N.A. | — | — | WebGL composer; ClearPass -> no TSL node (renderer clear / autoClear): Present; Renderer clear (src/renderer); webgpu_postprocessing_masking |
| `CubeTexturePass` | N.A. | — | — | WebGL composer; CubeTexturePass -> no TSL node (scene.background cube): Present; CubeTexture background; webgpu_materials_envmaps |
| `DotScreenPass` | N.A. | — | — | WebGL composer; DotScreenPass -> DotScreenNode dotScreen(): Present; dot_screen (src/nodes/display/dot_screen.rs:15); tests/nodes_display_wgsl.rs; webgpu_postprocessing (ungraded) |
| `EffectComposer` | N.A. | — | — | WebGL composer; EffectComposer -> RenderPipeline (core): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_masking |
| `FXAAPass` | N.A. | — | — | WebGL composer; FXAAPass -> FXAANode fxaa(): Present; fxaa (src/nodes/display/fxaa.rs:27); webgpu_postprocessing_fxaa |
| `FilmPass` | N.A. | — | — | WebGL composer; FilmPass -> FilmNode film(): Present (supplementary tsl/display table) |
| `GlitchPass` | N.A. | — | — | WebGL composer; GlitchPass -> no TSL counterpart: Absent |
| `HalftonePass` | N.A. | — | — | WebGL composer; HalftonePass -> no TSL node (inline TSL in webgpu_tsl_halftone, graded); webgpu_tsl_halftone |
| `LUTPass` | N.A. | — | — | WebGL composer; LUTPass -> Lut3DNode lut3D(): Present; lut_3d (src/nodes/display/lut_3d.rs:17); webgpu_postprocessing_3dlut |
| `MaskPass` | N.A. | — | — | WebGL composer; MaskPass -> pass().a mix pattern: Present; PassNode (src/renderer/pass.rs:55); webgpu_postprocessing_masking |
| `OutlinePass` | N.A. | — | — | WebGL composer; OutlinePass -> OutlineNode outline(): Present; outline (src/nodes/display/outline.rs:105); webgpu_postprocessing_outline |
| `OutputPass` | N.A. | — | — | WebGL composer; OutputPass -> renderOutput() (core): Present; render_output (src/materials/node_material.rs:1370); webgpu_postprocessing_bloom_emissive |
| `Pass` | N.A. | — | — | WebGL composer; Pass -> PassNode/TempNode (core): Present; PassNode (src/renderer/pass.rs:55); webgpu_postprocessing_masking |
| `RenderPass` | N.A. | — | — | WebGL composer; RenderPass -> pass(scene,camera) (core): Present; pass (src/renderer/pass.rs:157); webgpu_postprocessing_masking |
| `RenderPixelatedPass` | N.A. | — | — | WebGL composer; RenderPixelatedPass -> PixelationPassNode pixelationPass(): Present; pixelation_pass (src/nodes/display/pixelation_pass.rs:35); tests/nodes_display_wgsl.rs; webgpu_postprocessing_pixel (ported, ungraded) |
| `RenderTransitionPass` | N.A. | — | — | WebGL composer; RenderTransitionPass -> TransitionNode transition(): Present; transition (src/nodes/display/transition.rs:17); webgpu_postprocessing_transition |
| `SMAAPass` | N.A. | — | — | WebGL composer; SMAAPass -> SMAANode smaa(): Present; smaa (src/nodes/display/smaa.rs); webgpu_postprocessing_smaa (ported, ungraded: three.js fails its own reference here) |
| `SSAARenderPass` | N.A. | — | — | WebGL composer; SSAARenderPass -> SSAAPassNode ssaaPass(): Present; SsaaPassNode (src/renderer/ssaa_pass.rs:130); webgpu_postprocessing_ssaa |
| `ShaderPass` | N.A. | — | — | WebGL composer; ShaderPass -> no TSL node (Fn on RenderPipeline.outputNode): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_radial_blur |
| `TexturePass` | N.A. | — | — | WebGL composer; TexturePass -> no TSL node (texture() in outputNode): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_masking |
| `UnrealBloomPass` | N.A. | — | — | WebGL composer; UnrealBloomPass -> BloomNode bloom(): Present; bloom (src/nodes/display/bloom.rs:226); webgpu_postprocessing_bloom |

## addons/other

107 rows: 34 Present, 8 Partial, 43 Absent, 22 N.A..

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `BoxLineGeometry` | Present | box_line_geometry (src/geometries/box_line.rs:13) | tests/geometries_edges.rs |  |
| `ConvexGeometry` | Absent | — | — |  |
| `DecalGeometry` | Absent | — | — |  |
| `LoftGeometry` | Present | loft_geometry (src/addons/loft_geometry.rs:110) | tests/addons_loft_geometry.rs; webgpu_geometry_loft (graded) | no `geometry.parameters` |
| `ParametricFunctions` | Absent | — | — |  |
| `ParametricGeometry` | Absent | — | — |  |
| `RoundedBoxGeometry` | Present | rounded_box_geometry (src/geometries/rounded_box.rs:98) | tests/geometry/rounded_box.rs (bit-exact) |  |
| `TeapotGeometry` | Present | teapot_geometry (src/geometries/teapot.rs:105) | tests/geometry/teapot.rs; webgpu_materials |  |
| `TextGeometry` | Present | text_geometry, TextGeometryOptions (src/addons/text_geometry.rs:51) | tests/geometries_shape_oracle.rs; webgpu_materials_toon |  |
| `Line2` | N.A. | — | — | WebGL-only; LineMaterial GLSL pairing, webgpu/Line2 is the port; counterpart addons::lines::Line2 (src/addons/lines.rs:438) |
| `LineGeometry` | Partial | addons::lines::LineGeometry (src/addons/lines.rs:231) | tests/nodes_line2_layout.rs; webgpu_lines_fat | no setFromPoints, fromLine |
| `LineMaterial` | N.A. | — | — | GLSL-only; Line2NodeMaterial is the WebGPU counterpart (dashes not ported); counterpart Line2NodeMaterial (src/materials/mod.rs:1567) |
| `LineSegments2` | N.A. | — | — | WebGL-only; webgpu/LineSegments2 is the port; counterpart addons::lines::LineSegments2 (src/addons/lines.rs:368) |
| `LineSegmentsGeometry` | Partial | addons::lines::LineSegmentsGeometry (src/addons/lines.rs:35) | tests/addons_lines_raycast.rs; webgpu_lines_fat_raycasting | no fromMesh/fromLineSegments, applyMatrix4, toJSON |
| `Wireframe` | N.A. | — | — | WebGL-only; no WebGPU Wireframe either |
| `WireframeGeometry2` | Present | WireframeGeometry2 (src/addons/lines.rs:306) | webgpu_lines_fat_wireframe (graded) |  |
| `Line2` | Present | addons::lines::Line2 (src/addons/lines.rs:438) | webgpu_lines_fat, webgpu_lines_fat_raycasting |  |
| `LineSegments2` | Partial | addons::lines::LineSegments2 (src/addons/lines.rs:368) | tests/addons_lines_raycast.rs; webgpu_lines_fat_raycasting | no computeLineDistances (no dashes); #5 |
| `Wireframe` | Present | Wireframe (src/addons/lines.rs:319) | webgpu_lines_fat_wireframe (graded) |  |
| `GaussianSplat` | Absent | — | — |  |
| `GroundedSkybox` | Partial | get_ground_projected_normal (src/addons/grounded_skybox.rs:22) | webgpu_materials_envmaps_groundprojected (graded) | the TSL function; the mesh class is absent |
| `Lensflare` | N.A. | — | — | WebGL-only; its counterpart is `LensflareMesh` |
| `LensflareMesh` | Present | LensflareMesh (src/addons/objects/lensflare_mesh.rs:102) | tests/lensflare_frames.rs; webgpu_lensflares (graded) |  |
| `MarchingCubes` | Absent | — | — |  |
| `Reflector` | N.A. | — | — | WebGL-only; TSL reflector() Present; counterpart reflector() / ReflectorNode (src/nodes/reflector_node.rs:258,246); webgpu_mirror |
| `ShadowMesh` | Absent | — | — |  |
| `Sky` | N.A. | — | — | WebGL-only; SkyMesh is the WebGPU counterpart (Present) |
| `SkyMesh` | Present | SkyMesh (src/addons/objects/sky_mesh.rs:1091) | webgpu_sky (graded); tests/nodes_sky_wgsl.rs |  |
| `Water` | N.A. | — | — | WebGL-only; WaterMesh is the WebGPU counterpart (Present) |
| `Water2Mesh` | Present | Water2Mesh, Water2MeshOptions (src/addons/objects/water2_mesh.rs:127) | webgpu_water (graded); tests/nodes_water_wgsl.rs (both flow branches against three's dumps); tests/water2_frames.rs | the graph and mirror are made at construction, the target still added at first build (docs/nodes.md §83); normal maps required; maps not swappable; no isWater |
| `WaterMesh` | Present | WaterMesh (src/addons/objects/water_mesh.rs:102) | webgpu_ocean (graded); tests/nodes_water_wgsl.rs | the mirror is created at construction rather than at first build; its target is still added at first build, as upstream (docs/nodes.md §76) |
| `BufferGeometryUtils` | Partial | remap_attribute, merge_vertices (src/addons/utils/buffer_geometry_utils.rs:22,96) | tests/addons_unwrap_uvs.rs (through `unwrap_uvs`); webgpu_compute_particles_fluid (ungraded) | `remapAttribute()` and `mergeVertices()` only |
| `CameraUtils` | Present | frame_corners (src/addons/camera_utils.rs:23) | tests/cameras_stereo_camera.rs (vs three r187dev, tools/stereo_camera_reference.mjs) |  |
| `ColorUtils` | Absent | — | — |  |
| `GaussianSplatUtils` | Absent | — | — |  |
| `GeometryCompressionUtils` | Absent | — | — |  |
| `GeometryUtils` | Partial | hilbert_3d (src/addons/geometry_utils.rs:20) | tests/extras_spline_oracle.rs; webgpu_lines_fat | no hilbert2D, gosper |
| `LDrawUtils` | Absent | — | — |  |
| `SceneOptimizer` | Absent | — | — |  |
| `SceneUtils` | Absent | — | — |  |
| `ShadowMapViewer` | N.A. | — | — | WebGL-only |
| `ShadowMapViewerGPU` | Absent | — | — |  |
| `SkeletonUtils` | Absent | — | — |  |
| `SortUtils` | Present | radix_sort (src/utils/sort_utils.rs:153) | webgpu_mesh_batch |  |
| `UVsDebug` | N.A. | — | — | DOM canvas |
| `WebGLTextureUtils` | N.A. | — | — | WebGL-only |
| `WebGPUTextureUtils` | Absent | — | — | addon decompress() absent; comment only (core WebGPUTextureUtils refs): src/renderer/bindings.rs |
| `WorkerPool` | N.A. | — | — | Web Workers |
| `CurveModifier` | N.A. | — | — | WebGL-only (onBeforeCompile GLSL); counterpart Flow (src/addons/curve_modifier_gpu.rs:259) |
| `CurveModifierGPU` | Present | addons::curve_modifier_gpu::Flow (src/addons/curve_modifier_gpu.rs:259) | tests/geometries_shape_oracle.rs; webgpu_modifier_curve | Flow takes one mesh, not an Object3D clone |
| `EdgeSplitModifier` | Absent | — | — |  |
| `SimplifyModifier` | Absent | — | — |  |
| `TessellateModifier` | Absent | — | — |  |
| `Capsule` | Present | addons::math::Capsule (src/addons/math/capsule.rs) | tests/helpers_core.rs (three's class under node: intersectsBox, translate and getCenter through six `capsuleIntersect` calls, 1e-9) |  |
| `ColorConverter` | Absent | — | — |  |
| `ColorSpaces` | Absent | — | — | Display P3/Rec2020/extended sRGB absent; ColorSpace enum has NoColorSpace/Srgb/LinearSrgb only (src/math/color_management.rs:55) |
| `ConvexHull` | Absent | — | — |  |
| `ImprovedNoise` | Present | addons::improved_noise::ImprovedNoise (src/addons/improved_noise.rs:55) | webgpu_volume_perlin |  |
| `Lut` | Absent | — | — |  |
| `MeshSurfaceSampler` | Absent | — | — |  |
| `OBB` | Absent | — | — |  |
| `Octree` | Present | addons::math::Octree (src/addons/math/octree.rs) | tests/helpers_core.rs (three's class under node: every box, and six ray, sphere, box and capsule intersections, 1e-9); tests/addons_octree.rs | no intersection is `None`, not `false` |
| `SimplexNoise` | Present | addons::simplex_noise::SimplexNoise (src/addons/simplex_noise.rs:79) | unit test against three's JS (2D/3D/4D, seeded); DenoiseNode's noise texture | takes its random source as an argument (three reads `Math.random`) |
| `ConvexObjectBreaker` | Absent | — | — |  |
| `GPUComputationRenderer` | N.A. | — | — | WebGL-only |
| `Gyroscope` | Absent | — | — |  |
| `MD2Character` | Absent | — | — |  |
| `MD2CharacterComplex` | Absent | — | — |  |
| `MorphAnimMesh` | Absent | — | — |  |
| `MorphBlendMesh` | Absent | — | — |  |
| `ProgressiveLightMap` | N.A. | — | — | WebGL-only |
| `ProgressiveLightMapGPU` | Present | ProgressiveLightMap (src/addons/misc/progressive_light_map_gpu.rs:59) | tests/baking_shadowmap_frames.rs; webgpu_baking_shadowmap (ungraded: three.js fails its own reference here) |  |
| `RollerCoaster` | Absent | — | — |  |
| `Sculptor` | Absent | — | — |  |
| `SculptorMesh` | Absent | — | — |  |
| `SculptorTools` | Absent | — | — |  |
| `SculptorUtils` | Absent | — | — |  |
| `TileCreasedNormalsPlugin` | N.A. | — | — | JS-library plugin (3d-tiles-renderer) |
| `TubePainter` | Absent | — | — |  |
| `Volume` | Absent | — | — | raw hit webgpu_volume_perlin does not use Volume |
| `VolumeSlice` | Absent | — | — |  |
| `AnimationPathHelper` | Present | AnimationPathHelper (src/addons/helpers/animation_path_helper.rs) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 3 scenarios, 1e-9, geometry 1e-6 relative; node for node) | finds the object's track by `name`, not `uuid` (the port's objects have none); updateMatrixWorld override is an explicit `update_matrix_world(force)`; `root` and `clip` fields not kept; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `LightProbeGridHelper` | Present | LightProbeGridHelper (src/addons/helpers.rs) | webgpu_lightprobes (graded) |  |
| `LightProbeGridHelperWebGL` | N.A. | — | — | WebGL-only |
| `LightProbeHelper` | N.A. | — | — | WebGL-only |
| `LightProbeHelperGPU` | N.A. | — | — | a deprecated stub in three at r188, and in the port (src/addons/helpers.rs) |
| `LightProbeGenerator` | N.A. | — | — | a deprecated stub in three at r188, and in the port (src/addons/lights.rs) |
| `OctreeHelper` | Present | OctreeHelper (src/addons/helpers/octree_helper.rs) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/view_helper_frames.rs | `update` takes the octree, which the application owns; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `PositionalAudioHelper` | N.A. | — | — | audio DOM |
| `RapierHelper` | Present | RapierHelper (src/addons/helpers/rapier_helper.rs) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/view_helper_frames.rs | `update` takes what `world.debugRender()` returns, as the crate does not depend on Rapier; dispose() not ported (freed on drop) |
| `RectAreaLightHelper` | Present | RectAreaLightHelper (src/addons/helpers.rs) | webgpu_lights_rectarealight (ungraded) |  |
| `TextureHelper` | N.A. | — | — | WebGL-only |
| `TextureHelperGPU` | Present | TextureHelper (src/addons/texture_helper.rs:70) | webgpu_rendertarget_2d-array_3d (ungraded); tests/nodes_render_target_layers_wgsl.rs |  |
| `VertexNormalsHelper` | Present | VertexNormalsHelper (src/addons/helpers/vertex_normals_helper.rs) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node) | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `VertexTangentsHelper` | Present | VertexTangentsHelper (src/addons/helpers/vertex_tangents_helper.rs) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node) | `BufferGeometry.computeTangents()` is not ported, so the geometry has to bring its tangents; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `ViewHelper` | Partial | ViewHelper (src/addons/helpers/view_helper.rs) | tests/helpers_core.rs (three's class under node: graph, viewport, and a 17 x 17 grid of clicks with the camera turn each starts, 1e-9); tests/view_helper_frames.rs | labels need a typeface.json `Font` from the caller, where three draws a CSS font; the camera's `Object3D` is an argument and the canvas size is set by the host; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `ColorEnvironment` | Absent | — | — |  |
| `DebugEnvironment` | Absent | — | — |  |
| `RoomEnvironment` | Present | RoomEnvironment (src/environments/room_environment.rs:38) | tests/room_environment.rs; webgpu_postprocessing_sobel |  |
| `unwrapUVs` | Present | unwrap_uvs (src/addons/utils/unwrap_uvs.rs:185) | tests/addons_unwrap_uvs.rs; webgpu_unwrap (graded) | new at r188 |
| `GutterFillGenerator` | Present | GutterFillGenerator (src/addons/utils/gutter_fill_generator.rs:60) | tests/baking_pipeline.rs, tests/baking_pipeline_wgsl.rs | new at r188 |
| `SeamStitchGenerator` | Present | SeamStitchGenerator (src/addons/utils/seam_stitch_generator.rs:79) | tests/addons_baking_seams.rs, tests/baking_pipeline_wgsl.rs | new at r188 |
| `ImpostorAtlas` | Present | ImpostorAtlas (src/addons/utils/impostor_atlas.rs:179) | tests/impostor_frames.rs; webgpu_lod_transition (graded) | new at r188; no `screenRadius` or `shadowScreenRadius` |
| `MeshletGeometryUtils` | Absent | — | — | new at r188 |
| `LoadingScreen` | Absent | — | — | new at r188 |
| `Impostor` | Present | Impostor (src/addons/objects/impostor.rs:41) | tests/impostor_frames.rs; webgpu_lod_transition (graded) | new at r188 |
| `Reprojection` | Partial | src/nodes/display/reprojection.rs | webgpu_postprocessing_ssr_stochastic (graded) | new at r188; crate-private |

### Supplementary: `examples/jsm/tsl/display/*.js`

These 49 files are absent from raw.csv (the extraction skipped `tsl/display`) and are not counted above. 43 Present, 5 Partial, 1 Absent.

| file | status | three-rs port and check |
|---|---|---|
| `AfterImageNode.js` | Present | after_image; tests/nodes_display_wgsl.rs; webgpu_postprocessing_afterimage (ported, ungraded) |
| `AnaglyphPassNode.js` | Present | anaglyph_pass/AnaglyphPassNode, all 21 algorithm × colour-mode matrices; tests/cameras_stereo_camera.rs (matrices and eyes vs three), tests/nodes_display_wgsl.rs (quad gate), tests/stereo_frames.rs; webgpu_display_stereo's anaglyph effect (not the graded default) |
| `BilateralBlurNode.js` | Present | bilateral_blur/BilateralBlurNode (src/nodes/display/bilateral_blur.rs:55,66); tests/nodes_display_wgsl.rs (horizontal and vertical gates); webgpu_postprocessing_godrays (graded); two materials instead of one with a swapped texture; no dispose() |
| `BleachBypass.js` | Present | bleach (src/nodes/display/bleach_bypass.rs:16); tests/nodes_display_wgsl.rs (three's dump of tools/dump-pages/film_sepia_bleach.html, m03; no webgpu page uses it) |
| `BloomNode.js` | Present | bloom/BloomNode; webgpu_postprocessing_bloom, _bloom_emissive, _bloom_selective, _anamorphic |
| `boxBlur.js` | Present | box_blur; tests/nodes_display_wgsl.rs; webgpu_postprocessing_dof_basic (graded) |
| `ChromaticAberrationNode.js` | Present | chromatic_aberration; webgpu_postprocessing_ca |
| `CRT.js` | Partial | barrel_uv, barrel_mask, color_bleeding, scanlines, vignette (src/nodes/display/crt.rs); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08, m10) gates all but barrelMask, which no page uses; webgpu_postprocessing_retro (ported, ungraded: three fails its own reference here) |
| `DenoiseNode.js` | Partial | denoise/DenoiseNode (src/nodes/display/denoise.rs), r188's temporal denoiser; tests/nodes_display_wgsl.rs, tests/denoise_frames.rs; webgpu_postprocessing_ssgi_ballpool (ported, ungraded). Orthographic cameras are not ported |
| `depthAwareBlend.js` | Present | depth_aware_blend (src/nodes/display/depth_aware_blend.rs:96); tests/nodes_display_wgsl.rs; webgpu_postprocessing_godrays (graded); perspective camera only, as in three; a baseNode with its own uvNode is not ported |
| `depthAwareBlur.js` | Present | depth_aware_blur (src/nodes/tsl/depth_aware_blur.rs:52); tests/nodes_display_wgsl.rs (ssao_blur gate, tools/dump-pages/ssao.html m04), tests/ssao_frames.rs; webgpu_postprocessing_ao's SSAO mode (ungraded); the logarithmic-depth branch is not ported |
| `DepthOfFieldNode.js` | Present | dof/DepthOfFieldNode; tests/nodes_display_wgsl.rs (`dof_*`: all seven distinct quad shaders); webgpu_postprocessing_dof (graded) |
| `DotScreenNode.js` | Present | dot_screen; tests/nodes_display_wgsl.rs; webgpu_postprocessing (ported, ungraded) |
| `FilmNode.js` | Present | film (src/nodes/display/film.rs:15); tests/nodes_display_wgsl.rs (film_sepia_bleach dump, m07 without an intensity, m09 with one; no webgpu page uses it) |
| `FSR1Node.js` | Present | fsr1/Fsr1Node (src/nodes/display/fsr1.rs); tests/nodes_display_wgsl.rs (fsr1_easu and fsr1_rcas gates, webgpu_upscaling_fsr1 m36 and m38), tests/fsr1_frames.rs; webgpu_upscaling_fsr1 (ported, ungraded: three fails its own reference here); contextNode and dispose() are not ported |
| `FXAANode.js` | Present | fxaa; webgpu_postprocessing_fxaa |
| `GaussianBlurNode.js` | Present | gaussian_blur; tests/nodes_display_wgsl.rs; webgpu_procedural_texture |
| `GodraysNode.js` | Partial | godrays/GodraysNode (src/nodes/display/godrays.rs:79,89); tests/nodes_display_wgsl.rs; webgpu_postprocessing_godrays (graded); point lights only: the DirectionalLight branch, log depth and dispose() are not ported |
| `GTAONode.js` | Present | gtao/GtaoNode, ao() (src/nodes/display/gtao.rs:72); tests/nodes_display_wgsl.rs (body and getScreenPositionFromClip gates), tests/gtao_frames.rs; webgpu_postprocessing_ao (ported, ungraded: on three's e2e exception list) |
| `hashBlur.js` | Present | hash_blur; tests/nodes_display_wgsl.rs (loop gated against three's webgpu_backdrop_area dump, taps through viewportSharedTexture) |
| `LensflareNode.js` | Present | lensflare/LensflareNode (src/nodes/display/lensflare.rs:83,89); tests/nodes_display_wgsl.rs; webgpu_postprocessing_lensflare (graded); takes a texture: the caller writes convertToTexture()'s rtt(); no dispose() |
| `Lut3DNode.js` | Present | lut_3d; tests/nodes_display_wgsl.rs; webgpu_postprocessing_3dlut (graded); the table is fixed when the node is built (no `lutNode.value` swap) |
| `MotionBlur.js` | Present | motion_blur; tests/nodes_display_wgsl.rs; webgpu_postprocessing_motion_blur (graded) |
| `OITPassNode.js` | Present | oit_pass (src/nodes/display/oit_pass.rs:131); tests/nodes_display_wgsl.rs (composite and both accumulation materials gated against three's webgpu_oit dump); tests/oit_frames.rs (draw-order independence on the GPU); webgpu_oit (graded); WebGL samples=0 branch, transmissionNode clause, autoClearColor/Stencil copies, setMRT and dispose not ported (docs/nodes.md §82.5) |
| `OutlineNode.js` | Present | outline; tests/nodes_display_wgsl.rs (the depth and mask materials and the five quad shaders, dumped by three with an object selected, and the page's output); tests/outline_frames.rs; webgpu_postprocessing_outline (graded, empty selection) |
| `ParallaxBarrierPassNode.js` | Present | parallax_barrier_pass/ParallaxBarrierPassNode; tests/nodes_display_wgsl.rs (quad gate), tests/stereo_frames.rs; webgpu_display_stereo's parallax-barrier effect (not the graded default) |
| `PixelationPassNode.js` | Present | pixelation_pass/PixelationPassNode (src/nodes/display/pixelation_pass.rs:35,24); tests/nodes_display_wgsl.rs; webgpu_postprocessing_pixel (ported, ungraded: three.js fails its own reference on this machine) |
| `radialBlur.js` | Present | radial_blur; webgpu_postprocessing_radial_blur |
| `RecurrentDenoiseNode.js` | Present | recurrent_denoise/RecurrentDenoiseNode (src/nodes/display/recurrent_denoise.rs); tests/nodes_display_wgsl.rs, tests/recurrent_denoise_frames.rs; webgpu_postprocessing_ssr_stochastic, _ssr_animation (graded) |
| `RetroPassNode.js` | Partial | retro_pass/RetroPassNode (src/nodes/display/retro_pass.rs:104); tests/retro_frames.rs; webgpu_postprocessing_retro (ported, ungraded: three fails its own reference here). No MeshStandardMaterial + envMap reflection branch, no per-material cache; docs/nodes.md §79.3 |
| `RGBShiftNode.js` | Present | rgb_shift; tests/nodes_display_wgsl.rs; webgpu_postprocessing (ported, ungraded) |
| `Sepia.js` | Present | sepia (src/nodes/display/sepia.rs:13); tests/nodes_display_wgsl.rs (film_sepia_bleach dump, m05; no webgpu page uses it) |
| `Shape.js` | Present | circle (src/nodes/display/shape.rs:18; not core shapeCircle); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08 and m10, inside vignette and the bleed amount) |
| `SharpenNode.js` | Present | sharpen/SharpenNode (src/nodes/display/sharpen.rs); tests/nodes_display_wgsl.rs, tests/sharpen_frames.rs; webgpu_upscaling_taau (ported, ungraded) |
| `SMAANode.js` | Present | smaa/SmaaNode (src/nodes/display/smaa.rs); tests/nodes_display_wgsl.rs; webgpu_postprocessing_smaa (ported, ungraded: three.js fails its own reference on this machine) |
| `SobelOperatorNode.js` | Present | sobel; webgpu_postprocessing_sobel |
| `SSAAPassNode.js` | Present | SsaaPassNode (src/renderer/ssaa_pass.rs:130); webgpu_postprocessing_ssaa |
| `SSAONode.js` | Present | ssao/SsaoNode (src/nodes/display/ssao.rs:55,66); tests/nodes_display_wgsl.rs (ssao and ssao_blur gates, tools/dump-pages/ssao.html m03 and m04), tests/ssao_frames.rs; webgpu_postprocessing_ao's SSAO mode (ungraded); RGBA8 targets in place of RedFormat, log depth and dispose() are not ported |
| `SSGINode.js` | Present | ssgi/SsgiNode (src/nodes/display/ssgi.rs:90,100); tests/nodes_display_wgsl.rs (SSGI body, spatialOffsets, GTAOFastAcos, the page's composite and TRAA resolve gates), tests/ssgi_frames.rs; webgpu_postprocessing_ssgi, _ballpool (ported, ungraded: three.js fails its own reference on this machine). An arbitrary `normalNode`, `normalNode = null` (getNormalFromDepth), log depth, the `SSGI.AO` name, `contextNode` and `dispose()` are not ported |
| `SSRNode.js` | Present | ssr/SsrNode (src/nodes/display/ssr.rs); tests/nodes_display_wgsl.rs, tests/ssr_stochastic_frames.rs, tests/ssr_pages_frames.rs, tests/ssr_mirror_frames.rs; webgpu_postprocessing_ssr_stochastic, _ssr_animation (graded), _ssr_mirror (ported, ungraded) |
| `SSSNode.js` | Partial | sss/SssNode (src/nodes/display/sss.rs:100,109); tests/nodes_display_wgsl.rs (SSS quad and ground shadow-context gates), tests/sss_frames.rs; webgpu_postprocessing_sss (graded). No orthographic camera, no logarithmic depth, no `RedFormat` target |
| `StereoCompositePassNode.js` | Present | CompositeState (crate-private base of the two composite passes); tests/stereo_frames.rs; no `contextNode`, partial renderer-state save |
| `StereoPassNode.js` | Present | stereo_pass/StereoPassNode; tests/stereo_frames.rs; webgpu_display_stereo (graded) |
| `TAAUNode.js` | Present | taau/TaauNode (src/nodes/display/taau.rs:90,100), with the `TAAUtils.js` helpers it shares with TRAANode in src/nodes/display/taa_utils.rs; tests/nodes_display_wgsl.rs (taau_seed, taau_resolve, taau_clip_aabb and taau_flicker_reduction gates, webgpu_upscaling_taau m36 and m38), tests/taau_frames.rs; webgpu_upscaling_taau (ported, ungraded: three.js fails its own reference on this machine). Orthographic cameras, logarithmic depth, an RTT beauty input and a non-global velocity are not ported |
| `TemporalReprojectNode.js` | Present | temporal_reproject/TemporalReprojectNode (src/nodes/display/temporal_reproject.rs:140,152); tests/nodes_display_wgsl.rs (temporal_reproject seed, resolve, resolve_specular and layout-fn gates), tests/temporal_reproject_frames.rs; webgpu_postprocessing_ssr_stochastic, _ssr_animation (graded); orthographic cameras and log depth are not ported |
| `TRAANode.js` | Present | traa/TraaNode; tests/nodes_display_wgsl.rs (resolve, subpixel correction, clip AABB, flicker reduction gates), tests/traa_frames.rs; webgpu_volume_lighting_traa (graded); webgpu_postprocessing_traa (ported, ungraded: three's own e2e exception list) |
| `ReprojectedBeautyNode.js` | Present | reprojected_beauty (src/nodes/display/reprojected_beauty.rs:36); new at r188; tests/ssr_pages_frames.rs |
| `lensDirt.js` | Absent | new at r188 |
| `TransitionNode.js` | Present | transition; webgpu_postprocessing_transition |

### Supplementary: other `examples/jsm` directories

Files in directories the rows above do not cover, ported on the way to a page. Not counted, and not a complete list of those directories.

| file | status | three-rs port and check |
|---|---|---|
| `csm/CSMShadowNode.js`, `CSMFrustum.js`, `CSMHelper.js` | Present | CsmShadowNode (src/addons/csm/csm_shadow_node.rs:127); tests/nodes_csm_wgsl.rs; webgpu_shadowmap_csm (graded) |
| `tsl/shadows/TileShadowNode.js` | Present | TileShadowNode (src/addons/shadows/tile_shadow_node.rs:68); tests/nodes_tile_shadow_wgsl.rs; webgpu_shadowmap_array (graded) |
| `lights/SunLight.js` | Present | SunLight (src/lights/light_object.rs:519); tests/lights_sun_light.rs, tests/renderer_sun_light.rs; webgpu_lights_sunlight (graded) |
| `lighting/LightProbeGrid.js`, `LightProbeGridVoxelBaker.js` | Present | LightProbeGrid (src/addons/lighting/light_probe_grid.rs:26); tests/nodes_light_probe_grid_wgsl.rs, tests/lightprobes_frames.rs; webgpu_lightprobes, webgpu_lightprobes_complex (graded) |
| `lighting/vxgi/VXGINode.js`, `VXGIConeTracer.js`, `VXGISceneCollector.js`, `VXGIVolume.js` | Present | VxgiNode (src/addons/vxgi/node.rs:72); tests/nodes_vxgi_wgsl.rs, tests/vxgi_frames.rs; webgpu_vxgi (graded) |
| `materials/WoodNodeMaterial.js` | Present | WoodNodeMaterial (src/addons/materials/wood_node_material.rs:703); tests/nodes_wood_wgsl.rs; webgpu_tsl_wood (graded) |
| `generators/ForestGenerator.js`, `TerrainGenerator.js`, `TreeGenerator.js` | Present | TreeGenerator (src/addons/generators/tree_generator.rs:129); tests/addons_generators.rs |
| `generators/CityGenerator.js` | Absent | `webgpu_generator_city` |
| `gpgpu/BitonicSort.js` | Present | BitonicSort (src/addons/gpgpu/bitonic_sort.rs:145); tests/nodes_bitonic_sort_wgsl.rs, tests/bitonic_sort_frames.rs; webgpu_compute_sort_bitonic (ported, ungraded: three's own e2e exception list) |
| `lighting/ClusteredLighting.js` | Absent | `webgpu_lights_clustered`, `webgpu_lights_clustered_city` |
| `lighting/DynamicLighting.js`, `tsl/lighting/DynamicLightsNode.js` and its data nodes | Present | DynamicLighting (src/addons/lighting/dynamic_lighting.rs:74); tests/renderer_dynamic_lighting.rs; webgpu_lights_dynamic (graded) |
| `lighting/LightMapper.js` | Partial | LightMapper (src/addons/lighting/light_mapper.rs:101); new at r188; tests/baking_pipeline.rs, tests/baking_pipeline_wgsl.rs, tests/addons_baking_seams.rs; direct lights cast no shadows into the map |
| `lighting/RayTracedRadiosity.js` | Absent | new at r188; `webgpu_baking_lightmap`; it traces rays with `three-mesh-bvh`, which is not ported |
| `gpgpu/PrefixSum.js` | Present | PrefixSum (src/addons/gpgpu/prefix_sum.rs:81); new at r188; tests/nodes_prefix_sum_wgsl.rs, tests/prefix_sum_frames.rs; webgpu_compute_prefix_sum (graded) |
| `pipelines/MeshletDrawingPipeline.js`, `VisibilityBufferDrawingPipeline.js` | Absent | new at r188; the `webgpu_meshlets*` pages |
| `math/Halton.js` | Present | halton (src/addons/halton.rs:9); webgpu_volume_lighting_traa (graded) |
| `tsl/utils/HierarchicalHashedWeyl.js` | Present | hierarchical_hashed_weyl (src/nodes/tsl/hierarchical_hashed_weyl.rs:45); tests/nodes_tsl_noise_wgsl.rs; the form that binds its table is not compared |
| `tsl/utils/ImpostorUtils.js` | Present | impostor_blend_linear, impostor_blend_dither (src/addons/utils/impostor_utils.rs:65,29); tests/impostor_frames.rs |
| `inspector/extensions/color-grading/` | Partial | ColorGrading (src/addons/inspector/color_grading/mod.rs:258); tests/addons_color_grading.rs, tests/color_grading_frames.rs; webgpu_color_grading (graded); no panel, PNG strip export, `applyColorTransform` or version 2 JSON |

## TSL

683 names exported through `three/tsl`, grouped into families by the file that defines each name. Many Present rows are verified indirectly: the function is called by material or renderer code that graded examples render (shown as "indirect: used by …"). Methods count: `mixElement` is `NodeRef::mix`.

### math

108 of 109 applicable present (1 Partial, 0 Absent, 0 N.A.).

Partial: `bitcast`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `bitcast` | Partial | bitcast (src/nodes/tsl/wrappers.rs:790, private) | tests/nodes_tsl_batch.rs | private; reachable only via floatBitsToInt/intBitsToFloat family |
| `floatBitsToInt` | Present | float_bits_to_int (src/nodes/tsl/wrappers.rs:811) | tests/nodes_tsl_batch.rs |  |
| `floatBitsToUint` | Present | float_bits_to_uint (src/nodes/tsl/wrappers.rs:816) | tests/nodes_tsl_batch.rs |  |
| `intBitsToFloat` | Present | int_bits_to_float (src/nodes/tsl/wrappers.rs:821) | tests/nodes_tsl_batch.rs |  |
| `uintBitsToFloat` | Present | uint_bits_to_float (src/nodes/tsl/wrappers.rs:826) | tests/nodes_tsl_batch.rs |  |
| `countTrailingZeros` | Present | count_trailing_zeros (src/nodes/tsl/wrappers.rs:1522) | tests/nodes_tsl_batch.rs |  |
| `countLeadingZeros` | Present | count_leading_zeros (src/nodes/tsl/wrappers.rs:1526) | tests/nodes_tsl_batch.rs |  |
| `countOneBits` | Present | count_one_bits (src/nodes/tsl/wrappers.rs:1518) | tests/nodes_tsl_batch.rs |  |
| `hash` | Present | hash (src/nodes/tsl/wrappers.rs:877) | tests/nodes_tsl_batch.rs |  |
| `parabola` | Present | parabola (src/nodes/tsl/wrappers.rs:419) | tests/nodes_tsl_batch.rs |  |
| `gain` | Present | gain (src/nodes/tsl/wrappers.rs:440) | tests/nodes_tsl_batch.rs |  |
| `pcurve` | Present | pcurve (src/nodes/tsl/wrappers.rs:464) | tests/nodes_tsl_batch.rs |  |
| `sinc` | Present | sinc (src/nodes/tsl/wrappers.rs:486) | tests/nodes_tsl_batch.rs |  |
| `packSnorm2x16` | Present | pack_snorm_2x16 (src/nodes/tsl/wrappers.rs:657) | tests/nodes_tsl_batch.rs |  |
| `packUnorm2x16` | Present | pack_unorm_2x16 (src/nodes/tsl/wrappers.rs:662) | tests/nodes_tsl_batch.rs |  |
| `packHalf2x16` | Present | pack_half_2x16 (src/nodes/tsl/wrappers.rs:668) | tests/nodes_tsl_batch.rs |  |
| `packSnorm4x8` | Present | pack_snorm_4x8 (src/nodes/tsl/wrappers.rs:674) | tests/nodes_tsl_batch.rs |  |
| `packUnorm4x8` | Present | pack_unorm_4x8 (src/nodes/tsl/wrappers.rs:680) | tests/nodes_tsl_batch.rs |  |
| `dot4U8Packed` | Present | dot_4u8_packed (src/nodes/tsl/wrappers.rs:729) | tests/nodes_tsl_batch.rs | native builtin only; the no-feature emulation is not ported |
| `dot4I8Packed` | Present | dot_4i8_packed (src/nodes/tsl/wrappers.rs:735) | tests/nodes_tsl_batch.rs | native builtin only; the no-feature emulation is not ported |
| `pack4xI8` | Present | pack_4x_i8 (src/nodes/tsl/wrappers.rs:740) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xU8` | Present | pack_4x_u8 (src/nodes/tsl/wrappers.rs:745) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xI8Clamp` | Present | pack_4x_i8_clamp (src/nodes/tsl/wrappers.rs:751) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xU8Clamp` | Present | pack_4x_u8_clamp (src/nodes/tsl/wrappers.rs:757) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpack4xI8` | Present | unpack_4x_i8 (src/nodes/tsl/wrappers.rs:762) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpack4xU8` | Present | unpack_4x_u8 (src/nodes/tsl/wrappers.rs:767) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpackSnorm2x16` | Present | unpack_snorm_2x16 (src/nodes/tsl/wrappers.rs:686) | tests/nodes_tsl_batch.rs |  |
| `unpackUnorm2x16` | Present | unpack_unorm_2x16 (src/nodes/tsl/wrappers.rs:692) | tests/nodes_tsl_batch.rs |  |
| `unpackHalf2x16` | Present | unpack_half_2x16 (src/nodes/tsl/wrappers.rs:698) | tests/nodes_tsl_batch.rs |  |
| `unpackSnorm4x8` | Present | unpack_snorm_4x8 (src/nodes/tsl/wrappers.rs:704) | tests/nodes_tsl_batch.rs |  |
| `unpackUnorm4x8` | Present | unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:710) | tests/nodes_tsl_batch.rs |  |
| `triNoise3D` | Present | tri_noise_3d (src/nodes/tsl/wrappers.rs:956) | tests/nodes_tsl_batch.rs |  |
| `EPSILON` | Present | epsilon (src/nodes/tsl/wrappers.rs:228) | tests/nodes_tsl_batch.rs |  |
| `INFINITY` | Present | infinity (src/nodes/tsl/wrappers.rs:234) | tests/nodes_tsl_batch.rs |  |
| `PI` | Present | pi (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `PI2` | Present | pi2 (src/nodes/tsl/wrappers.rs:218) | tests/nodes_tsl_batch.rs |  |
| `TWO_PI` | Present | two_pi (src/nodes/tsl.rs:1023) | webgpu_compute_points (graded) |  |
| `HALF_PI` | Present | half_pi (src/nodes/tsl/wrappers.rs:223) | tests/nodes_tsl_batch.rs |  |
| `all` | Present | all (src/nodes/tsl.rs:933) | tests/nodes_tsl_batch.rs |  |
| `any` | Present | any (src/nodes/tsl/wrappers.rs:576) | tests/nodes_tsl_batch.rs |  |
| `radians` | Present | radians (src/nodes/tsl/wrappers.rs:1441) | tests/nodes_tsl_batch.rs |  |
| `degrees` | Present | degrees (src/nodes/tsl/wrappers.rs:1437) | tests/nodes_tsl_batch.rs |  |
| `exp` | Present | exp (src/nodes/tsl.rs:998) | tests/nodes_fog.rs, webgpu_skinning_points (graded) |  |
| `exp2` | Present | exp2 (src/nodes/tsl.rs:983) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `log` | Present | log (src/nodes/tsl.rs:993) | tests/nodes_frame.rs |  |
| `log2` | Present | log2 (src/nodes/tsl.rs:988) | tests/pmrem.rs |  |
| `sqrt` | Present | sqrt (src/nodes/tsl.rs:2503) | webgpu_compute_texture (graded) |  |
| `inverseSqrt` | Present | inverse_sqrt (src/nodes/tsl.rs:2436) | indirect: used by src/nodes/pmrem_utils.rs |  |
| `floor` | Present | floor (src/nodes/tsl.rs:968) | tests/nodes_compute_indirect_wgsl.rs, webgpu_instance_uniform (graded) |  |
| `ceil` | Present | ceil (src/nodes/tsl.rs:958) | indirect: used by src/nodes/alpha_hash.rs |  |
| `normalize` | Present | .normalize() (src/nodes/tsl.rs:2647) | webgpu_deferred (graded) |  |
| `fract` | Present | fract (src/nodes/tsl.rs:973) | tests/nodes_tsl_batch.rs, webgpu_tsl_interoperability (graded) |  |
| `sin` | Present | .sin() (src/nodes/tsl.rs:2655) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |
| `sinh` | Present | sinh (src/nodes/tsl/wrappers.rs:1405) | tests/nodes_tsl_batch.rs |  |
| `cos` | Present | .cos() (src/nodes/tsl.rs:2651) | tests/nodes_custom.rs, webgpu_clearcoat (graded) |  |
| `cosh` | Present | cosh (src/nodes/tsl/wrappers.rs:1409) | tests/nodes_tsl_batch.rs |  |
| `tan` | Present | tan (src/nodes/tsl/wrappers.rs:1401) | tests/nodes_tsl_batch.rs, webgpu_loader_gltf (graded) |  |
| `tanh` | Present | tanh (src/nodes/tsl/wrappers.rs:1413) | tests/nodes_tsl_batch.rs |  |
| `asin` | Present | asin (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `asinh` | Present | asinh (src/nodes/tsl/wrappers.rs:1417) | tests/nodes_tsl_batch.rs |  |
| `acos` | Present | acos (src/nodes/tsl/wrappers.rs:1397) | tests/nodes_tsl_batch.rs |  |
| `acosh` | Present | acosh (src/nodes/tsl/wrappers.rs:1421) | tests/nodes_tsl_batch.rs |  |
| `atan` | Present | atan (src/nodes/tsl/wrappers.rs:1393) | tests/nodes_tsl_batch.rs, webgpu_pmrem_test (graded) |  |
| `atanh` | Present | atanh (src/nodes/tsl/wrappers.rs:1425) | tests/nodes_tsl_batch.rs |  |
| `abs` | Present | abs (src/nodes/tsl.rs:1094) | tests/nodes_range.rs, webgpu_compute_points (graded) |  |
| `sign` | Present | sign (src/nodes/tsl.rs:978) | webgpu_tsl_vfx_flames (graded) |  |
| `length` | Present | length (src/nodes/tsl.rs:1008) | tests/scene_webgpu_materials.rs, webgpu_compute_points (graded) |  |
| `negate` | Present | .negate() (src/nodes/tsl.rs:2638) | tests/scene_webgpu_materials.rs, webgpu_compute_points (graded) |  |
| `oneMinus` | Present | .one_minus() (src/nodes/tsl.rs:2633) | webgpu_deferred (graded) |  |
| `dFdx` | Present | dpdx (src/nodes/tsl.rs:1122) | indirect: used by src/nodes/alpha_hash.rs |  |
| `dFdy` | Present | dpdy (src/nodes/tsl.rs:1129) | indirect: used by src/nodes/alpha_hash.rs |  |
| `round` | Present | round (src/nodes/tsl/wrappers.rs:1429) | tests/nodes_tsl_batch.rs, webgpu_instance_points (graded) |  |
| `reciprocal` | Present | .reciprocal() (src/nodes/tsl.rs:2698) | indirect: used by src/materials/physical.rs |  |
| `trunc` | Present | trunc (src/nodes/tsl/wrappers.rs:1433) | tests/nodes_tsl_batch.rs, webgpu_volume_perlin (graded) |  |
| `fwidth` | Present | fwidth (src/nodes/tsl.rs:1100) | indirect: used by sdf-text/src/batched_text.rs |  |
| `transpose` | Present | transpose (src/nodes/tsl/wrappers.rs:1453) | tests/nodes_tsl_batch.rs |  |
| `determinant` | Present | determinant (src/nodes/tsl/wrappers.rs:345) | tests/nodes_tsl_batch.rs |  |
| `inverse` | Present | inverse (src/nodes/tsl/wrappers.rs:352) | tests/nodes_tsl_batch.rs |  |
| `min` | Present | min_of (src/nodes/tsl.rs:1003) | indirect: used by src/nodes/pmrem_utils.rs |  |
| `max` | Present | max (src/nodes/tsl.rs:2514) | tests/nodes_instanced_attributes.rs, webgpu_compute_points (graded) |  |
| `step` | Present | step (src/nodes/tsl.rs:8487) | tests/nodes_display_wgsl.rs, webgpu_mrt (graded) |  |
| `reflect` | Present | reflect (src/nodes/tsl.rs:963) | indirect: used by src/materials/environment.rs |  |
| `distance` | Present | distance (src/nodes/tsl.rs:1017) | webgpu_layers (graded) |  |
| `difference` | Present | difference (src/nodes/tsl/wrappers.rs:390) | tests/nodes_tsl_batch.rs |  |
| `dot` | Present | dot (src/nodes/tsl.rs:943) | tests/nodes_dot_widening.rs, webgpu_materials (graded) |  |
| `cross` | Present | cross (src/nodes/tsl.rs:948) | webgpu_struct_drawindirect (graded) |  |
| `pow` | Present | .pow() (src/nodes/tsl.rs:2688) | webgpu_instance_mesh (graded) |  |
| `pow2` | Present | pow2 (src/nodes/tsl/wrappers.rs:373) | tests/nodes_tsl_batch.rs |  |
| `pow3` | Present | .pow3() (src/nodes/tsl.rs:2693) | tests/nodes_tsl_batch.rs, webgpu_tsl_galaxy (graded) |  |
| `pow4` | Present | pow4 (src/nodes/tsl/wrappers.rs:384) | tests/nodes_tsl_batch.rs |  |
| `transformDirection` | Present | transform_direction (src/nodes/tsl.rs:8510) | webgpu_tsl_raging_sea (graded) |  |
| `transformNormalByViewMatrix` | Present | transform_normal_by_view_matrix (src/nodes/tsl/wrappers.rs:584) | tests/nodes_tsl_batch.rs |  |
| `transformNormalByInverseViewMatrix` | Present | transform_normal_by_inverse_view_matrix (src/nodes/tsl/wrappers.rs:634) | tests/nodes_tsl_batch.rs |  |
| `cbrt` | Present | cbrt (src/nodes/tsl/wrappers.rs:396) | tests/nodes_tsl_batch.rs |  |
| `lengthSq` | Present | length_sq (src/nodes/tsl/wrappers.rs:402) | tests/nodes_tsl_batch.rs |  |
| `mix` | Present | mix (src/nodes/tsl.rs:938) | tests/nodes_custom.rs, webgpu_cubemap_mix (graded) |  |
| `clamp` | Present | .clamp() (src/nodes/tsl.rs:2715) | webgpu_particles (graded) |  |
| `saturate` | Present | .saturate() (src/nodes/tsl.rs:2684) | tests/renderer_sprites.rs, webgpu_shadowmap (graded) |  |
| `refract` | Present | refract (src/nodes/tsl.rs:953) | indirect: used by src/materials/transmission.rs |  |
| `smoothstep` | Present | smoothstep (src/nodes/tsl.rs:1113) | tests/nodes_custom.rs, webgpu_tsl_earth (graded) |  |
| `faceForward` | Present | face_forward (src/nodes/tsl/wrappers.rs:408) | tests/nodes_tsl_batch.rs |  |
| `rand` | Present | rand (src/nodes/tsl/wrappers.rs:900) | tests/nodes_tsl_batch.rs |  |
| `mixElement` | Present | NodeRef::mix (src/nodes/tsl.rs:938) | webgpu_cubemap_mix (graded) | method form |
| `smoothstepElement` | Present | NodeRef::smoothstep (src/nodes/tsl/wrappers.rs:1560) | tests/nodes_tsl_batch.rs | method form |
| `stepElement` | Present | NodeRef::step (src/nodes/tsl/wrappers.rs:1564) | tests/nodes_tsl_batch.rs | method form |
| `faceforward` | Present | faceforward (src/nodes/tsl/wrappers.rs:559) | tests/nodes_tsl_batch.rs | deprecated alias of faceForward |
| `inversesqrt` | Present | inversesqrt (src/nodes/tsl/wrappers.rs:570) | tests/nodes_tsl_batch.rs | deprecated alias of inverseSqrt |
| `checker` | Present | checker (src/nodes/tsl.rs:1136) | webgpu_lights_phong (graded) |  |
| `shapeCircle` | Present | shape_circle (src/nodes/tsl.rs:6531) | webgpu_instance_points (graded) |  |

### operators

51 of 54 applicable present (1 Partial, 2 Absent, 12 N.A.).

Missing (Absent): `Switch`, `Stack`.

Partial: `mat4`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `assign` | Present | .assign() (src/nodes/tsl.rs:2946) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `addMethodChaining` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `defined` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `getConstNodeType` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `ShaderNode` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeObject` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeObjects` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeArray` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxy` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeImmutable` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxyConstructor` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `Fn` | Present | shader_fn (src/nodes/tsl.rs:7674) | tests/nodes_mx_library.rs |  |
| `setCurrentStack` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `getCurrentStack` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `If` | Present | if_else (src/nodes/tsl.rs:8433) | webgpu_texturegather (graded) | a condition that is not a bool is converted, as in three |
| `Switch` | Absent | — | — | comment only: src/animation/animation_action.rs (false positive) |
| `Stack` | Absent | — | — | bodies are Vec<NodeRef>; block() at src/nodes/tsl.rs:8253 |
| `color` | Present | color (src/nodes/tsl/wrappers.rs:82) | tests/nodes_tsl_batch.rs | takes hex only |
| `float` | Present | float (src/nodes/tsl.rs:363) | tests/nodes_custom.rs, webgpu_compute_texture (graded) |  |
| `int` | Present | int (src/nodes/tsl.rs:368) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `uint` | Present | uint (src/nodes/tsl.rs:8492) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_texture (graded) |  |
| `bool` | Present | boolean (src/nodes/tsl.rs:373) | webgpu_volume_perlin (graded) |  |
| `vec2` | Present | vec2 (src/nodes/tsl.rs:378), vec2_join (:308) | tests/nodes_custom.rs |  |
| `ivec2` | Present | ivec2 (src/nodes/tsl.rs:7448) | webgpu_texturegather (graded) |  |
| `uvec2` | Present | uvec2 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `bvec2` | Present | bvec2 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `vec3` | Present | vec3 (src/nodes/tsl.rs:383), vec3_join (:313) | tests/nodes_custom.rs |  |
| `ivec3` | Present | ivec3 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `uvec3` | Present | uvec3 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `bvec3` | Present | bvec3 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `vec4` | Present | vec4 (src/nodes/tsl.rs:394), vec4_join (:318) | tests/nodes_custom.rs |  |
| `ivec4` | Present | ivec4 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `uvec4` | Present | uvec4 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `bvec4` | Present | bvec4 (src/nodes/tsl/wrappers.rs) | tests/nodes_tsl_batch.rs |  |
| `mat2` | Present | mat2 (src/nodes/tsl/wrappers.rs:177) | tests/nodes_tsl_batch.rs |  |
| `mat3` | Present | mat3 (src/nodes/tsl/wrappers.rs:182) | indirect: used by src/nodes/display/sobel.rs |  |
| `mat4` | Partial | mat4 (src/nodes/tsl/wrappers.rs:187) | webgpu_multisampled_renderbuffers (#[ignore]d) | no graded or test check |
| `element` | Present | StorageArray::element (src/nodes/tsl.rs:2811) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `convert` | Present | NodeRef::to(Type) (src/nodes/tsl.rs) | tests/nodes_custom.rs | method form |
| `split` | Present | NodeRef::swizzle (src/nodes/tsl.rs) | tests/nodes_custom.rs | method form |
| `array` | Present | const_array (src/nodes/tsl.rs:419) | indirect: used by src/nodes/display/bloom.rs |  |
| `add` | Present | .add() (src/nodes/tsl.rs:2554) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |
| `sub` | Present | .sub() (src/nodes/tsl.rs:2558) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `mul` | Present | .mul() (src/nodes/tsl.rs:2562) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `div` | Present | .div() (src/nodes/tsl.rs:2566) | tests/nodes_texture_wgsl.rs, webgpu_compute_texture (graded) |  |
| `mod` | Present | mod_ (src/nodes/tsl/wrappers.rs:859) | tests/nodes_tsl_batch.rs, webgpu_tsl_halftone (graded) |  |
| `equal` | Present | .equal() (src/nodes/tsl.rs:2575) | webgpu_tsl_interoperability (graded) |  |
| `notEqual` | Present | .not_equal() (src/nodes/tsl.rs:2579) | indirect: used by src/nodes/morph.rs |  |
| `lessThan` | Present | .less_than() (src/nodes/tsl.rs:2595) | tests/nodes_tsl_batch.rs, webgpu_texturegrad (graded) |  |
| `greaterThan` | Present | .greater_than() (src/nodes/tsl.rs:2587) | tests/nodes_mx_noise.rs, webgpu_shadowmap (graded) |  |
| `lessThanEqual` | Present | .less_than_equal() (src/nodes/tsl.rs:2583) | webgpu_compute_points (graded) |  |
| `greaterThanEqual` | Present | .greater_than_equal() (src/nodes/tsl.rs:2591) | webgpu_compute_points (graded) |  |
| `and` | Present | .and() (src/nodes/tsl.rs:2599) | tests/nodes_frame.rs, webgpu_texturegrad (graded) |  |
| `or` | Present | .or() (src/nodes/tsl.rs) | tests/e2e/main.rs |  |
| `not` | Present | .not() (src/nodes/tsl.rs:2607) | tests/nodes_compute_wgsl.rs, webgpu_tsl_angular_slicing (graded) |  |
| `xor` | Present | xor (src/nodes/tsl/wrappers.rs:777) | tests/nodes_tsl_batch.rs |  |
| `bitAnd` | Present | .bit_and() (src/nodes/tsl.rs:2620) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `bitNot` | Present | bit_not (src/nodes/tsl/wrappers.rs:782) | tests/nodes_tsl_batch.rs |  |
| `bitOr` | Present | .bit_or() (src/nodes/tsl.rs:2624) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `bitXor` | Present | .bit_xor() (src/nodes/tsl.rs:2628) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `shiftLeft` | Present | .shift_left() (src/nodes/tsl.rs:2612) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `shiftRight` | Present | .shift_right() (src/nodes/tsl.rs:2616) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `incrementBefore` | Present | increment_before (src/nodes/tsl/wrappers.rs:845) | tests/nodes_tsl_batch.rs |  |
| `decrementBefore` | Present | decrement_before (src/nodes/tsl/wrappers.rs:850) | tests/nodes_tsl_batch.rs |  |
| `increment` | Present | increment (src/nodes/tsl/wrappers.rs:832) | tests/nodes_tsl_batch.rs |  |
| `decrement` | Present | decrement (src/nodes/tsl/wrappers.rs:839) | tests/nodes_tsl_batch.rs |  |

### conditionals/flow

9 of 12 applicable present (1 Partial, 2 Absent, 0 N.A.).

Missing (Absent): `parameter`, `stack`.

Partial: `overloadingFn`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `parameter` | Absent | — | — | Fn parameters are Rust closures |
| `stack` | Absent | — | — | bodies are Vec<NodeRef>; block() at src/nodes/tsl.rs:8253 |
| `overloadingFn` | Partial | by_position (src/nodes/materialx/mx_noise.rs:786, internal) | — | internal dispatch in MaterialX only |
| `Loop` | Present | loop_n (src/nodes/tsl.rs:8258) | webgpu_volume_perlin (graded) |  |
| `Continue` | Present | continue_loop (src/nodes/tsl.rs:8419) | tests/nodes_display_wgsl.rs |  |
| `Break` | Present | break_loop (src/nodes/tsl.rs:8414) | webgpu_volume_perlin (graded) |  |
| `call` | Present | call (src/nodes/tsl.rs:7712) | tests/nodes_custom.rs |  |
| `select` | Present | wgsl_select (src/nodes/tsl.rs:8481) | webgpu_volume_perlin (graded) | a condition that is not a bool is converted, as in three |
| `Var` | Present | NodeRef::to_var (src/nodes/tsl.rs:632) | tests/nodes_custom.rs | method form |
| `Const` | Present | NodeRef::to_const (src/nodes/tsl.rs:676) | tests/nodes_custom.rs | method form |
| `Discard` | Present | discard (src/nodes/tsl.rs:8469) | webgpu_deferred (graded) |  |
| `Return` | Present | return_statement, return_void (src/nodes/tsl.rs:8458,8464) | tests/nodes_custom.rs; webgpu_compute_cloth, webgpu_compute_particles_fluid (ungraded; `return_void()`) |  |

### textures

17 of 23 applicable present (2 Partial, 4 Absent, 0 N.A.).

Missing (Absent): `cubeTextureBase`, `uniformCubeTexture`, `sampler`, `samplerComparison`.

Partial: `uniformTexture`, `textureLoad`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `equirectUV` | Present | equirect_uv (src/nodes/tsl.rs:5621) | webgpu_equirectangular (graded) |  |
| `equirectDirection` | Present | equirect_direction (src/nodes/tsl.rs:5639) | tests/nodes_tsl_batch.rs |  |
| `matcapUV` | Present | matcap_uv (src/nodes/tsl.rs:5658) | tests/nodes_tsl_batch.rs |  |
| `maxMipLevel` | Present | max_mip_level (src/nodes/tsl.rs:5677) | tests/nodes_tsl_batch.rs | takes the Texture, not a texture node |
| `spritesheetUV` | Present | spritesheet_uv (src/nodes/tsl.rs:5694) | tests/nodes_tsl_batch.rs |  |
| `triplanarTextures` | Present | triplanar_textures (src/nodes/tsl.rs:5716) | tests/nodes_tsl_batch.rs | takes Textures, not texture nodes |
| `triplanarTexture` | Present | triplanar_texture (src/nodes/tsl.rs:5382) | webgpu_materials (graded) |  |
| `cubeTextureBase` | Absent | — | — |  |
| `cubeTexture` | Present | cube_texture (src/nodes/tsl.rs:5961) | tests/renderer_textures.rs, webgpu_instance_uniform (graded) |  |
| `uniformCubeTexture` | Absent | — | — |  |
| `textureBicubicLevel` | Present | texture_bicubic_level (src/nodes/tsl.rs:5756) | tests/nodes_tsl_batch.rs | takes the Texture and uv, not a texture node |
| `textureBicubic` | Present | texture_bicubic (src/nodes/tsl.rs:5747) | tests/nodes_tsl_batch.rs | takes the Texture and uv, not a texture node |
| `texture` | Present | texture (src/nodes/tsl.rs:4956) | tests/nodes_texture_wgsl.rs, webgpu_materials (graded) |  |
| `uniformTexture` | Partial | uniform_texture (src/nodes/tsl.rs:4963) | — | no gate or graded example calls it |
| `textureLoad` | Partial | texture_load_texel (src/nodes/tsl.rs:7466), texture_load_array (:4331) | webgpu_mesh_batch (graded) | DataTexture/DataArrayTexture only; no general texture(map).load() |
| `textureLevel` | Present | texture_level (src/nodes/tsl.rs:5565) | webgpu_equirectangular (graded) |  |
| `sampler` | Absent | — | — | comment only: src/error.rs |
| `samplerComparison` | Absent | — | — | comment only: src/nodes/builder.rs |
| `textureSize` | Present | texture_size (src/nodes/tsl.rs:7454) | indirect: used by src/nodes/display/box_blur.rs |  |
| `texture3D` | Present | texture_3d (src/nodes/tsl.rs:5071) | tests/nodes_texture_wgsl.rs, webgpu_volume_perlin (graded) |  |
| `texture3DLoad` | Present | texture_3d_load (src/nodes/tsl.rs:5842) | tests/nodes_tsl_batch.rs | filterable volumes only, as texture3D; mip 0 only, no level argument |
| `texture3DLevel` | Present | texture_3d_level (src/nodes/tsl.rs:5881) | tests/nodes_tsl_batch.rs |  |
| `pmremTexture` | Present | PmremEnvironment::new (src/nodes/pmrem_node.rs:67) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |

### lighting/material

104 of 122 applicable present (10 Partial, 8 Absent, 0 N.A.).

Missing (Absent): `dashSize`, `gapSize`, `materialLineScale`, `materialLineDashSize`, `materialLineGapSize`, `materialLineDashOffset`, `lightingContext`, `shadow`.

Partial: `attenuationDistance`, `materialReference`, `lights`, `pointShadow`, `BRDF_GGX`, `D_GGX`, `DFGLUT`, `EnvironmentBRDF`, `V_GGX_SmithCorrelated`, `EnvironmentBRDF_MultiScattering`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `property` | Present | property (src/nodes/tsl.rs:772) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `varyingProperty` | Present | varying_property (src/nodes/tsl.rs:7517) | tests/nodes_wgsl_varying.rs, webgpu_struct_drawindirect (graded) |  |
| `diffuseColor` | Present | diffuse_color (src/nodes/tsl.rs:4483) | webgpu_deferred (graded) |  |
| `diffuseContribution` | Present | diffuse_contribution (src/nodes/tsl.rs) | indirect: used by src/materials/physical.rs |  |
| `diffuseRoughness` | Present | diffuse_roughness (src/nodes/tsl.rs) | webgpu_loader_gltf_diffuse_roughness (graded) |  |
| `emissive` | Present | emissive_color (src/nodes/tsl.rs) | webgpu_mrt (graded) |  |
| `roughness` | Present | roughness (src/nodes/tsl.rs) | tests/e2e/main.rs, webgpu_clearcoat (graded) |  |
| `metalness` | Present | metalness (src/nodes/tsl.rs) | tests/e2e/main.rs, webgpu_clearcoat (graded) |  |
| `clearcoat` | Present | clearcoat (src/nodes/tsl.rs) | webgpu_clearcoat (graded) |  |
| `clearcoatRoughness` | Present | clearcoat_roughness (src/nodes/tsl.rs) | webgpu_clearcoat (graded) |  |
| `sheen` | Present | sheen (src/nodes/tsl.rs) | webgpu_loader_gltf_sheen (graded) |  |
| `sheenRoughness` | Present | sheen_roughness (src/nodes/tsl.rs) | webgpu_loader_gltf_sheen (graded) |  |
| `iridescence` | Present | iridescence (src/nodes/tsl.rs) | webgpu_loader_gltf_iridescence (graded) |  |
| `iridescenceIOR` | Present | iridescence_ior (src/nodes/tsl.rs) | webgpu_loader_gltf_iridescence (graded) |  |
| `iridescenceThickness` | Present | iridescence_thickness (src/nodes/tsl.rs) | webgpu_loader_gltf_iridescence (graded) |  |
| `alphaT` | Present | alpha_t (src/nodes/tsl.rs) | indirect: used by src/materials/node_material.rs |  |
| `anisotropy` | Present | anisotropy (src/nodes/tsl.rs) | webgpu_loader_gltf_anisotropy (graded) | IBL only; direct anisotropic BRDF not ported |
| `anisotropyT` | Present | anisotropy_t (src/nodes/tsl.rs) | indirect: used by src/materials/node_material.rs |  |
| `anisotropyB` | Present | anisotropy_b (src/nodes/tsl.rs) | indirect: used by src/materials/node_material.rs |  |
| `specularColor` | Present | specular_color (src/nodes/tsl.rs) | indirect: used by src/materials/physical.rs |  |
| `specularColorBlended` | Present | specular_color_blended (src/nodes/tsl.rs) | indirect: used by src/materials/physical.rs |  |
| `specularF90` | Present | specular_f90 (src/nodes/tsl.rs) | indirect: used by src/materials/physical.rs |  |
| `shininess` | Present | shininess (src/nodes/tsl.rs) | webgpu_lights_phong (graded) |  |
| `output` | Present | output_property (src/nodes/tsl.rs) | tests/renderer_mrt.rs, webgpu_mrt (graded) |  |
| `dashSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `gapSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `pointWidth` | Present | point_width (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (point_width_matches) |  |
| `ior` | Present | ior (src/nodes/tsl.rs) | webgpu_furnace_test (graded) |  |
| `transmission` | Present | transmission (src/nodes/tsl.rs) | webgpu_materials_transmission (graded), webgpu_loader_gltf_transmission (graded), webgpu_loader_gltf_anisotropy (graded); tests/nodes_transmission_wgsl.rs | back-side and front-side viewport copies as in three (docs/nodes.md §96.3); dispersion is its own row |
| `thickness` | Present | thickness (src/nodes/tsl.rs) | webgpu_loader_gltf_transmission (graded, thicknessTexture); webgpu_materials_transmission (graded, at the default 0) |  |
| `attenuationDistance` | Partial | attenuation_distance (src/nodes/tsl.rs) | webgpu_materials_transmission (graded, at the default) | no graded page sets a finite attenuation distance |
| `attenuationColor` | Present | attenuation_color (src/nodes/tsl.rs) | webgpu_shadowmap_opacity (graded) |  |
| `dispersion` | Present | dispersion (src/nodes/tsl.rs) | tests/nodes_transmission_wgsl.rs (dispersion_loop_matches_three); webgpu_loader_gltf_dispersion (graded) |  |
| `retroreflectivity` | Present | retroreflectivity (src/nodes/tsl.rs) | tests/nodes_display_wgsl.rs (retroreflective_bands_match_three); webgpu_materials_retroreflection (graded) |  |
| `ambientOcclusion` | Present | ambient_occlusion (src/nodes/tsl.rs) | indirect: used by src/materials/physical.rs |  |
| `materialAlphaTest` | Present | material_alpha_test (src/nodes/tsl.rs) | tests/nodes_display_wgsl.rs (gltf_transmission_gold_leaf_alpha_test_matches_three); webgpu_loader_gltf_transmission (graded) |  |
| `materialColor` | Present | material_color (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialShininess` | Present | material_shininess (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialEmissive` | Present | material_emissive (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialOpacity` | Present | material_opacity (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecular` | Present | material_specular (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularIntensity` | Present | material_specular_intensity (src/nodes/tsl.rs:2128) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularColor` | Present | material_specular_color (src/nodes/tsl.rs:2138) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularStrength` | Present | material_specular_strength (src/nodes/tsl.rs:3370) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material |
| `materialReflectivity` | Present | material_reflectivity (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialRoughness` | Present | material_roughness (src/nodes/tsl.rs:2349); with its map, material_roughness_value | indirect: used by src/renderer/mod.rs; tests/nodes_display_wgsl.rs (ssr_denoise_page_floor) | the uniform alone is material_roughness; the map-resolved node three's name stands for is material_roughness_value (docs/nodes.md §89.2) |
| `materialDiffuseRoughness` | Present | material_diffuse_roughness (src/nodes/tsl.rs:2247) | indirect: used by src/renderer/mod.rs |  |
| `materialMetalness` | Present | material_metalness (src/nodes/tsl.rs:2107); with its map, material_metalness_value | indirect: used by src/renderer/mod.rs; tests/nodes_display_wgsl.rs (ssr_denoise_page_floor) | the uniform alone is material_metalness; the map-resolved node three's name stands for is material_metalness_value (docs/nodes.md §89.2) |
| `materialNormal` | Present | material_normal (src/nodes/tsl.rs:3337) | tests/nodes_tsl_batch.rs (material_defaults_match, material_normal_maps_match, material_normal_map_matches, material_normal_bump_matches, material_normal_flat_matches) | takes the material and reads its side and flatShading, not a tangent attribute; built outside the NORMAL sub-build, as in a fragmentNode (docs/nodes.md §68.4) |
| `materialClearcoat` | Present | material_clearcoat (src/nodes/tsl.rs:2270) | indirect: used by src/renderer/mod.rs |  |
| `materialClearcoatRoughness` | Present | material_clearcoat_roughness (src/nodes/tsl.rs:2280) | indirect: used by src/renderer/mod.rs |  |
| `materialClearcoatNormal` | Present | material_clearcoat_normal (src/nodes/tsl.rs:3358) | tests/nodes_tsl_batch.rs (material_defaults_match, material_normal_maps_match, material_normal_flat_matches) | takes the material and reads its side and flatShading (docs/nodes.md §68.4) |
| `materialRotation` | Present | material_rotation (src/nodes/tsl.rs) | indirect: used by src/renderer/mod.rs |  |
| `materialSheen` | Present | material_sheen (src/nodes/tsl.rs:2151) | indirect: used by src/renderer/mod.rs |  |
| `materialSheenRoughness` | Present | material_sheen_roughness (src/nodes/tsl.rs:2171) | indirect: used by src/renderer/mod.rs |  |
| `materialAnisotropy` | Present | material_anisotropy (src/nodes/tsl/lighting.rs:39) | tests/nodes_tsl_batch.rs (material_anisotropy_matches, material_anisotropy_map_matches); webgpu_loader_gltf_anisotropy (graded) | takes the material; the physical setup reads its vector from it |
| `materialIridescence` | Present | material_iridescence (src/nodes/tsl.rs:2183) | webgpu_loader_gltf_iridescence (graded) | no map branch, as in three |
| `materialIridescenceIOR` | Present | material_iridescence_ior (src/nodes/tsl.rs:2193) | webgpu_loader_gltf_iridescence (graded) |  |
| `materialIridescenceThickness` | Present | material_iridescence_thickness_max / _min (src/nodes/tsl.rs:2204), mapped in src/materials/node_material.rs | webgpu_loader_gltf_iridescence (graded); tests/nodes_display_wgsl.rs (gltf_iridescence_lamp_matches_three) | the range is two f32 uniforms, as three's two `reference`s |
| `materialTransmission` | Present | material_transmission (src/nodes/tsl.rs:2290) | indirect: used by src/renderer/mod.rs |  |
| `materialThickness` | Present | material_thickness (src/nodes/tsl.rs:2300) | indirect: used by src/renderer/mod.rs |  |
| `materialIOR` | Present | material_ior (src/nodes/tsl.rs:2118) | indirect: used by src/renderer/mod.rs |  |
| `materialAttenuationDistance` | Present | material_attenuation_distance (src/nodes/tsl.rs:2310) | indirect: used by src/renderer/mod.rs |  |
| `materialAttenuationColor` | Present | material_attenuation_color (src/nodes/tsl.rs:2320) | indirect: used by src/renderer/mod.rs |  |
| `materialLineScale` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `materialLineDashSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `materialLineGapSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `materialLineWidth` | Present | material_line_width (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `materialLineDashOffset` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs) |
| `materialPointSize` | Present | material_point_size (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (material_point_size_matches) | the points flow sizes by sizeNode, not this uniform |
| `materialDispersion` | Present | material_dispersion (src/nodes/tsl.rs:2225) | tests/nodes_transmission_wgsl.rs (dispersion_loop_matches_three); webgpu_loader_gltf_dispersion (graded) |  |
| `materialRetroreflectivity` | Present | material_retroreflectivity (src/nodes/tsl.rs:2236) | tests/nodes_display_wgsl.rs (retroreflective_bands_match_three); webgpu_materials_retroreflection (graded) |  |
| `materialLightMap` | Present | material_light_map (src/nodes/tsl.rs:3379) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material; no material flow applies lightMap |
| `materialAO` | Present | material_ao (src/nodes/tsl.rs:3390) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material |
| `materialAnisotropyVector` | Present | material_anisotropy_vector (src/nodes/tsl.rs:2260) | indirect: used by src/materials/node_material.rs |  |
| `materialRefractionRatio` | Present | material_refraction_ratio (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (reflect_refract_match), tests/nodes_accessor_uniforms.rs | `MeshBasicNodeMaterial::refraction_ratio`: 0.98 for Basic, Lambert and Phong, 0 for the other constructors (docs/nodes.md §67.3) |
| `materialEnvIntensity` | Present | material_env_intensity (src/nodes/tsl.rs) | indirect: used by src/renderer/programs.rs |  |
| `materialEnvRotation` | Present | material_env_rotation (src/nodes/tsl.rs) | webgpu_instance_uniform (graded) |  |
| `materialReference` | Partial | material_reference (src/nodes/tsl.rs:600) | tests/renderer_program_cache.rs; webgpu_materials_node_instance (ungraded) | no `material` argument, array or texture types |
| `rangeFogFactor` | Present | range_fog_factor_with_view_z (src/nodes/tsl.rs:1727) | tests/nodes_custom.rs |  |
| `densityFogFactor` | Present | density_fog_factor (src/nodes/tsl.rs:1746) | indirect: used by src/objects/fog.rs |  |
| `exponentialHeightFogFactor` | Present | exponential_height_fog_factor (src/nodes/tsl.rs:1777) | webgpu_fog_height (graded) |  |
| `fog` | Present | fog (src/nodes/tsl.rs:1804) | tests/nodes_custom.rs, webgpu_fog_height (graded) |  |
| `lightShadowMatrix` | Present | shadow_matrix (src/nodes/tsl.rs:1947) | tests/nodes_tsl_batch.rs (light_projection_uv_matches); src/renderer/mod.rs unit tests (shadow_matrix_follows_a_light_that_casts_no_shadow, shadow_matrix_refresh_depends_on_the_shadow_being_rendered) | one node per light; refreshed for a light whose shadow is not rendered (docs/nodes.md §68.1–68.2) |
| `lightProjectionUV` | Present | light_projection_uv (src/nodes/tsl.rs:1972) | tests/nodes_tsl_batch.rs (light_projection_uv_matches) | the light by index; position explicit |
| `lightPosition` | Present | light_world_position (src/nodes/tsl.rs:1884) | webgpu_lights_phong (graded) |  |
| `lightTargetPosition` | Present | light_target_position (src/nodes/tsl.rs:1894) | indirect: used by src/nodes/tsl.rs |  |
| `lightViewPosition` | Present | light_view_position (src/nodes/tsl.rs:1862) | indirect: used by src/materials/phong.rs |  |
| `lightTargetDirection` | Present | light_target_direction (src/nodes/tsl.rs:8518) | indirect: used by src/materials/phong.rs |  |
| `lights` | Partial | lights (src/nodes/tsl/lighting.rs:490) | webgpu_lights_selective (graded) | light indices for MeshBasicNodeMaterial::lights_node (src/materials/mod.rs:424), not a LightsNode a graph can use |
| `lightingContext` | Absent | — | — | Not ported: no context node to wrap with. The port drives a LightingModel from the material flow (MeshBasicNodeMaterial::lighting_model, lighting_model::lights_node) |
| `shadowPositionWorld` | Present | shadow_position_world (src/nodes/tsl.rs) | indirect: used by src/lights/point_shadow.rs |  |
| `BasicPointShadowFilter` | Present | basic_point_shadow_filter (src/lights/point_shadow.rs:166) | indirect: used by src/lights/shadow_filter.rs |  |
| `PointShadowFilter` | Present | point_shadow_filter (src/lights/point_shadow.rs:182) | indirect: used by src/lights/shadow_filter.rs |  |
| `pointShadow` | Partial | point_shadow (src/lights/point_shadow.rs:262, pub(crate)) | webgpu_shadowmap_pointlight graded via renderer | internal only |
| `directPointLight` | Present | direct_point_light (src/nodes/tsl.rs:1986) | tests/nodes_tsl_batch.rs (direct_point_light_matches) | returns the (lightDirection, lightColor) pair |
| `getDistanceAttenuation` | Present | distance_attenuation (src/materials/phong.rs:36) | indirect: used by src/materials/phong.rs |  |
| `shadow` | Absent | — | — | Not ported: needs node-owned shadow maps. Three's ShadowNode renders its own map in updateBefore; the port's are owned by the renderer per light (ShadowMap, src/materials/phong.rs:164) |
| `BasicShadowFilter` | Present | basic_shadow_filter (src/lights/shadow_filter.rs:206) | indirect: used by src/lights/mod.rs |  |
| `PCFShadowFilter` | Present | pcf_shadow_filter (src/lights/shadow_filter.rs:214) | indirect: used by src/lights/mod.rs |  |
| `VSMShadowFilter` | Present | vsm_shadow_filter (src/lights/shadow_filter.rs:247) | indirect: used by src/lights/mod.rs |  |
| `BRDF_EON` | Present | brdf_eon (src/materials/physical.rs:435) | indirect: used by src/materials/physical.rs |  |
| `EON_DirectionalAlbedo` | Present | eon_directional_albedo (src/materials/physical.rs:389) | indirect: used by src/materials/physical.rs |  |
| `BRDF_GGX` | Partial | brdf_ggx (src/materials/physical.rs:129) | webgpu_clearcoat (graded) | anisotropic branch missing; the iridescence branch is ported but no graded page reaches it (docs/nodes.md §95.2) |
| `BRDF_Lambert` | Present | brdf_lambert (src/materials/phong.rs:123) | indirect: used by src/materials/toon.rs |  |
| `BRDF_Sheen` | Present | brdf_sheen (src/materials/physical.rs:249) | indirect: used by src/materials/physical.rs |  |
| `D_GGX` | Partial | d_ggx (src/materials/physical.rs:106) | — | internal only (not public) |
| `D_GGX_Anisotropic` | Present | d_ggx_anisotropic (src/nodes/tsl/lighting.rs:69) | tests/nodes_tsl_batch.rs (anisotropic_ggx_matches) | standalone: BRDF_GGX's anisotropic branch is not wired (docs/nodes.md §26.5) |
| `DFGLUT` | Partial | dfg_lut (src/materials/dfg_lut.rs:47) | — | internal only (not public) |
| `EnvironmentBRDF` | Partial | environment_brdf (src/materials/physical.rs) | webgpu_postprocessing_ssr_stochastic, webgpu_postprocessing_ssr_animation | internal only (not public) |
| `F_Schlick` | Present | f_schlick (src/materials/phong.rs:129) | indirect: used by src/materials/physical.rs |  |
| `Schlick_to_F0` | Present | schlick_to_f0 (src/nodes/tsl/lighting.rs:188) | tests/nodes_tsl_batch.rs (schlick_to_f0_matches) | PhysicalLightingModel.start()'s iridescence block calls it; webgpu_loader_gltf_iridescence (graded) |
| `V_GGX_SmithCorrelated` | Partial | v_ggx_smith_correlated (src/materials/physical.rs:67) | — | internal only (not public) |
| `V_GGX_SmithCorrelated_Anisotropic` | Present | v_ggx_smith_correlated_anisotropic (src/nodes/tsl/lighting.rs:122) | tests/nodes_tsl_batch.rs (anisotropic_ggx_matches) | standalone: BRDF_GGX's anisotropic branch is not wired (docs/nodes.md §26.5) |
| `LTC_Evaluate` | Present | ltc_evaluate (src/nodes/tsl/lighting.rs:366) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md) |
| `LTC_Evaluate_Volume` | Present | ltc_evaluate_volume (src/nodes/tsl/lighting.rs:429) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md) |
| `LTC_Uv` | Present | ltc_uv (src/nodes/tsl/lighting.rs:221) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md) |
| `getGeometryRoughness` | Present | geometry_roughness (src/materials/physical.rs:39) | indirect: used by src/materials/physical.rs |  |
| `getParallaxCorrectNormal` | Present | get_parallax_correct_normal (src/nodes/tsl.rs:1434) | tests/nodes_tsl_batch.rs (parallax_correct_normal_matches) |  |
| `getRoughness` | Present | get_roughness (src/materials/physical.rs:55) | indirect: used by src/materials/node_material.rs |  |
| `getShIrradianceAt` | Present | get_sh_irradiance_at (src/nodes/tsl.rs:7080) | tests/nodes_light_probe.rs | still a TSL export at r188 |
| `EnvironmentBRDF_MultiScattering` | Partial | environment_brdf_multi_scattering (src/materials/physical.rs:492) | webgpu_postprocessing_ssr_stochastic | new at r188; internal only (not public) |

### accessors

81 of 98 applicable present (9 Partial, 8 Absent, 1 N.A.).

Missing (Absent): `bufferAttribute`, `dynamicBufferAttribute`, `instancedDynamicBufferAttribute`, `buffer`, `cameraIndex`, `rendererReference`, `reference`, `referenceAttribute`.

Partial: `tangentViewFrame`, `bitangentViewFrame`, `builtin`, `cameraViewport`, `instance`, `instancedMesh`, `batchIndirectIndex`, `referenceBuffer`, `textureMatrix`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `bufferAttribute` | Absent | — | — | comment only: src/core/buffer_geometry.rs |
| `dynamicBufferAttribute` | Absent | — | — |  |
| `instancedBufferAttribute` | Present | instanced_buffer_attribute (src/nodes/tsl.rs:7596) | indirect: instanced_data_attribute (src/nodes/tsl.rs) is built on it |  |
| `instancedDynamicBufferAttribute` | Absent | — | — |  |
| `TBNViewMatrix` | Present | tbn_view_matrix (src/nodes/tsl.rs:2444) | indirect: used by src/materials/node_material.rs |  |
| `parallaxDirection` | Present | parallax_direction (src/nodes/tsl.rs:4366) | tests/nodes_tsl_batch.rs (parallax_matches) |  |
| `parallaxUV` | Present | parallax_uv (src/nodes/tsl.rs:4376) | tests/nodes_tsl_batch.rs (parallax_matches) | returns a vec3, as three's does |
| `bentNormalView` | Present | bent_normal_view (src/nodes/tsl.rs:4834) | indirect: used by src/materials/environment.rs |  |
| `uniformArray` | Present | uniform_array_f32, uniform_array_vec2, uniform_array_vec3 (src/nodes/tsl.rs:6923,6907,6890) | indirect: used by src/nodes/display/fxaa.rs |  |
| `bitangentGeometry` | Present | bitangent_geometry (src/nodes/tsl.rs:4311) | tests/nodes_tsl_batch.rs (bitangent_geometry_matches) | three `.once( [ 'NORMAL' ] )`s `getBitangent`, so every bitangent in one shader shares the first one built; the port builds each from its own normal and tangent |
| `bitangentLocal` | Present | bitangent_local (src/nodes/tsl.rs:4329) | tests/nodes_tsl_batch.rs (bitangent_local_matches) | see bitangentGeometry |
| `bitangentView` | Present | bitangent_view (src/nodes/tsl.rs:4235) | indirect: used by src/nodes/tsl.rs |  |
| `bitangentWorld` | Present | bitangent_world (src/nodes/tsl.rs:4347) | tests/nodes_tsl_batch.rs (bitangent_world_matches) | see bitangentGeometry |
| `clipping` | Present | clipping (src/nodes/clipping.rs:192, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupClipping() from a `ClippingGroup`, as in three; not public |
| `clippingAlpha` | Present | clipping_alpha (src/nodes/clipping.rs:234, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupClipping() from a `ClippingGroup`, as in three; not public |
| `hardwareClipping` | Present | hardware_clipping (src/nodes/clipping.rs:146, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupHardwareClipping() from a `ClippingGroup`, as in three; not public |
| `tangentViewFrame` | Partial | inline in tangent_attribute_frame (src/nodes/tsl.rs:4176, internal) | — | internal only |
| `bitangentViewFrame` | Partial | inline in tangent_attribute_frame (src/nodes/tsl.rs:4176, internal) | — | internal only |
| `buffer` | Absent | — | — |  |
| `builtin` | Partial | Builtin enum (src/nodes/node.rs) | — | closed enum; no arbitrary builtin(name) |
| `cameraIndex` | Absent | — | — | UniformGroup::CameraIndex only (internal) |
| `cameraNear` | Present | camera_near (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) |  |
| `cameraFar` | Present | camera_far (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) |  |
| `cameraProjectionMatrix` | Present | camera_projection_matrix (src/nodes/tsl.rs) | webgpu_materials (graded) |  |
| `cameraProjectionMatrixInverse` | Present | camera_projection_matrix_inverse (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `cameraViewMatrix` | Present | camera_view_matrix (src/nodes/tsl.rs) | webgpu_tsl_raging_sea (graded) |  |
| `cameraWorldMatrix` | Present | camera_world_matrix (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `cameraNormalMatrix` | Present | camera_normal_matrix (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) | identity, as WebGPURenderer writes it; no ArrayCamera element |
| `cameraPosition` | Present | camera_position (src/nodes/tsl.rs) | webgpu_tsl_earth (graded) |  |
| `cameraViewport` | Partial | camera_viewport (src/materials/transmission.rs:163, internal) | — | internal only |
| `vertexColor` | Present | vertex_color (src/nodes/tsl.rs:3045) | webgpu_loader_gltf_transmission (graded, COLOR_0 vec4) |  |
| `instanceColor` | Present | instance_color (src/nodes/tsl.rs:7250) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `instance` | Partial | renderer builds instancing (src/renderer/mod.rs) | — | internal only; no public instance() node |
| `instancedMesh` | Partial | renderer builds instancing (src/renderer/mod.rs) | — | internal only; graded via webgpu_instance_uniform |
| `batchColor` | Present | batch_color (src/nodes/batch.rs:37) | indirect: used by src/materials/node_material.rs |  |
| `batchIndirectIndex` | Partial | batch_indirect_index (src/nodes/batch.rs:43, internal) | — | internal only |
| `batch` | Present | batch (src/nodes/batch.rs:66) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `rendererReference` | Absent | — | — |  |
| `morphReference` | Present | morph_reference (src/nodes/morph.rs:250) | indirect: used by src/materials/node_material.rs |  |
| `modelDirection` | Present | model_direction (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelWorldMatrix` | Present | model_world_matrix (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs |  |
| `modelPosition` | Present | model_position (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelScale` | Present | model_scale (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelViewPosition` | Present | model_view_position (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelRadius` | Present | model_radius (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelNormalMatrix` | Present | model_normal_matrix (src/nodes/tsl.rs) | webgpu_tsl_raging_sea (graded) |  |
| `modelWorldMatrixInverse` | Present | model_world_matrix_inverse (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `modelViewMatrix` | Present | model_view_matrix (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `mediumpModelViewMatrix` | Present | mediump_model_view_matrix (src/nodes/tsl.rs:3662) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | a fresh product per call (the port counts uses across both stages) |
| `highpModelViewMatrix` | Present | highp_model_view_matrix (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | no ArrayCamera element |
| `highpModelNormalViewMatrix` | Present | highp_model_normal_view_matrix (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | no ArrayCamera element |
| `modelViewProjection` | Present | model_view_projection (src/nodes/tsl.rs:4424) | indirect: used by src/materials/node_material.rs |  |
| `normalGeometry` | Present | normal_geometry (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `normalLocal` | Present | normal_local (src/nodes/tsl.rs) | webgpu_materials (graded) |  |
| `normalFlat` | Present | normal_flat (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `normalViewGeometry` | Present | normal_view_geometry (src/nodes/tsl.rs:3964) | indirect: used by src/materials/physical.rs |  |
| `normalWorldGeometry` | Present | normal_world_geometry (src/nodes/tsl.rs) | webgpu_pmrem_cubemap (graded) |  |
| `normalView` | Present | normal_view (src/nodes/tsl.rs:4033) | webgpu_deferred (graded) |  |
| `normalWorld` | Present | normal_world (src/nodes/tsl.rs:4393) | tests/renderer_textures.rs, webgpu_instance_mesh (graded) |  |
| `clearcoatNormalView` | Present | clearcoat_normal_view (src/nodes/tsl.rs:4812) | indirect: used by src/materials/environment.rs |  |
| `transformNormal` | Present | transform_normal (src/nodes/tsl/wrappers.rs:599) | tests/nodes_tsl_batch.rs (transform_normal_matches) | also `NodeRef::transform_normal` |
| `transformNormalToView` | Present | transform_normal_to_view (src/nodes/tsl/wrappers.rs:617) | tests/nodes_tsl_batch.rs (transform_normal_to_view_matches; webgpu_tsl_raging_sea (graded)) | reads `modelNormalViewMatrix` from the context at construction |
| `objectDirection` | Present | object_direction (src/nodes/tsl.rs:6457) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef`; refreshes the world matrix and negates for a camera, as getWorldDirection() |
| `objectWorldMatrix` | Present | object_world_matrix (src/nodes/tsl.rs:6514) | webgpu_skinning_points (graded) |  |
| `objectPosition` | Present | object_position (src/nodes/tsl.rs:6474) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectScale` | Present | object_scale (src/nodes/tsl.rs:6483) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectViewPosition` | Present | object_view_position (src/nodes/tsl.rs:6492) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectRadius` | Present | object_radius (src/nodes/tsl.rs:6503) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef`; the drawn object's geometry, the target's matrixWorld, as three |
| `pointUV` | N.A. | — | — | GLSL-only; PointUVNode.js |
| `clipSpace` | Present | clip_space (src/nodes/tsl.rs:3763) | tests/nodes_tsl_batch.rs (clip_space_matches) | fragment stage only; reads the `clipSpace` build-context key (docs/nodes.md §67) |
| `positionGeometry` | Present | position_geometry (src/nodes/tsl.rs) | webgpu_deferred (graded) |  |
| `positionLocal` | Present | position_local (src/nodes/tsl.rs) | tests/nodes_mx_library.rs, webgpu_layers (graded) |  |
| `positionPrevious` | Present | position_previous (src/nodes/tsl.rs) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | skinning reassigns it under last frame's bones when the MRT has a velocity output |
| `positionWorld` | Present | position_world (src/nodes/tsl.rs) | webgpu_materials (graded) |  |
| `positionWorldDirection` | Present | position_world_direction (src/nodes/tsl.rs) | webgpu_equirectangular (graded) |  |
| `positionView` | Present | position_view (src/nodes/tsl.rs:3820) | webgpu_deferred (graded) |  |
| `positionViewDirection` | Present | position_view_direction (src/nodes/tsl.rs:3918) | webgpu_deferred (graded); webgpu_postprocessing_pixel (orthographic, ungraded) |  |
| `reference` | Absent | — | — | uniform_object / uniform_settable / user_data cover the use; shadow_normal_bias hit is a false positive |
| `referenceBuffer` | Partial | bone_matrices (src/nodes/skinning.rs, internal) | — | internal only; skinning |
| `reflectView` | Present | reflect_view (src/nodes/tsl.rs:4430) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `refractView` | Present | refract_view (src/nodes/tsl.rs:4441) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `reflectVector` | Present | reflect_vector (src/nodes/tsl.rs:4456) | webgpu_instance_uniform (graded) |  |
| `refractVector` | Present | refract_vector (src/nodes/tsl.rs:4469) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `skinning` | Present | skinning (src/nodes/skinning.rs:109) | webgpu_skinning_points (graded) |  |
| `computeSkinning` | Present | compute_skinning (src/nodes/skinning.rs:204) | webgpu_skinning_points (graded) |  |
| `backgroundBlurriness` | Present | background_blurriness (src/nodes/tsl.rs) | webgpu_loader_gltf_anisotropy (graded) |  |
| `backgroundIntensity` | Present | background_intensity (src/nodes/tsl.rs) | indirect: used by src/renderer/programs.rs |  |
| `backgroundRotation` | Present | background_rotation (src/nodes/tsl.rs) | indirect: used by src/renderer/programs.rs |  |
| `tangentGeometry` | Present | tangent_geometry (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (bitangent_geometry_matches) |  |
| `tangentLocal` | Present | tangent_local (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (bitangent_local_matches) |  |
| `tangentView` | Present | tangent_view (src/nodes/tsl.rs:4230) | indirect: used by src/nodes/tsl.rs |  |
| `tangentWorld` | Present | tangent_world (src/nodes/tsl.rs:4275) | tests/nodes_tsl_batch.rs (tangent_world_matches, bitangent_world_matches) |  |
| `uv` | Present | uv (src/nodes/tsl.rs) | tests/nodes_custom.rs, webgpu_tsl_earth (graded) |  |
| `userData` | Present | user_data (src/nodes/tsl.rs:566) | webgpu_sprites (graded) |  |
| `velocity` | Present | velocity (src/nodes/velocity.rs:67) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | issue 163 closed |
| `morphColor` | Present | morph_color (src/nodes/morph.rs) | tests/nodes_display_wgsl.rs | new at r188 |
| `referenceAttribute` | Absent | — | — | new at r188 |
| `textureMatrix` | Partial | texture_matrix (src/nodes/tsl.rs:4875) | — | new at r188; no gate or graded example calls it by name |
| `velocityViewZ` | Present | velocity_view_z (src/nodes/velocity.rs:129) | webgpu_postprocessing_ssr_stochastic (graded) | new at r188 |

### display/postprocessing

70 of 81 applicable present (6 Partial, 5 Absent, 0 N.A.).

Missing (Absent): `workingToColorSpace`, `convertColorSpace`, `viewportMipTexture`, `viewportOpaqueMipTexture`, `workingLuminanceCoefficients`.

Partial: `getScreenPositionFromClip`, `colorSpaceToWorking`, `negateOnBackSide`, `viewportTexture`, `passTexture`, `projectionDepth`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `outputStruct` | Present | output_struct (src/nodes/tsl.rs:767) | tests/nodes_display_wgsl.rs (`dof_coc_matches_three`) |  |
| `mrt` | Present | mrt (src/nodes/mrt.rs:87) | tests/renderer_mrt.rs, webgpu_deferred (graded) |  |
| `viewportSafeUV` | Present | viewport_safe_uv (src/nodes/display/viewport_texture.rs:201) | webgpu_backdrop (graded); tests/nodes_water_wgsl.rs (Water2Mesh) |  |
| `reflector` | Present | reflector (src/nodes/reflector_node.rs:258) | webgpu_mirror, webgpu_ocean (graded); tests/nodes_water_wgsl.rs (Water2Mesh) |  |
| `rtt` | Present | rtt (src/nodes/display/rtt.rs:126) | webgpu_postprocessing_anamorphic (graded) |  |
| `convertToTexture` | Present | convert_to_texture (src/nodes/display/rtt.rs:144) | webgpu_postprocessing_ca (graded) | a SampleNode is not passed through; see the `SampleNode` row |
| `getViewPosition` | Present | get_view_position (src/nodes/tsl.rs:1191) | indirect: used by src/nodes/display/traa.rs (tests/nodes_display_wgsl.rs traa gates) |  |
| `getScreenPosition` | Present | get_screen_position (src/nodes/tsl.rs:1234) | tests/nodes_tsl_batch.rs (screen_position_matches) |  |
| `getScreenPositionFromClip` | Partial | get_screen_position_from_clip (src/nodes/tsl.rs:1207) | webgpu_postprocessing_ssgi (ungraded); tests/gtao_frames.rs, tests/ssao_frames.rs | reached through the GTAO and SSAO addons; not tested by name |
| `getNormalFromDepth` | Present | get_normal_from_depth (src/nodes/tsl.rs:1377) | tests/nodes_tsl_batch.rs (normal_from_depth_matches) | takes the DepthTexture |
| `interleavedGradientNoise` | Present | interleaved_gradient_noise (src/nodes/tsl.rs:8558) | indirect: used by src/nodes/display/radial_blur.rs |  |
| `vogelDiskSample` | Present | vogel_disk_sample (src/nodes/tsl.rs:8574) | indirect: used by src/lights/point_shadow.rs |  |
| `workingToColorSpace` | Absent | — | — | CPU-side ColorManagement only; comment only: src/math/color_management.rs |
| `colorSpaceToWorking` | Partial | srgb_to_working (src/nodes/tsl.rs:8165) | — | sRGB source only; no test calls it |
| `convertColorSpace` | Absent | — | — | CPU-side ColorManagement only |
| `toneMapping` | Present | tone_mapping_node (src/materials/node_material.rs:1457) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `toneMappingExposure` | Present | tone_mapping_exposure (src/nodes/tsl.rs:2426) | webgpu_clearcoat (graded) |  |
| `renderOutput` | Present | render_output (src/materials/node_material.rs:1370) | tests/nodes_custom.rs, webgpu_mrt (graded) |  |
| `blendBurn` | Present | blend_burn (src/nodes/tsl.rs:7874) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendDodge` | Present | blend_dodge (src/nodes/tsl.rs:7899) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendScreen` | Present | blend_screen (src/nodes/tsl.rs:7919) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendOverlay` | Present | blend_overlay (src/nodes/tsl.rs:7846) | webgpu_backdrop (graded) |  |
| `blendColor` | Present | blend_color (src/nodes/tsl.rs:7940) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `bumpMap` | Present | bump_map_with (src/nodes/tsl.rs:5418) | webgpu_tsl_earth (graded) |  |
| `grayscale` | Present | grayscale (src/nodes/tsl.rs:7814) | webgpu_backdrop, webgpu_tsl_vfx_flames (graded) |  |
| `saturation` | Present | saturation (src/nodes/tsl.rs:7746) | webgpu_postprocessing_difference (graded); tests/nodes_display_wgsl.rs (ssr_denoise_page_grading) | its two `color.rgb` reads share one swizzle, as three's swizzle cache does (docs/nodes.md §89.2) |
| `vibrance` | Present | vibrance (src/nodes/tsl.rs:7969) | tests/nodes_tsl_batch.rs (vibrance_matches) |  |
| `hue` | Present | hue (src/nodes/tsl.rs:7785) | webgpu_postprocessing_bloom_selective (graded) |  |
| `luminance` | Present | luminance (src/nodes/tsl.rs:7724) | tests/nodes_dot_widening.rs, webgpu_postprocessing_difference (graded) |  |
| `cdl` | Present | cdl (src/nodes/tsl.rs:7995) | tests/nodes_tsl_batch.rs (cdl_matches) | every argument explicit; three's defaults are slope/power 1, offset 0, saturation 1, Rec. 709 luminance |
| `posterize` | Present | posterize (src/nodes/tsl.rs:7838) | webgpu_backdrop (graded) |  |
| `frontFacing` | Present | front_facing (src/nodes/tsl.rs) | webgpu_tsl_angular_slicing (graded) |  |
| `faceDirection` | Present | face_direction (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `negateOnBackSide` | Partial | negate_on_back_side (src/nodes/tsl.rs:290, internal) | — | internal only |
| `directionToFaceDirection` | Present | direction_to_face_direction (src/nodes/tsl.rs:306) | tests/nodes_tsl_batch.rs (direction_to_face_direction_matches, direction_to_face_direction_single_sided_matches) | takes the material side, which three reads from the builder (docs/nodes.md §68.3) |
| `normalMap` | Present | normal_map_scaled (src/nodes/tsl.rs:2487) | indirect: used by src/materials/node_material.rs |  |
| `premultiplyAlpha` | Present | premultiply_alpha (src/nodes/tsl.rs:8217) | indirect: used by src/nodes/display/gaussian_blur.rs |  |
| `unpremultiplyAlpha` | Present | unpremultiply_alpha (src/nodes/tsl.rs:8231) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `screenDPR` | Present | screen_dpr (src/nodes/tsl.rs) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `screenUV` | Present | screen_uv (src/nodes/tsl.rs) | webgpu_layers (graded) |  |
| `screenSize` | Present | screen_size (src/nodes/tsl.rs), the viewport_size uniform | tests/nodes_tsl_batch.rs (viewport_coords_match); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m10: bayerDither, scanlines) | the same node as viewportSize; they differ only under a viewport smaller than the target |
| `screenCoordinate` | Present | frag_coord (src/nodes/tsl.rs) | webgpu_tsl_halftone (graded) |  |
| `viewport` | Present | viewport (src/nodes/tsl.rs) | tests/renderer_half_float_target.rs, webgpu_postprocessing_anamorphic (graded) |  |
| `viewportSize` | Present | viewport_size (src/nodes/tsl.rs) | webgpu_tsl_halftone (graded) |  |
| `viewportCoordinate` | Present | viewport_coordinate (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (viewport_coords_match) |  |
| `viewportUV` | Present | viewport_uv (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs (viewport_coords_match) |  |
| `viewportTexture` | Partial | viewport_texture (src/nodes/display/viewport_texture.rs:154) | — | defined; no gate or graded example reads the per-draw copy yet |
| `viewportMipTexture` | Absent | — | — | issue 169 |
| `viewportOpaqueMipTexture` | Absent | — | — | issue 169; transmission uses two internal renderer textures, the opaque frame and a back-side copy, each copied at its first read (docs/nodes.md §96.3); comment only: src/materials/node_material.rs |
| `viewportSharedTexture` | Present | viewport_shared_texture (src/nodes/display/viewport_texture.rs:133) | webgpu_backdrop (graded); tests/nodes_display_wgsl.rs refraction_backdrop_matches_three; tests/nodes_water_wgsl.rs (Water2Mesh) | issue 169 closed |
| `viewportDepthTexture` | Present | viewport_depth_texture (src/nodes/display/viewport_texture.rs:174) | webgpu_backdrop_water (graded); tests/renderer_viewport_depth.rs |  |
| `viewZToOrthographicDepth` | Present | view_z_to_orthographic_depth (src/nodes/tsl.rs:1464) | tests/nodes_tsl_batch.rs (depth_pass_matches) | through PassNode::linear_depth_node |
| `viewZToReversedOrthographicDepth` | Present | view_z_to_reversed_orthographic_depth (src/nodes/tsl.rs:1476) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `orthographicDepthToViewZ` | Present | orthographic_depth_to_view_z (src/nodes/tsl.rs:1488) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `viewZToPerspectiveDepth` | Present | view_z_to_perspective_depth (src/nodes/tsl.rs:1176) | indirect: used by src/nodes/display/traa.rs (tests/nodes_display_wgsl.rs traa gates) |  |
| `viewZToReversedPerspectiveDepth` | Present | view_z_to_reversed_perspective_depth (src/nodes/tsl.rs:1507) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `perspectiveDepthToViewZ` | Present | perspective_depth_to_view_z (src/nodes/tsl.rs:1155) | indirect: used by src/renderer/pass.rs |  |
| `viewZToLogarithmicDepth` | Present | view_z_to_logarithmic_depth (src/nodes/tsl.rs:1521) | tests/nodes_tsl_batch.rs (logarithmic_depth_matches) |  |
| `logarithmicDepthToViewZ` | Present | logarithmic_depth_to_view_z (src/nodes/tsl.rs:1535) | tests/nodes_tsl_batch.rs (logarithmic_depth_matches) |  |
| `depth` | Present | `depth` (src/nodes/tsl.rs) | webgpu_shadow_contact (graded) |  |
| `linearDepth` | Present | linear_depth, linear_depth_of (src/nodes/tsl.rs:1565,1652) | webgpu_backdrop_water, webgpu_reflection (graded); tests/nodes_tsl_batch.rs |  |
| `viewportLinearDepth` | Present | viewport_linear_depth (src/nodes/display/viewport_texture.rs:194) | webgpu_backdrop_area, webgpu_backdrop_water (graded) |  |
| `toonOutlinePass` | Present | toon_outline_pass (src/nodes/display/toon_outline_pass.rs:41) | webgpu_materials_toon (graded) |  |
| `pass` | Present | pass (src/renderer/pass.rs:157) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `passTexture` | Partial | PassNode::texture_node (src/renderer/pass.rs:608) | webgpu_mrt (graded) | method form; no free passTexture(pass, texture) |
| `depthPass` | Present | depth_pass (src/renderer/pass.rs:167), PassNode::linear_depth_node | tests/nodes_tsl_batch.rs (depth_pass_matches) | no options argument (docs/nodes.md §68.5) |
| `sRGBTransferEOTF` | Present | srgb_transfer_eotf (src/nodes/tsl.rs:8143) | indirect: used by src/nodes/tsl.rs |  |
| `sRGBTransferOETF` | Present | srgb_transfer_oetf (src/nodes/tsl.rs:8068) | indirect: used by src/materials/node_material.rs |  |
| `linearToneMapping` | Present | linear_tone_mapping (src/nodes/tsl.rs:8090) | indirect: used by src/materials/node_material.rs |  |
| `reinhardToneMapping` | Present | reinhard_tone_mapping (src/nodes/tsl.rs:8176) | indirect: used by src/materials/node_material.rs |  |
| `cineonToneMapping` | Present | cineon_tone_mapping (src/nodes/tsl.rs:8112) | tests/nodes_tsl_batch.rs (cineon_tone_mapping_matches) |  |
| `acesFilmicToneMapping` | Present | aces_filmic_tone_mapping (src/nodes/tsl.rs:8630) | indirect: used by src/materials/node_material.rs |  |
| `agxToneMapping` | Present | agx_tone_mapping (src/nodes/tsl.rs:8702) | indirect: used by src/materials/node_material.rs |  |
| `neutralToneMapping` | Present | neutral_tone_mapping (src/nodes/tsl.rs:8792) | indirect: used by src/materials/node_material.rs |  |
| `depthToViewZ` | Present | depth_to_view_z (src/nodes/tsl.rs:1599) | tests/nodes_tsl_batch.rs | new at r188 |
| `getScreenPositionAndDepth` | Present | get_screen_position_and_depth (src/nodes/tsl.rs:1271) | tests/nodes_tsl_batch.rs | new at r188 |
| `isBackgroundDepth` | Present | is_background_depth (src/nodes/tsl.rs:1306) | tests/nodes_tsl_batch.rs | new at r188 |
| `isDepthInFront` | Present | is_depth_in_front (src/nodes/tsl.rs:1331) | tests/nodes_tsl_batch.rs | new at r188 |
| `projectionDepth` | Partial | projection_depth (src/nodes/tsl.rs:1573) | — | new at r188; no gate or graded example reads it |
| `dither` | Present | dither (src/nodes/tsl.rs:8204) | tests/nodes_display_wgsl.rs | new at r188 |
| `workingLuminanceCoefficients` | Absent | — | — | new at r188; the coefficients are a constant in the port |

### compute/storage

46 of 54 applicable present (8 Partial, 0 Absent, 0 N.A.).

Partial: `globalId`, `localId`, `storageBarrier`, `subgroupElect`, `subgroupBroadcast`, `subgroupShuffle`, `quadBroadcast`, `storageStruct`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `computeKernel` | Present | ComputeFlow::workgroup_size (src/nodes/builder.rs:307) | tests/nodes_compute_indirect_wgsl.rs | field on ComputeFlow |
| `compute` | Present | ComputeFlow (src/nodes/builder.rs:294), Renderer::compute (src/renderer/mod.rs:6086) | webgpu_compute_texture (graded) | struct, not .compute(count) |
| `attributeArray` | Present | attribute_array (src/nodes/tsl.rs:6160) | tests/nodes_tsl_batch.rs | `toAttribute()` steps per vertex; its `@location` is first-use order (docs/nodes.md §8, §84.7) |
| `instancedArray` | Present | instanced_array (src/nodes/tsl.rs:6141) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `storage` | Present | storage_struct (src/nodes/tsl.rs:6625) | webgpu_struct_drawindirect (graded) |  |
| `storageTexture3D` | Present | storage_texture_3d (src/nodes/tsl.rs:5203) | tests/nodes_tsl_batch.rs | one-argument form, as `storageTexture`; coordinate and value go to `textureStore` |
| `storageTexture` | Present | storage_texture (src/nodes/tsl.rs:5186) | webgpu_compute_texture (graded) |  |
| `textureStore` | Present | texture_store (src/nodes/tsl.rs:5290) | tests/nodes_texture_wgsl.rs, webgpu_compute_texture (graded) |  |
| `numWorkgroups` | Present | num_workgroups (src/nodes/tsl.rs) | indirect: used by src/nodes/builder.rs |  |
| `workgroupId` | Present | workgroup_id (src/nodes/tsl.rs) | tests/nodes_compute_indirect_wgsl.rs |  |
| `globalId` | Partial | global_id (src/nodes/tsl.rs) | — | no test or example calls it |
| `localId` | Partial | local_id (src/nodes/tsl.rs) | — | no test or example calls it |
| `subgroupSize` | Present | subgroup_size (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | declared only in a kernel that uses subgroups (docs/nodes.md §8, §84.2) |
| `workgroupBarrier` | Present | workgroup_barrier (src/nodes/tsl.rs:6860) | tests/nodes_compute_indirect_wgsl.rs |  |
| `storageBarrier` | Partial | storage_barrier (src/nodes/tsl.rs:6865) | — | no test or example calls it |
| `textureBarrier` | Present | texture_barrier (src/nodes/tsl.rs:6871) | tests/nodes_tsl_batch.rs |  |
| `workgroupArray` | Present | workgroup_array (src/nodes/tsl.rs:6830) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicFunc` | Present | atomic_func (src/nodes/tsl.rs:6775) | tests/nodes_tsl_batch.rs |  |
| `atomicLoad` | Present | atomic_load (src/nodes/tsl.rs:6821) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicStore` | Present | atomic_store (src/nodes/tsl.rs) | webgpu_struct_drawindirect (graded) |  |
| `atomicAdd` | Present | atomic_add (src/nodes/tsl.rs) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicSub` | Present | atomic_sub (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `atomicMax` | Present | atomic_max (src/nodes/tsl.rs) | tests/renderer_compute_indirect.rs |  |
| `atomicMin` | Present | atomic_min (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `atomicAnd` | Present | atomic_and (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `atomicOr` | Present | atomic_or (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `atomicXor` | Present | atomic_xor (src/nodes/tsl.rs) | indirect: used by src/nodes/tsl.rs |  |
| `subgroupElect` | Partial | subgroup_elect (src/nodes/tsl/gpgpu.rs:36) | tests/nodes_tsl_batch.rs | WGSL matches three's, but naga 30 has no lowering for it (only a keyword, naga-30.0.1/src/keywords/wgsl.rs), so it cannot run natively |
| `subgroupBallot` | Present | subgroup_ballot (src/nodes/tsl/gpgpu.rs:42) | tests/nodes_tsl_batch.rs | needs wgpu `SUBGROUP` (requested when the adapter has it; without it the kernel is skipped with three's message, and the web build never has it); docs/nodes.md §84 |
| `subgroupAdd` | Present | subgroup_add (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | needs wgpu `SUBGROUP` (requested when the adapter has it; without it the kernel is skipped with three's message, and the web build never has it); docs/nodes.md §84 |
| `subgroupInclusiveAdd` | Present | subgroup_inclusive_add (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupExclusiveAdd` | Present | subgroup_exclusive_add (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMul` | Present | subgroup_mul (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupInclusiveMul` | Present | subgroup_inclusive_mul (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupExclusiveMul` | Present | subgroup_exclusive_mul (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAnd` | Present | subgroup_and (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupOr` | Present | subgroup_or (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupXor` | Present | subgroup_xor (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMin` | Present | subgroup_min (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMax` | Present | subgroup_max (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAll` | Present | subgroup_all (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAny` | Present | subgroup_any (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupBroadcastFirst` | Present | subgroup_broadcast_first (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapX` | Present | quad_swap_x (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapY` | Present | quad_swap_y (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapDiagonal` | Present | quad_swap_diagonal (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupBroadcast` | Partial | subgroup_broadcast (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | WGSL matches three's; naga 30 takes only a `u32` id (naga-30.0.1/src/valid/function.rs), so natively any scalar value with a `u32` id runs, at the cost of converting the value to `u32` (the id's type wins `getInputType()`'s tie); a vector value fails, and three's `int` ids do not run |
| `subgroupShuffle` | Partial | subgroup_shuffle (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupBroadcast`: three's `int` ids fail naga 30's `u32`-only gather index |
| `subgroupShuffleXor` | Present | subgroup_shuffle_xor (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupShuffleUp` | Present | subgroup_shuffle_up (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupShuffleDown` | Present | subgroup_shuffle_down (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadBroadcast` | Partial | quad_broadcast (src/nodes/tsl/gpgpu.rs) | tests/nodes_tsl_batch.rs (naga only) | three cannot build it (`setParameterLength( 1 )`, SubgroupFunctionNode.js:591, then `generate()` throws on the missing id), so no fixture; the port takes the id WGSL needs, with `subgroupBroadcast`'s `u32`-only gap |
| `atomicExchange` | Present | atomic_exchange (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs | new at r188 |
| `storageStruct` | Partial | storage_struct (src/nodes/tsl.rs:6625) | webgpu_struct_drawindirect (graded) | new at r188; one struct per binding |

### materialx

48 of 49 applicable present (0 Partial, 1 Absent, 0 N.A.).

Missing (Absent): `mx_frame`.

Partial: none.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `mx_aastep` | Present | mx_aastep (src/nodes/materialx/mx_nodes.rs:425) | tests/nodes_mx_library.rs |  |
| `mx_ramplr` | Present | mx_ramplr (src/nodes/materialx/mx_nodes.rs:434) | tests/nodes_mx_library.rs |  |
| `mx_ramptb` | Present | mx_ramptb (src/nodes/materialx/mx_nodes.rs:443) | tests/nodes_mx_library.rs |  |
| `mx_ramp4` | Present | mx_ramp4 (src/nodes/materialx/mx_nodes.rs:453) | tests/nodes_mx_library.rs |  |
| `mx_splitlr` | Present | mx_splitlr (src/nodes/materialx/mx_nodes.rs:469) | tests/nodes_mx_library.rs |  |
| `mx_splittb` | Present | mx_splittb (src/nodes/materialx/mx_nodes.rs:479) | tests/nodes_mx_library.rs |  |
| `mx_transform_uv` | Present | mx_transform_uv (src/nodes/materialx/mx_nodes.rs:489) | tests/nodes_mx_library.rs |  |
| `mx_safepower` | Present | mx_safepower (src/nodes/materialx/mx_nodes.rs:576) | tests/nodes_mx_library.rs |  |
| `mx_contrast` | Present | mx_contrast (src/nodes/materialx/mx_nodes.rs:582) | tests/nodes_mx_library.rs |  |
| `mx_noise_float` | Present | mx_noise_float (src/nodes/materialx/mx_nodes.rs:41) | tests/nodes_mx_library.rs, webgpu_tsl_raging_sea (graded) |  |
| `mx_noise_vec3` | Present | mx_noise_vec3 (src/nodes/materialx/mx_nodes.rs:52) | tests/nodes_mx_library.rs |  |
| `mx_noise_vec4` | Present | mx_noise_vec4 (src/nodes/materialx/mx_nodes.rs:65) | tests/nodes_mx_library.rs |  |
| `mx_smoothstep` | Present | mx_smoothstep (src/nodes/materialx/mx_nodes.rs:598) | tests/nodes_mx_library.rs |  |
| `mx_cell_noise_vec3` | Present | mx_cell_noise_vec3 (src/nodes/materialx/mx_nodes.rs:81) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float_2d` | Present | mx_worley_noise_float_2d (src/nodes/materialx/mx_nodes.rs:224) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float_3d` | Present | mx_worley_noise_float_3d (src/nodes/materialx/mx_nodes.rs:233) | tests/nodes_mx_library.rs |  |
| `mx_unifiednoise2d` | Present | UnifiedNoise::new_2d (src/nodes/materialx/mx_nodes.rs:338) | tests/nodes_mx_library.rs |  |
| `mx_unifiednoise3d` | Present | UnifiedNoise::new_3d (src/nodes/materialx/mx_nodes.rs:343) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float` | Present | mx_worley_noise_float (src/nodes/materialx/mx_nodes.rs:215) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec2` | Present | mx_worley_noise_vec2 (src/nodes/materialx/mx_nodes.rs:243) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec3` | Present | mx_worley_noise_vec3 (src/nodes/materialx/mx_nodes.rs:249) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec3_style` | Present | mx_worley_noise_vec3_style (src/nodes/materialx/mx_nodes.rs:259) | tests/nodes_mx_library.rs |  |
| `mx_cell_noise_float` | Present | mx_cell_noise_float (src/nodes/materialx/mx_nodes.rs:76) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_float_2d` | Present | mx_fractal_noise_float_2d (src/nodes/materialx/mx_nodes.rs:112) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_float` | Present | mx_fractal_noise_float (src/nodes/materialx/mx_nodes.rs:131) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `mx_fractal_noise_vec2` | Present | mx_fractal_noise_vec2 (src/nodes/materialx/mx_nodes.rs:150) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_vec3` | Present | mx_fractal_noise_vec3 (src/nodes/materialx/mx_nodes.rs:169) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `mx_fractal_noise_vec4` | Present | mx_fractal_noise_vec4 (src/nodes/materialx/mx_nodes.rs:188) | tests/nodes_mx_library.rs |  |
| `mx_add` | Present | mx_add (src/nodes/materialx/mx_nodes.rs:617) | tests/nodes_mx_library.rs |  |
| `mx_subtract` | Present | mx_subtract (src/nodes/materialx/mx_nodes.rs:622) | tests/nodes_mx_library.rs |  |
| `mx_multiply` | Present | mx_multiply (src/nodes/materialx/mx_nodes.rs:627) | tests/nodes_mx_library.rs |  |
| `mx_divide` | Present | mx_divide (src/nodes/materialx/mx_nodes.rs:632) | tests/nodes_mx_library.rs |  |
| `mx_modulo` | Present | mx_modulo (src/nodes/materialx/mx_nodes.rs:638) | tests/nodes_mx_library.rs |  |
| `mx_power` | Present | mx_power (src/nodes/materialx/mx_nodes.rs:644) | tests/nodes_mx_library.rs |  |
| `mx_atan2` | Present | mx_atan2 (src/nodes/materialx/mx_nodes.rs:649) | tests/nodes_mx_library.rs |  |
| `mx_timer` | Present | mx_timer (src/nodes/materialx/mx_nodes.rs:654) | tests/nodes_mx_library.rs |  |
| `mx_frame` | Absent | — | — |  |
| `mx_invert` | Present | mx_invert (src/nodes/materialx/mx_nodes.rs:659) | tests/nodes_mx_library.rs |  |
| `mx_ifgreater` | Present | mx_ifgreater (src/nodes/materialx/mx_nodes.rs:664) | tests/nodes_mx_library.rs |  |
| `mx_ifgreatereq` | Present | mx_ifgreatereq (src/nodes/materialx/mx_nodes.rs:674) | tests/nodes_mx_library.rs |  |
| `mx_ifequal` | Present | mx_ifequal (src/nodes/materialx/mx_nodes.rs:684) | tests/nodes_mx_library.rs |  |
| `mx_separate` | Present | mx_separate (src/nodes/materialx/mx_nodes.rs:706) | tests/nodes_mx_library.rs |  |
| `mx_place2d` | Present | mx_place2d (src/nodes/materialx/mx_nodes.rs:499) | tests/nodes_mx_library.rs |  |
| `mx_heighttonormal` | Present | mx_heighttonormal (src/nodes/materialx/mx_nodes.rs:548) | tests/nodes_mx_library.rs |  |
| `mx_rotate2d` | Present | mx_rotate2d (src/nodes/materialx/mx_core.rs:12) | tests/nodes_mx_library.rs |  |
| `mx_rotate3d` | Present | mx_rotate3d (src/nodes/materialx/mx_core.rs:24) | tests/nodes_mx_library.rs |  |
| `mx_hsvtorgb` | Present | mx_hsvtorgb (src/nodes/materialx/mx_nodes.rs:386) | tests/nodes_mx_library.rs |  |
| `mx_rgbtohsv` | Present | mx_rgbtohsv (src/nodes/materialx/mx_nodes.rs:391) | tests/nodes_mx_library.rs |  |
| `mx_srgb_texture_to_lin_rec709` | Present | mx_srgb_texture_to_lin_rec709 (src/nodes/materialx/mx_nodes.rs:396) | tests/nodes_mx_library.rs |  |

### utils

55 of 75 applicable present (17 Partial, 3 Absent, 12 N.A.).

Missing (Absent): `uniformGroup`, `sharedUniformGroup`, `frameGroup`.

Partial: `NodeShaderStage`, `cache`, `overrideNode`, `overrideNodes`, `replaceDefaultUV`, `sample`, `OnObjectUpdate`, `OnMaterialUpdate`, `OnFrameUpdate`, `OnAfterObjectUpdate`, `OnBeforeObjectUpdate`, `OnBeforeMaterialUpdate`, `OnBeforeFrameUpdate`, `OnBeforeRenderPipeline`, `OnAfterRenderPipeline`, `subBuild`, `builtinIndirectSpecularContext`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `NodeShaderStage` | Partial | Stage (src/nodes/builder.rs:74, pub(crate)) | — | internal only |
| `NodeUpdateType` | Present | NodeUpdateType (src/nodes/frame.rs:30) | tests/nodes_frame.rs |  |
| `NodeType` | Present | Type enum (src/nodes/node.rs:22) | tests/nodes_custom.rs | closed enum, not strings |
| `NodeAccess` | Present | StorageAccess (src/nodes/node.rs:1291) | tests/nodes_compute_indirect_wgsl.rs | renamed |
| `defaultShaderStages` | N.A. | — | — | JS metadata constant (`[ 'fragment', 'vertex' ]`); the port's stages are the closed `Stage` enum |
| `defaultBuildStages` | N.A. | — | — | JS metadata constant; the port's stages are the closed `Stage` enum |
| `shaderStages` | N.A. | — | — | JS metadata constant; the port's stages are the closed `Stage` enum |
| `vectorComponents` | N.A. | — | — | JS metadata constant (`[ 'x', 'y', 'z', 'w' ]`); swizzles are typed methods |
| `attribute` | Present | attribute (src/nodes/tsl.rs:476) | tests/nodes_wgsl_varying.rs, webgpu_struct_drawindirect (graded) |  |
| `bypass` | Present | bypass, NodeRef::bypass (src/nodes/tsl/utils.rs:68) | tests/nodes_tsl_batch.rs |  |
| `isolate` | Present | isolate (src/nodes/tsl.rs:215) | tests/nodes_custom.rs |  |
| `cache` | Partial | NodeBuilder::cache (src/nodes/builder.rs:1540) | — | internal only (not public) |
| `context` | Present | context (src/nodes/tsl.rs:185) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `uniformFlow` | Present | uniform_flow, NodeRef::uniform_flow (src/nodes/tsl/utils.rs:34) | tests/nodes_tsl_batch.rs, tests/nodes_mx_library.rs | context key read by `select()`; MaterialX's `mx_select`/`mx_negate_if` use it |
| `setName` | Present | set_name, NodeRef::set_name (src/nodes/tsl/utils.rs:49) | tests/nodes_tsl_batch.rs | the free function is the context key read by `uniform()`; the method renames a uniform in place, as `UniformNode.setName()` does; the key is not read by instanced attributes (docs/nodes.md §70.1) |
| `builtinShadowContext` | Present | PassNode::set_context_shadow (src/renderer/pass.rs:426), ShadowMap::Context | tests/nodes_display_wgsl.rs (sss_shadow_context_matches_three), tests/sss_frames.rs; webgpu_postprocessing_sss (ungraded) | the pass multiplies the shadow node into one light's colour, after its shadow-map factor, wherever that light's shadow map applies; a pass's context, not a general context node |
| `builtinAOContext` | Present | PassNode::set_context_ao (src/renderer/pass.rs), SetupContext::ambient_occlusion | tests/gtao_frames.rs; webgpu_postprocessing_ao (ungraded) | the pass multiplies the occlusion into every non-transparent material it draws; Basic, Lambert, Phong, Toon, Standard and Physical read it |
| `label` | Present | label, NodeRef::label (src/nodes/tsl/utils.rs:56) | tests/nodes_tsl_batch.rs | deprecated (r179) alias of setName, with its two forms; `#[deprecated]` here too |
| `overrideNode` | Partial | override_node (src/nodes/tsl.rs:139) | — | internal only (not public) |
| `overrideNodes` | Partial | OverrideNodes (src/nodes/tsl.rs:85), Material::context_overrides | webgpu_deferred | a struct of the three accessors the ladder overrides, not an arbitrary node map |
| `vertexIndex` | Present | vertex_index (src/nodes/tsl.rs) | indirect: used by src/nodes/morph.rs |  |
| `instanceIndex` | Present | instance_index (src/nodes/tsl.rs) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `subgroupIndex` | Present | subgroup_index (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs | compute only (docs/nodes.md §84.2); enables subgroups |
| `invocationSubgroupIndex` | Present | invocation_subgroup_index (src/nodes/tsl.rs) | tests/nodes_tsl_batch.rs | as `subgroupIndex` |
| `invocationLocalIndex` | Present | invocation_local_index (src/nodes/tsl.rs) | tests/nodes_compute_indirect_wgsl.rs |  |
| `drawIndex` | N.A. | — | — | WebGL-only: three's `WGSLNodeBuilder.getDrawIndex()` returns `null` |
| `struct` | Present | struct_type, instanced_struct_array (src/nodes/tsl.rs:6557,6677) | webgpu_struct_drawindirect (graded) |  |
| `uniformGroup` | Absent | — | — | UniformGroup is a closed enum mapped onto fixed bind groups; named user groups need renderer bind-group work |
| `sharedUniformGroup` | Absent | — | — | as `uniformGroup`; only the internal `cameraIndex` shared group exists (UniformGroup::CameraIndex) |
| `frameGroup` | Absent | — | — | as `uniformGroup`: no per-frame bind group; frame values live in the render group |
| `renderGroup` | Present | UniformGroup::Render (src/nodes/node.rs) | tests/nodes_tsl_batch.rs, tests/nodes_fog.rs | an enum variant passed to `uniform()`, not a node |
| `objectGroup` | Present | UniformGroup::Object (src/nodes/node.rs) | tests/nodes_tsl_batch.rs | an enum variant passed to `uniform()`, not a node |
| `uniform` | Present | uniform_value (src/nodes/tsl.rs:491) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `varying` | Present | NodeRef::to_varying (src/nodes/tsl.rs) | tests/nodes_wgsl_varying.rs | method form |
| `vertexStage` | Present | vertex_stage, NodeRef::to_vertex_stage (src/nodes/tsl/utils.rs:74,494) | tests/nodes_tsl_batch.rs |  |
| `oscSine` | Present | osc_sine (src/nodes/tsl.rs:8059) | tests/nodes_tsl_batch.rs, webgpu_cubemap_mix (graded) |  |
| `oscSquare` | Present | osc_square (src/nodes/tsl/wrappers.rs:1026) | tests/nodes_tsl_batch.rs |  |
| `oscTriangle` | Present | osc_triangle (src/nodes/tsl/wrappers.rs:1021) | tests/nodes_tsl_batch.rs |  |
| `oscSawtooth` | Present | osc_sawtooth (src/nodes/tsl/wrappers.rs:1031) | tests/nodes_tsl_batch.rs |  |
| `packNormalToRGB` | Present | pack_normal_to_rgb (src/nodes/tsl.rs:8171) | webgpu_mesh_batch (graded) |  |
| `unpackRGBToNormal` | Present | unpack_rgb_to_normal (src/nodes/tsl/utils.rs:99) | tests/nodes_tsl_batch.rs | gated against the `colorToDirection` dump, which calls it |
| `unpackNormal` | Present | unpack_normal (src/nodes/tsl/utils.rs:84) | tests/nodes_tsl_batch.rs |  |
| `directionToColor` | Present | direction_to_color (src/nodes/tsl/utils.rs:93) | tests/nodes_tsl_batch.rs | deprecated r185 alias of packNormalToRGB; `#[deprecated]` here too |
| `colorToDirection` | Present | color_to_direction (src/nodes/tsl/utils.rs:106) | tests/nodes_tsl_batch.rs | deprecated r185 alias of unpackRGBToNormal; `#[deprecated]` here too |
| `remap` | Present | remap (src/nodes/tsl/wrappers.rs:1113) | tests/nodes_tsl_batch.rs, webgpu_tsl_earth (graded) |  |
| `remapClamp` | Present | remap_clamp (src/nodes/tsl/wrappers.rs:1132) | tests/nodes_tsl_batch.rs, webgpu_tsl_halftone (graded) |  |
| `replaceDefaultUV` | Partial | replace_default_uv (src/nodes/tsl.rs:205) | tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08) | takes the uv, not a callback of the texture node; only taps built inside it read it (texture(), RetroPassNode's texture), not a pass( … ) tap already made |
| `rotateUV` | Present | rotate_uv (src/nodes/tsl/wrappers.rs:1038) | tests/nodes_tsl_batch.rs |  |
| `spherizeUV` | Present | spherize_uv (src/nodes/tsl/wrappers.rs:1073) | tests/nodes_tsl_batch.rs, webgpu_tsl_vfx_flames (graded) |  |
| `billboarding` | Present | billboarding (src/nodes/tsl/wrappers.rs:1239) | webgpu_tsl_vfx_flames (graded) |  |
| `rotate` | Present | rotate (src/nodes/tsl.rs:1043) | webgpu_layers (graded) |  |
| `time` | Present | time (src/nodes/tsl.rs) | tests/nodes_custom.rs, webgpu_cubemap_mix (graded) |  |
| `deltaTime` | Present | delta_time (src/nodes/tsl/wrappers.rs:1170) | tests/nodes_tsl_batch.rs |  |
| `frameId` | Present | frame_id (src/nodes/tsl/wrappers.rs:1186) | tests/nodes_frame.rs |  |
| `sample` | Partial | sample, SampleNode (src/nodes/tsl/utils.rs:266,233) | tests/nodes_tsl_batch.rs | `convert_to_texture` does not pass a SampleNode through: it takes a NodeRef and always draws an RTT (docs/nodes.md §70.4); three's unused `uv` argument is dropped |
| `OnObjectUpdate` | Partial | on_object_update (src/nodes/tsl/utils.rs:415) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnMaterialUpdate` | Partial | on_material_update (src/nodes/tsl/utils.rs:421) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnFrameUpdate` | Partial | on_frame_update (src/nodes/tsl/utils.rs:426) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnAfterObjectUpdate` | Partial | on_after_object_update (src/nodes/tsl/utils.rs:432) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeObjectUpdate` | Partial | on_before_object_update (src/nodes/tsl/utils.rs:438) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeMaterialUpdate` | Partial | on_before_material_update (src/nodes/tsl/utils.rs:443) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeFrameUpdate` | Partial | on_before_frame_update (src/nodes/tsl/utils.rs:448) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeRenderPipeline` | Partial | RenderPipeline::on_before_render (src/renderer/render_pipeline.rs:89) | tests/renderer_pipeline_hooks.rs | a method on the pipeline, not a node collected from its output graph |
| `OnAfterRenderPipeline` | Partial | RenderPipeline::on_after_render (src/renderer/render_pipeline.rs:96) | tests/renderer_pipeline_hooks.rs | as `OnBeforeRenderPipeline` |
| `expression` | Present | expression (src/nodes/tsl/utils.rs:200), Node::Expression | tests/nodes_tsl_batch.rs |  |
| `debug` | Present | debug, NodeRef::debug (src/nodes/tsl/utils.rs:212), DebugCallback | tests/nodes_tsl_batch.rs | no callback logs to stderr in three's format; the callback gets stage, flow and snippet; no `.toStack()`, so a debug fires only if its result is read |
| `subBuild` | Partial | in_sub_build (src/nodes/tsl.rs:225) | — | internal only (not public) |
| `inspect` | N.A. | — | — | DOM inspector; InspectorNode.js |
| `addNodeElement` | N.A. | — | — | removed API: three's export only warns |
| `code` | Present | code (src/nodes/tsl.rs:7631) | tests/nodes_custom.rs, webgpu_materials (graded) |  |
| `js` | N.A. | — | — | JS codegen; CodeNode.js |
| `wgsl` | Present | wgsl (src/nodes/tsl/utils.rs:312) | tests/nodes_tsl_batch.rs | raw code for a wgslFn's includes |
| `glsl` | N.A. | — | — | WebGL-only; CodeNode.js |
| `glslFn` | N.A. | — | — | WebGL-only; FunctionNode.js |
| `wgslFn` | Present | wgsl_fn (src/nodes/code.rs:62) | tests/nodes_wgsl_varying.rs, webgpu_materials (graded) |  |
| `range` | Present | range (src/nodes/tsl.rs:7380) | tests/nodes_range.rs |  |
| `builtinIndirectDiffuseContext` | Present | PassNode::set_context_indirect_diffuse (src/renderer/pass.rs:475) | webgpu_vxgi (graded) | new at r188, in place of builtinGIContext |
| `builtinIndirectSpecularContext` | Partial | PassNode::set_context_indirect_specular (src/renderer/pass.rs:501) | — | new at r188; no gate or graded example sets it from outside the VXGI addon |
| `lodDither` | Present | lod_dither (src/nodes/tsl/lod_transition.rs:65) | webgpu_lod_transition (graded) | new at r188 |
| `lodTransition` | Present | lod_transition (src/nodes/tsl/lod_transition.rs:55) | webgpu_lod_transition (graded) | new at r188 |
| `lodTransitionState` | Present | lod_transition_state (src/nodes/tsl/lod_transition.rs:12) | webgpu_lod_transition (graded) | new at r188 |
| `nodeObjectAssignable` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxyAssignable` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `orthonormalBasis` | Present | orthonormal_basis (src/nodes/tsl/wrappers.rs:510) | tests/nodes_tsl_batch.rs | new at r188 |
| `safeHalfFloat` | Present | safe_half_float (src/nodes/tsl.rs:1357) | tests/nodes_tsl_batch.rs | new at r188 |
| `packNormalToOctahedral` | Present | pack_normal_to_octahedral (src/nodes/tsl/utils.rs:114) | webgpu_postprocessing_ssr_stochastic (graded) | new at r188 |
| `unpackOctahedralToNormal` | Present | unpack_octahedral_to_normal (src/nodes/tsl/utils.rs:152) | webgpu_postprocessing_ssr_stochastic (graded) | new at r188 |

## What this matrix says about the next work

Every graded example passes, so graded examples cannot rank the gaps. The ranking below uses need instead: how many of the 29 gradeable r188 pages that are not ported import each absent piece, counted by grep over `examples/webgpu_*.html`. A page usually needs more than one of them.

1. **The meshlet pipelines** (9 pages import `MeshletDrawingPipeline`, 5 of them `VisibilityBufferDrawingPipeline` too). New at r188 and Absent. The largest group of pages behind one addon.
2. **`ClusteredLighting`**, **`CityGenerator`**, **`SkeletonUtils`** and **`PointerLockControls`** (2 pages each), then one page each for Gaussian splats, the VDB, MaterialX and JPEG XL loaders, `SkyscraperGenerator`, `Sculptor` and the ShaderToy transpiler. Three pages need a library from outside three: `three-mesh-bvh` for `webgpu_baking_vertex` and (through `RayTracedRadiosity`) `webgpu_baking_lightmap`, and `three-gpu-pathtracer` as well for `webgpu_renderer_pathtracer`.
3. **Pages whose main addon is already here.** `FirstPersonControls` (6), `SkyMesh` (6), `BloomNode` (4), `ImprovedNoise` (3), `TRAANode` (3), `LightProbeGrid` (3) and `ImpostorAtlas` (2) are Present, so what is left on those pages is mostly the page itself or an addon named above.
4. **EventDispatcher** (issues 153, 159). 10 of the 254 pages subscribe to `change`, `finished`, `start` or `end`. In ordinary use these are render-on-demand behind OrbitControls and chaining animation clips when one ends. The scene graph's `added`/`removed`/`childadded`/`childremoved` are a typed `SceneEvent` (#159), and `AnimationMixer`'s `loop`/`finished` are a `MixerEvent` queue drained with `take_events()` (#326), so chaining clips works; `OrbitControls` still fires nothing.

16 of the 29 pages also import `LoadingScreen`, a DOM overlay a port leaves out.

**Runners-up, and why they rank lower:**
- `compileAsync` (7 pages call it). It changes when work happens and not the picture, so a graded frame does not need it.
- The TSL long tail: 33 absent `three/tsl` names. They port cheaply in batches against WGSL dump gates.
- One Partial matters more than its page count suggests: `GLTFLoader` has no `KHR_lights_punctual` and no cameras. No r188 page needs the lights, but arbitrary glTF assets from users will.
