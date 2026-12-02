# Settings

Environment variables override the in-game menu's settings (`settings.ini` in the game directory) for one run.

## Game and paths

| Variable | Default | Effect |
| --- | --- | --- |
| `MHP3RD_GAME_DIR` | unset | The game directory, when no argument names it |
| `MHP3RD_OVERLAY_DIR` | `overlays/` next to the executable | Directory of overlay libraries |
| `MHP3RD_BACKUP_REMINDER` | unset | `0`: never ask to back up the saves this run; `1`: ask at every start, even in a scripted run or with the setting off. Unset, the reminder follows the menu setting and skips runs driven by `MHP3RD_INPUT_SCRIPT`, `MHP3RD_INPUT_LIVE` or `MHP3RD_AUTO_CONFIRM` |
| `MHP3RD_FONT` | a system CJK font | Font to draw the game's text with: a `.ttf`, `.otf`, `.ttc` or `.otc` file, with `#N` after the path for the Nth face of a collection. Glyphs it lacks come from the default, a Japanese system font (Noto Sans CJK) |
| `MHP3RD_UI_FONT` | a system font | TrueType font for the in-game menu |

## Video

| Variable | Default | Effect |
| --- | --- | --- |
| `MHP3RD_INTERNAL_SCALE` | `2` | Render resolution as a multiple of 480×272, or `auto` for the window's size (menu: Resolution) |
| `MHP3RD_NO_RENDER` | off | Run without a window. Emulated time is not held to real time |
| `MHP3RD_WINDOW_TITLE` | `yokuma` | Title of the game window, to tell instances apart |
| `MHP3RD_UNTHROTTLED` | off | Let emulated time run ahead of real time, so the game runs as fast as it can be drawn (menu: Game speed) |
| `MHP3RD_FAST_LOADING` | on | `0` keeps loads at the PSP's pace (menu: Fast Loading). See Fast loading |
| `MHP3RD_FAST_FORWARD` | `hold` | `toggle` makes the Fast-forward key a switch; `off` (or `0`) makes it do nothing (menu: Fast-Forward). See Fast-forward |
| `MHP3RD_FAST_FORWARD_SPEED` | `3` | Times real time while fast-forwarding, 2 to 8 (menu: Fast-Forward Speed) |
| `MHP3RD_FRAME_RATE` | `30` | `45`, `60`, `90`, `120` or `display`: present frames in between the game's 30 (menu: Frame rate). See Frame rate |
| `MHP3RD_FRAME_RATE_AUTO` | on | `0` keeps the chosen frame rate even when the game falls behind (menu: Lower when behind) |
| `MHP3RD_NO_MATERIAL_COLOR` | off | Leave unlit geometry without vertex colours white instead of taking the material colour |
| `MHP3RD_NO_LIGHTING` | off | Draw lit geometry with the flat white stand-in used before lighting existed, and without fog, to compare a scene with and without them |
| `MHP3RD_NO_FOG` | off | Turn fog off and keep lighting |
| `MHP3RD_NO_FB_TEXTURES` | off | Decode every texture from guest memory, as before, instead of sampling the render target when the game textures from a framebuffer it drew, and stop writing framebuffers back to guest memory for the shown frame and for GE block transfers |
| `MHP3RD_TEXTURE_PACK` | unset | `0` turns the HD texture pack off, `1` on; a folder path loads the pack from that folder instead, ahead of an imported one (menu: Texture pack) |
| `MHP3RD_TEXTURE_PACK_MEMORY` | `1024` | Megabytes of GPU memory for texture pack images; the least recently drawn are dropped above it |
| `MHP3RD_TEXTURE_DUMP` | unset | Write every texture the game uploads, once, as a PNG named by its texture pack key into this folder, to start a pack from |
| `MHP3RD_PICTURE_BESIDE_CUTOUT` | off | Put the picture beside a display cutout, moved off the cutout's side, instead of centring it. Nothing changes on a screen without a cutout |
| `MHP3RD_CRISP_TEXT` | on | `0` draws the game's text as before, magnified from its 20-pixel glyphs (menu: Sharp Text). See Sharper text and 2D textures |
| `MHP3RD_UI_TEXTURES` | `off` | `sharp` or `mmpx`: how the 2D interface's textures are drawn above ×1 (menu: UI textures) |
| `MHP3RD_NO_SPRITE_CLAMP` | off | Let 2D tiles sample outside their own texels, as before; above ×1 this shows faint lines along the tile edges of 2D screens |
| `MHP3RD_SCREENSHOT_DIR` | unset | Write BMP frames into this directory |
| `MHP3RD_SCREENSHOT_EVERY` | `60` | Frames between screenshots |
| `MHP3RD_PERF` | off | `1` shows the full performance overlay and logs frame statistics once per second; `log` only logs them; `compact` shows the compact overlay; `compact+log` adds the same log (menu: Performance Overlay). See Performance statistics |
| `MHP3RD_NO_CACHED_READBACK` | off | Keep the frame written back to guest memory in the first host-visible memory type, as before, instead of a host-cached one; on a Steam Deck the CPU copy out of it then takes ~3 ms a frame instead of a fraction of one |
| `MHP3RD_NO_DIRECT_VERTICES` | off | Expand every draw into a plain triangle list on the CPU, as before, instead of writing a transformed draw's decoded vertices once with an index list |
| `MHP3RD_NO_LOOKUP_CACHE` | off | Look every draw's pipeline and texture up in the renderer's caches, as before, instead of reusing the previous draw's and what the display list already resolved |
| `MHP3RD_NO_BUFFER_REUSE` | off | Allocate the texture decoder's working buffers, the staging buffer and command buffer of each texture upload, and the pixels of a framebuffer read back for a block transfer every time, as before, instead of keeping them for the next use |
| `MHP3RD_NO_DRAW_MERGE` | off | Record every draw with all of its state, as before, instead of setting only the state that changed and merging consecutive transformed draws with identical state into one draw call |
| `MHP3RD_NO_GPU_TIMESTAMPS` | off | Do not time the GPU with timestamp queries; the perf line reads `gpu n/a` |
| `MHP3RD_FRAMES_IN_FLIGHT` | `2` | `1` waits for the GPU to finish each frame before the next is recorded, as before, instead of recording a frame while the GPU draws the one before. The frame written back to guest memory reaches it at the same flip either way |
| `MHP3RD_SYNC_UPLOADS` | off | Copy each new texture with a command buffer of its own and wait for the queue to go idle, and wait again before destroying an evicted one, as before, instead of copying it ahead of the frame's commands in the same submission and destroying evicted ones once their frames have finished |
| `MHP3RD_NO_PIPELINE_CACHE` | off | Create every pipeline without the cache kept in `pipeline_cache.bin` |
| `MHP3RD_NO_TRIVIAL_ALPHA_VARIANTS` | off | Keep the alpha-test shader for enabled `>= 0` and `<= 255` comparisons with a full mask; normally these always-passing comparisons use the existing shader without `discard` |
| `MHP3RD_NO_OPAQUE_DRAWS` | off | Keep alpha-test and source-alpha blending for provably opaque draws; the optimization retains perspective-varying alpha because rounding can change its comparison result. Restores the earlier rendering path |
| `MHP3RD_NO_COARSE_EFFECTS` | off | Shade every pixel of translucent 3D effects, as before. Normally, from ×4 on and where the driver offers `VK_KHR_fragment_shading_rate` with a 2×2 rate, textured blended draws that leave the depth buffer alone (smoke, snow, breath, dust: PSP-sized images stretched over the screen) are shaded once per 2×2 pixels, while blending, the depth test and their geometric edges stay per pixel; an alpha-tested cutout inside such a quad is decided per block. Draws that sample a picture the renderer drew stay per pixel. GPU compatibility mode turns it off, and a pipeline the driver refuses with it is made per pixel. Near the camera such effects covered the screen 12–16 times per picture in a Barioth fight at 2560×1600 on a Snapdragon 8 Gen 3 tablet. The log says `[render] translucent effects shaded …` |
| `MHP3RD_NO_ALPHA_VARIANTS` | off | Use the one fragment shader that tests alpha for every draw, as before, instead of pipelines without the test (and so without `discard`) for draws that have none |
| `MHP3RD_NO_PLAIN_ALPHA_VARIANTS` | off | Restore the original plain fragment shader for every compatibility/fallback draw. Normally, pipelines without an alpha test use a separate shader with neither specialization constants nor `discard`. Tested alpha-rejecting draws retain the original plain shader; a driver refusal also falls back to it |
| `MHP3RD_NO_CLEAR_LOAD` | off | Load the target's colour and depth at the start of every render pass, as before, even when the pass begins with a clear that writes all of them |
| `MHP3RD_NO_FAST_DECODE` | off | Decode every vertex with the general loop, as before, instead of a loop specialised for the run's formats. `MHP3RD_CHECK_DECODE` runs both and reports runs whose vertices differ |
| `MHP3RD_NO_SPARSE_VERTEX_DECODE` | off | Restore full min/max-span CPU decoding for indexed skinned draws. At the ordinary game presentation rate, sparse single-morph draws decode only referenced vertices with unchanged attributes, indices and skinning arithmetic. Interpolation retains full spans because an older frame can reference vertices unused by the newer primitive. Raw GPU, through, morph and noncontiguous paths also retain their existing behavior. `MHP3RD_CHECK_DECODE=1` compares gathered vertices with full-span results and reports positive comparison counts |
| `MHP3RD_GPU_DECODE` | off | `1` hands the guest's own vertex bytes of every transformed draw to the vertex shader, which decodes and skins them, instead of decoding and skinning them on the CPU. Off by default: on the Steam Deck (radv) it hung the GPU (`ring gfx timeout`) at the character select screen. Through-mode draws, sprites and morphing vertices are decoded on the CPU either way |
| `MHP3RD_CHECK_GPU_DECODE` | off | Turns GPU vertex decode on and has the vertex shader write what it decoded to a buffer, decodes every checked draw on the CPU too, and compares them after the frame; a `[gpu-decode-check]` line every 300 frames counts vertices equal bit for bit, within rounding (skinned positions, whose bone terms the GPU sums with its own rounding) and different. Needs `vertexPipelineStoresAndAtomics` |
| `MHP3RD_NO_ROBUST_BUFFERS` | off | Turns off `robustBufferAccess`, which the renderer enables when the device offers it, so that a shader reading past a buffer gets zeros instead of whatever memory lies there |
| `MHP3RD_GPU_BREADCRUMBS` | off | For a GPU hang (`VK_ERROR_DEVICE_LOST`, or `amdgpu ... ring gfx timeout` in the kernel log): writes numbered markers into the command stream with `VK_AMD_buffer_marker`, and when the device is lost prints the last marker the GPU finished, the last it reached and the last queued, with what each one was (frame begin, render pass, uploads, replay, copy to the window). Needs a device with that extension (radv, AMD on Windows) |
| `MHP3RD_NO_TIGHT_MERGE` | off | Starts every draw's vertices on a 16-byte boundary, as before, which keeps about half the draws that could merge from merging |
| `MHP3RD_SYNC_TEXTURE_DECODE` | off | Decodes each new texture on the spot, as before, instead of copying its bytes and palette when it is drawn and decoding it on background threads until the frame is submitted |
| `MHP3RD_NO_FAST_TEXTURE_DECODE` | off | Decodes textures texel by texel with every palette entry read from guest memory again, as before. `MHP3RD_CHECK_TEXTURE_DECODE` decodes every texture both ways and compares them |
| `MHP3RD_NO_PIPELINE_PREWARM` | off | Makes each pipeline when a draw first needs it, instead of making the last run's pipelines (`pipeline_keys.bin`) on a background thread from the start |
| `MHP3RD_TRACE_RENDER` | off | A `[render-split]` line each second: the render thread's milliseconds per game frame running display lists (parsing, vertex decode, the renderer's handling of each draw with its texture and command recording) and on interpolation, replays, presents and the write-back. Timed with the CPU's own counter, so the frame barely changes |
| `MHP3RD_NO_FAST_STORE` | off | Convert the frame written back to guest memory pixel by pixel, as before, instead of a row at a time |
| `MHP3RD_TEXTURE_CACHE_LIMIT` | `1024` | Keep at most this many decoded textures on the GPU; a small number tests eviction |
| `MHP3RD_GPU_COMPAT` | `auto` | `1` or `on` forces GPU compatibility mode on, `0` or `off` keeps it off even when the start-up self-test fails (menu: GPU compatibility) |
| `MHP3RD_NO_GPU_COMPAT_NOTICE` | off | Suppresses the one-time activation notification for diagnostic comparisons; the selected compatibility mode and GPU fallbacks are unchanged |
| `MHP3RD_NO_GPU_SELFTEST` | off | Skips the start-up self-test of the GE's pipelines |
| `MHP3RD_GPU_SELFTEST` | unset | `fail` counts the self-test's result with the specialized fragment shader as wrong, so Auto turns GPU compatibility mode on (with the setting Off, the retry with the plain shader runs); `fail-all` counts every result as wrong, so the note over the game shows; `fail-alpha-free` counts a GPU compatibility result as wrong while its alpha-free shader draws, so the test runs again with the original plain shader, which every pipeline then keeps. For testing the fallbacks on any GPU |
| `MHP3RD_DESCRIPTOR_POOL_SETS` | per pool | Makes every descriptor pool hold this many sets (textures 512, the lighting set 4, pre-rotation 8). Pools are counted exactly as declared, the way phone drivers count them, and a full one makes the next; a small number (`16`) exercises that growth on any GPU, and a `[render] texture sets: pool N …` line says each time |
| `MHP3RD_DESCRIPTOR_POOL_LIMIT` | per kind | At most this many pools of each kind (textures 32, the lighting set 4, pre-rotation 8). With a small `MHP3RD_DESCRIPTOR_POOL_SETS` it makes sets run out, to test that a texture, a sharper copy or a render-target copy that gets no set is drawn without it instead of stopping the game |
| `MHP3RD_GPU_FAIL_PIPELINES` | off | Refuses every pipeline with the specialized fragment shader, as a driver that cannot build one would, so the fallback to the plain shader (and under Auto, GPU compatibility mode) runs on any GPU. `play` refuses them only once the start-up self-test is done, as a driver that fails on a pipeline first needed in play would. `plain-alpha-free` rejects only the optional alpha-free plain pipeline, checking its fallback to the original plain shader |

## Audio

| Variable | Default | Effect |
| --- | --- | --- |
| `MHP3RD_NO_AUDIO` | off | Do not open a playback device; the game's audio timing is unchanged |
| `MHP3RD_AUDIO_DUMP` | unset | Write the mixed output to a 44100 Hz stereo WAV file |

## Input

| Variable | Default | Effect |
| --- | --- | --- |
| `MHP3RD_PAD_FACE` | positional | `xbox` puts confirm (○) on the south button (menu: Confirm Button) |
| `MHP3RD_PAD_DEADZONE` | `0.15` | Left-stick dead zone, as a fraction of travel (menu: Stick Dead Zone) |
| `MHP3RD_PAD_TRIGGER` | `0.25` | How far LT/RT travel before they press anything (menu: Trigger Point) |
| `MHP3RD_CHORD_WINDOW` | `50` | Milliseconds an input that begins a longer chord waits for the rest, 0 to 200; `0` or `off` acts at once (menu: Chord Window) |
| `MHP3RD_CONTROL_PRESET` | unset | The control preset for this run: `default`, `modern`, `left_handed`, `classic`, or the name of one of the player's (menu: Preset). `MHP3RD_PAD_TRIGGERS`, which chose a trigger profile, is retired: its profiles are presets now |
| `MHP3RD_ANALOG_CAMERA` | on | Proportional yaw and continuous tilt in the ordinary quest camera, the tilt limited to −60°…70° before collision correction. Stick deflection controls speed; release holds the angle. The physical D-pad and recentre return control to the game. Uses the camera update directly, without memory searches or renderer tracing. Off restores stock input and stops camera writes immediately (menu: Analog Camera) |
| `MHP3RD_LOCK_ON` | on | `0` makes the Lock on bind do nothing (menu: Lock-On) |
| `MHP3RD_CAMERA_SPEED` | `190` | Degrees a second at full deflection, 20 to 720 (menu: Camera Speed) |
| `MHP3RD_STOCK_STICK_PRESETS` | off | `1` lets the right stick's vertical push reach the game in the camera modes Analog Camera leaves to it, where it steps the camera's height preset, for comparisons |
| `MHP3RD_AIM_SPEED` | `90` | Degrees a second at full deflection while a bow or a bowgun aims, 10 to 360 (menu: Aim Speed) |
| `MHP3RD_MOUSE` | on | `0` leaves the pointer alone: no capture, no mouse camera and no mouse buttons (menu: Mouse) |
| `MHP3RD_MOUSE_SENSITIVITY` | `0.10` | Degrees of camera turn per count of mouse motion, 0.01 to 0.99 (menu: Mouse Sensitivity) |
| `MHP3RD_PAD_RSTICK_DPAD` | off | Press D-pad bits from the right stick instead of feeding the HD release's second stick; enabling both would turn the camera twice (menu: Camera Stick) |
| `MHP3RD_PAD_RSTICK_ZONE` | `0.5` | Right-stick threshold for that (menu: Camera Stick D-Pad Point) |
| `MHP3RD_OSK_TEXT` | `Hunter` | Fixed name given when the game asks for one, at once and without the on-screen keyboard unless `MHP3RD_OSK_MODE=keyboard` (menu: Hunter name) |
| `MHP3RD_OSK_MODE` | `keyboard` | `keyboard` opens the on-screen keyboard; `fixed` gives the fixed name at once (menu: When the Game Asks for a Name) |
| `MHP3RD_AUTO_CONFIRM` | off | Press ○ every N frames, to walk through menus unattended |
| `MHP3RD_FREE_CAMERA` | off | `1` turns the free camera on for the run: F6 or Back + R3 then detaches the view (menu: Free Camera) |
| `MHP3RD_FREE_CAMERA_SPEED` | `400` | The free camera's speed in game units a second, 10 to 20000 (menu: Free Camera Speed) |
| `MHP3RD_FREE_CAMERA_POSE` | none | `x,y,z,yaw,pitch`: where the free camera starts instead of the game camera's place, so two runs look from exactly the same spot. Yaw 0 looks along +z and grows towards +x; pitch is up, in degrees |

## Network

| Variable | Default | Effect |
| --- | --- | --- |
| `MHP3RD_ADHOC` | off | `1` turns ad hoc play on (menu: Ad Hoc Play) |
| `MHP3RD_ADHOC_SERVER` | none | PSP ad hoc server, `host` or `host:port` (menu: Server) |
| `MHP3RD_ADHOC_NICKNAME` | the hunter name | Name other players see (menu: Nickname) |
| `MHP3RD_ADHOC_MAC` | made up once | The address other players know you by, `xx:xx:xx:xx:xx:xx` |
| `MHP3RD_ADHOC_OVERLAY` | off | `1` shows the network overlay from the start |
| `MHP3RD_ADHOC_HOST_PORT` | `27312` | TCP port of the built-in server's matchmaking service; the relay uses the next one (`network.host_port`) |
