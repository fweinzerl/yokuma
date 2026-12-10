# Diagnostics

Variables for tracing, testing and measuring. None of them is needed to play.

## Diagnostics

| Variable | Effect |
| --- | --- |
| `MHP3RD_MENU_COMFORT=0` | Use compact menu geometry even with touch input, for comparison; touch navigation and button hints still follow the input device |
| `MHP3RD_MENU_INERTIA=0` | Stop touch-list scrolling when the finger is lifted; direct dragging and horizontal slider editing remain available |
| `MHP3RD_STRICT_HLE=1` | Do not bind logging stubs; stop at the first unimplemented import |
| `MHP3RD_TRACE_KERNEL=1`, `MHP3RD_TRACE_IO=1` | Trace thread and file activity |
| `MHP3RD_TRACE_DAMAGE=1` | Log local damage-hook enable/disable and the first 200 validated own-hit amounts; no raw memory snapshots |
| `MHP3RD_TRACE_GAME_AUDIO=1` | Log changes to the original BGM/SFX levels at frame boundaries |
| `MHP3RD_TRACE_LOAD=1` | Four `[loadtrace]` lines a second: real and emulated time, flips, disc and memory stick reads, the loudest audio sample, time spent holding the game to real time, and which guest threads had the CPU. What Fast loading was measured with |
| `MHP3RD_TRACE_SAVEDATA=1` | Log every field of each save-data request and each status poll |
| `MHP3RD_TRACE_SYNC=1` | Trace semaphores, event flags and mutexes; `MHP3RD_TRACE_SYNC_LIMIT` caps the lines (default 4000) |
| `MHP3RD_STARVATION_INTERVAL` | Dispatches between virtual-clock advances in code that never calls an import |
| `MHP3RD_TRACE_GE=1` | Log the first draws of the run with their state |
| `MHP3RD_TRACE_GE_HASH=1` | At every flip, `[ge-hash] <flip> <hash>`: a hash of every GE command executed so far, BASE and JUMP left out. Two runs of a scenario that draw the same, however their display lists are linked, print the same lines |
| `MHP3RD_CHECK_DIRECT_VERTICES=1` | Expand each transformed draw as well and compare it, vertex by vertex and byte for byte, with what its index list names; prints `[direct-check] N draws compared, M differed` every 300 frames. Slow |
| `MHP3RD_TRACE_STALLS=1` | Where the render thread waits, once a second and for every slow frame; `MHP3RD_TRACE_STALLS_MS` sets what is slow (default 40). See Where the render thread waits |
| `MHP3RD_TRACE_INTERPOLATION=1` | With a frame rate above 30, an `[interp]` line a second: the rate running and the one chosen, how many draws matched, the camera's largest turn and the eye's largest move, cuts by reason, presents, the time of a blended present and of recording its draw calls, the draw calls and GPU time of one in-between frame, the plain presents, skipped ones, the latest one, and the delay from a frame's moment to its present. A second line says why presents showed a frame as it is (`at the newest frame`: one per game frame at 60, 90 and 120, as it should be; `at the older`, `not blended (cut)`, `textures dropped`) and which were not made (`display busy`: no swapchain image within 3 ms; `over budget`: presents during the game's code had taken half a frame). It also says when the rate steps down or up, and why. `frames` adds a line per game frame, `presents` a line per present with its blend factor |
| `MHP3RD_PAD_AT_FLIP=1` | Read the pad at each flip, as before issue #8, instead of when the game reads it |
| `MHP3RD_PAD_FOLLOW=0` | The game keeps the first gamepad connected, instead of the one a button was last pressed on; other pads then drive only the menu |
| `SDL_GAMECONTROLLERCONFIG` | SDL's own: gamepad mappings, one per line, ahead of `gamecontrollerdb.txt` and SDL's built-in ones (see Controllers SDL does not know) |
| `MHP3RD_INTERPOLATION_NO_MOTION_GUARD=1` | Blend every matched pair however far it moves, and leave 3D draws without a partner where the older frame drew them, as before the guard. The `[interp] guards:` line counts what the guard does: pairs given up and how many had the same mesh drawn more than once, the largest own motion kept, draw calls moved with the camera only |
| `MHP3RD_INTERPOLATION_NO_NEAREST_INSTANCES=1` | Pair the instances of a mesh drawn more than once in drawing order, as before, instead of each with the nearest instance of the newer frame; the `[interp] guards:` line counts the instances given a nearer partner than drawing order's |
| `MHP3RD_INTERPOLATION_NO_FLIPBOOK_GUARD=1` | Blend texture offsets that jump up to half the texture, as before, instead of holding a flipbook's step; `[interp] guards:` counts the offsets held |
| `MHP3RD_CHECK_REPLAY=1` | Every 150 game frames, draw the older frame again from its recording without blending and compare it with its own picture pixel by pixel: `[interp] replay check … 0 of N pixels differ`. With `MHP3RD_SCREENSHOT_DIR` it also writes the older frame, the frame drawn again, the frame halfway to the newer one and the newer one as `replay_<frame>_*.bmp` |
| `MHP3RD_FRAME_RATE_CYCLE=30,60,90` | Switch the frame rate to the next one listed every `MHP3RD_FRAME_RATE_CYCLE_SECONDS` (default 10), to compare rates on one scene in one run |
| `MHP3RD_INTERPOLATION_EXTRA_MS=N` | Add N ms of busy CPU time to every blended present, to see the frame rate step down on a fast machine as it would on a slow one |
| `MHP3RD_TRACE_3D=1` | Per-frame counts of transformed draws, their targets and screen-space bounds |
| `MHP3RD_DEBUG_MENU=1` | Show the menu's **Debug** page, with cheats for testing (money, any item or equipment piece into the boxes, infinite health and stamina, a frozen quest clock, monsters at 1 health, and starting any village or Guild Hall quest straight from the village or the Hall). Release builds (`-DMHP3RD_RELEASE=ON`) do not contain it, and it writes nothing during ad hoc play. See [docs/DEBUG_MENU.md](../../docs/DEBUG_MENU.md) |
| `MHP3RD_DEBUG_COMMANDS=path` | With `MHP3RD_DEBUG_MENU=1`: a file read while the game runs; each line appended to it is a command run at the next flip (memory search and dumps, `give`, `money`, `giveequip`, `quest`, `quest start` and more), answered with `[debug]` lines. The commands are listed in [docs/DEBUG_MENU.md](../../docs/DEBUG_MENU.md) |
| `MHP3RD_FIND_CAMERA=1` | Hunt guest memory for the words the camera is kept in, by what they do: one hunt against the yaw the view matrix reports and one against its pitch, trying every word as a float, a 32-bit and a 16-bit number, and as an angle, a rate, or a rate read a frame early. `MHP3RD_FIND_CAMERA_OUT` names a file the surviving list is written to |
| `MHP3RD_FIND_STEP=N` | Keep the 16-bit fields that move by exactly N between turning frames. The camera's own yaw moves by 1150, which is 1150/65536 of a turn |
| `MHP3RD_FIND_FLOAT=V`, `MHP3RD_FIND_INT32=N` | List every place in guest memory holding that value. `MHP3RD_FIND_INT16_WIDE=1` searches 16-bit fields instead of 32-bit |
| `MHP3RD_POKE_FOUND=V`, `MHP3RD_POKE_INT32=N` | Write a different value into what those found, once a frame. With more than one match, `MHP3RD_POKE_WHICH` must name an index or say `all`, since writing every place that held a number also writes whatever else held it |
| `MHP3RD_POKE_FLOAT=0xADDRESS:V[,...]` | Write floats into guest memory once a frame, to turn a guess about a constant into a measurement |
| `MHP3RD_TRACE_CAMERA_STATE=path.csv` | Trace ordinary camera updates: frame, guest camera address, enabled state, stick axes, yaw target/current, stock eye offset and target height, owned pitch, recentre/D-pad flags, adjusted offset and previous observed pitch. Does not enable memory searches or renderer tracing |
| `MHP3RD_TRACE_CAMERA_MODES=path.csv` | Every call of the camera's rotation helper from the camera update, and one line per game flip, with the camera mode, the aim the weapon reports, the stick, the yaw fields and the whole camera structure in hex. For finding what a camera mode keeps where before it has a driver. Needs Analog camera turned on once in the session, which installs the hook the trace runs in |
| `MHP3RD_TRACE_AIM=path.csv` | While a bow or a bowgun aims or a bowgun's scope is up: one line per camera update with the scope flag, the stick's and the mouse's degrees, the mouse degrees carried, the game's own step (yaw:pitch), the step taken off in advance and the step the driver made; and one line per frame the mouse shows the game a direction. For telling the game's steps from the driver's |
| `MHP3RD_TRACE_LOCK_ON=1` | One `[lockon] update` line per camera update while lock-on holds a monster: the monster's position, the camera's look-at point, its yaw before and after and the yaw wanted, the pitch before and after, and the hand-turn built up. Locking, moving to another monster and letting go are logged whether or not it is set |
| `MHP3RD_TRACE_VIEWS=N` | Every N game frames, one line per distinct view and projection the frame's transformed draws used: how many draws and vertices, the eye position, yaw and pitch, the matrices, the render targets, and where in the game's camera object the view matrix lies (`in-camera +0xf50 +0xf90`). While the free camera flies, how many draws it gave its view and how many it left. How the free camera was traced |
| `MHP3RD_TRACE_CAMERA=1` | One line per frame for the camera the game itself set: the second stick's offset from centre, the yaw and pitch read out of the frame's busiest view matrix, the turn since the previous frame, and the camera's world position. Reads the game's own camera, so it tells a stepped turn from a continuous one |
| `MHP3RD_TRACE_WHITE_TEXTURES=1` | Each texture the decoder cannot decode, once, with its address, size, format, swizzle and palette: those draws are made with a white texture instead, so this is the first thing to check when something draws white |
| `MHP3RD_TRACE_FB_TEXTURES=1` | Each distinct texture that lies in a framebuffer the renderer drew (with both layouts), each large texture, `sceDmacMemcpy` copies into or out of VRAM, GE block transfers, new render targets, and the GE commands the renderer ignores. Add `PSPRECOMP_TRACE_VRAM_READS=1` to log game code reading VRAM with the CPU, per 64 KiB block and at most once a second |
| `MHP3RD_TRACE_SPRITES=N` | Every through-mode draw of presented frame N: sprites one by one, other primitives by their bounds, with positions, depth, texture coordinates and texture state, the address of the draw's PRIM command (`at=`), where the list's innermost CALL returns (`ret=`) and where its vertices are. `N/K` traces frame N and every Kth frame after it |
| `MHP3RD_NO_FOCUS=1` | Open the window without taking the keyboard focus and minimised, for runs with the renderer beside other work |
| `MHP3RD_TRACE_GLYPHS=N/K` | The native text in presented frame N and every Kth after it (`N` alone: frame N only): one `[text-line]` JSON line per line with the metric (cell and drawn start, width and baseline, `ok`, the `violations`) |
| `MHP3RD_TRACE_HUD=N/K` | From game frame N, every Kth frame: each 2D packet the game files into its display list (address, length, bucket), whether it is HUD, and the guest call stack it was filed from (`return address@function start`). The list built in one frame is drawn in the next, so pair it with `MHP3RD_TRACE_SPRITES=N+1/K` |
| `MHP3RD_TRACE_MATERIAL=1` | Every distinct value the game writes to the GE material registers |
| `MHP3RD_TRACE_LIGHTING=1` | Every distinct value the game writes to the GE light and fog registers, and one line per distinct register state a lit draw is made with |
| `MHP3RD_TRACE_TEXTURE_PACK=1` | Each texture's texture pack key and what the pack does with it (its image, kept as it is, or not listed), each image decoded and uploaded, and once a second the draws that used a replacement and the images and megabytes on the GPU |
| `MHP3RD_SAMPLED_TEXTURE_KEYS=1` | Recognise changed textures of up to 64 KiB by one word in every 256 bytes, as for larger ones, instead of by all of their contents. |
| `MHP3RD_NO_CULL=1`, `MHP3RD_NO_DEPTH=1` | Disable face culling or the depth test, to bisect missing geometry |
| `MHP3RD_TRACE_AUDIO=1` | One line per second of output: frames, peak, RMS, silence and drops |
| `MHP3RD_TRACE_ATRAC=1` | Every `sceAtrac3plus` call with its arguments, result and decode position |
| `MHP3RD_TRACE_UI=1` | Each sharper copy of a 2D texture as it is made: its address, sizes and milliseconds |
| `MHP3RD_TRACE_MPEG=1` | Every `sceMpeg` and `sceJpegCsc` call, and each call the ring buffer makes to the game's read callback |
| `MHP3RD_TRACE_PAD=1` | Log the pad state whenever it changes (`[pad]`), and each chord pressed, waiting, tapped and let go, with when its last input went down (`[chord] <ms> pad pressed Pad LB + Pad West (last input down 0 ms before)`) |
| `MHP3RD_TRACE_PAD_READS=1` | Log every read the game makes of the pad, with the emulated time and the buttons (`[pad-read]`); the game reads it once a frame |
| `MHP3RD_TRACE_OSK=1` | Every keyboard utility call with the status it returns, and the words of the parameter block, its first field and the strings they point to |
| `MHP3RD_TRACE_ADHOC=1` | Every ad hoc, network dialog and wireless call with its arguments and result, and every packet header sent to or received from the ad hoc server (menu: Network, *Log Every Call and Packet*) |
| `MHP3RD_INPUT_SCRIPT` | Scripted keys, mouse motion and buttons, virtual-gamepad buttons and axes, dropped files and window captures, for testing the menu, the setup, the on-screen keyboard and the game's controls without a person at the controls; the syntax is in `host/ui/input_script.hpp`. Its virtual gamepad also becomes the game's pad, in place of a real one that is connected; its keys reach the game through the bindings as well as the interface; with mouse steps the pointer counts as captured without taking the real one; its finger steps are a virtual touch screen, and `drag` moves the interface's pointer as a touch does; `joy` steps attach test joysticks SDL has no mapping for, like a controller it does not know (12 buttons, 4 axes and a hat), and press their buttons, hat and axes. Example: `300:key Escape;330:shot menu;360:pad leftstick+rightstick;400:key W 30;430:mouse 50 0` |
| `MHP3RD_CAPTURE_PRESENTS=N` | Each window capture (`shot NAME` in the input script) goes on for N presents in a row, written as `NAME.bmp`, `NAME_1.bmp` and so on: with a frame rate above 30 it shows the frames in between the game's as well, which one capture per game frame never does. With `MHP3RD_TRACE_INTERPOLATION=presents`, the `[render] window` line of each capture comes just before the `[interp] present` line that says whether it was blended. Each capture waits for its frame, so the run is slower while it lasts |
| `MHP3RD_INPUT_LIVE` | A file read while the game runs; each complete line appended to it is an input-script step timed from when it is read, to drive two instances side by side. Both LF and Windows CRLF line endings work; an incomplete final line waits for its newline |
| `MHP3RD_DUMP_OVERLAYS` | Directory to dump an overlay that has no library into |
| `PSPRECOMP_NO_INTERPRETER=1` | Stop at uncompiled code instead of interpreting it |
| `PSPRECOMP_HLE_HISTOGRAM=1` | Print import call counts on exit |

## Scenarios

A scenario is a save, the controller reads and the camera per flip. `make record SCENARIO=dir` plays with a window and records until it is closed; `make replay SCENARIO=dir` replays it headless in emulated time and fails if it hangs or installs other overlays than recorded. The directory's parent holds the `settings.ini` the runs use. Scenarios contain saves and stay outside the repository.

| Variable | Effect |
| --- | --- |
| `MHP3RD_PAD_RECORD=file`, `MHP3RD_PAD_REPLAY=file` | Record every controller read, or feed them back by read number and stop after the last; `MHP3RD_PAD_REPLAY_READS=N` stops after N, `MHP3RD_PAD_REPLAY_DUMP=file` writes guest memory from `0x08000000` into the file when it stops |
| `MHP3RD_CAMERA_RECORD=file`, `MHP3RD_CAMERA_REPLAY=file` | Record the camera input per flip, or replay it; live camera input is ignored while replaying |
| `MHP3RD_INSTANT_CPU=1` | Guest code costs no emulated time; the clock moves only while the game waits, so frame counts do not depend on which code runs |
| `MHP3RD_RTC_US=N` | Start the guest's wall clock at N microseconds since 1970 |
| `MHP3RD_RECORD_CUT=file`, `MHP3RD_RECORD_DIR=dir` | Record every crossing of a cut's interface (`profiles/mhp3rd/cuts/`) into `dir/events.jsonl` and the audio output into `dir/audio.pcm`; the format is described at the top of `host/record/cut_recorder.cpp`. Needs `PSPRECOMP_NO_CHAIN=1`. Calls within one generated unit bypass dispatch, so an entry called from there shows up only as a `stray`, and the recording fails at its end: the cut description misses that entry. Accesses to the cut's data from outside it are caught by closing its pages (x86-64 Linux), which makes the run about three times slower. The cut's own accesses outside its data and stack frames come from its code recompiled for recording: build it with `make trace CUT=name` |
| `MHP3RD_TRACE_FUNCS=file` | Write at exit, per dispatched guest pc, its count and the first and last flip it ran in: `{"0x08800000": [count, first, last]}`. Return addresses are dispatched too, so map pcs to functions. Needs `PSPRECOMP_NO_CHAIN=1`; calls within one generated unit bypass dispatch. Two scenarios that differ in one action, compared, give the code of that action |
| `MHP3RD_TRACE_SEAM=1` | Print every entry into native code and every use of the seam: calls into the original code, memory reads and writes |

## Performance statistics

| Field | Meaning |
| --- | --- |
| `fps` | Frames presented per second of real time |
| `game` | Frames the game flips per second of *emulated* time: its own frame rate, 30 when it keeps up with its target |
| `speed` | Emulated time per real time: 100% when the game runs at PSP speed. The kernel holds its clock to real time, so it stays at 100% unless frames take longer than the game's frame time; below 100% the game runs slow |
| `frame avg`, `max` | Real time between presents over the last second |
| `guest` | The rest of the frame: recompiled code, HLE, the kernel, input and audio |
| `render` | CPU time turning display lists into Vulkan commands and recording the present, without the GPU waits inside it. The kernel's hold to real time happens outside it and does not reduce it |
| `wait` | Time blocked on the GPU: the frame fence, swapchain acquire, queue submit and present, the queue idle waits of texture uploads and evictions, and framebuffer read-backs for GE block transfers. With FIFO presentation, pacing to the display shows up here, and so does the time the kernel waits to hold the game to real time |
| `lists` | Display lists enqueued per second of real time |
| `draws` | Draws the GE made per frame / draw calls the renderer recorded for them; the second is smaller when consecutive draws with the same state are merged |
| `FIFO 1440x816 90Hz` | Present mode, swapchain size and the display's refresh rate as SDL reports it |
| `gpu`, `max` | GPU time per frame, averaged over the second, and the longest: from the first command of the frame to its last draw, measured with Vulkan timestamp queries and read back after the frame's fence, so it lags the frame by one. The copy to the window is not included. `gpu n/a` when the graphics queue has no timestamps (`timestampValidBits` 0) or `MHP3RD_NO_GPU_TIMESTAMPS` is set; the log says which at start-up |
| `overlay` | CPU time spent drawing the overlay, when it is shown |
| `interpolation` | The frame rate presented, when it is above 30; `interpolation 60 of 90` when it stepped down from the one chosen |
| `space` | The most of the vertex and index buffers one frame took in the second, in MiB, against 32 and 4 MiB a frame. What does not fit is not drawn (the interface goes first, as it is drawn last), and the log then says `[render] a frame ran out of vertex space` |
| `passes`, `cleared`, `copies` | Render passes a frame begins, presents between flips included; of those, the ones begun without loading what their first draw, a clear, overwrites; and full-size copies or blits of a render target (for sampling it as a texture, for frame interpolation's pictures, for the write-back to guest memory, to the window). On a phone's tiled GPU each pass reads and writes its target, and each copy moves a whole one |

## Where the render thread waits

| Kind | Where |
| --- | --- |
| `fence` | A frame's fence: before a frame slot is recorded again (the frame two back, with two frames in flight), and before the previous frame's picture is written back to guest memory at the next flip. The GPU is still busy with that frame |
| `acquire` | `vkAcquireNextImageKHR` |
| `submit` | The frame's `vkQueueSubmit`; MoltenVK waits for the next drawable here |
| `present` | `vkQueuePresentKHR` |
| `upload` | A texture upload that waits for the queue to go idle, and so for the frames before it: with `MHP3RD_SYNC_UPLOADS`, or one made outside a frame |
| `evict` | The queue idle wait before a cached texture is destroyed to make room, with `MHP3RD_SYNC_UPLOADS` |
| `readback` | A framebuffer read back for a GE block transfer (submits the frame so far and waits for it) |
| `idle` | Other device idle waits, such as a movie frame changing size |
| `pacing` | The kernel holding the game to real time (not a GPU wait, but part of `wait`) |
| `copy` | CPU time copying the written-back frame out of mapped memory, which may be uncached (part of `render`) |
| `decode` | Waiting at the frame's submit for textures decoded in the background |
| `pipeline` | CPU time creating graphics pipelines the frame needed (part of `render`). A burst of them, as in a new area, is also reported once it settles: `[render] 4 new pipelines in 12.3 ms, 57 so far; pipeline cache saved` |
| `store` | CPU time converting that frame into guest memory, `store_frame` (part of `render`) |
