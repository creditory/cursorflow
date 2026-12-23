# CursorFlow 0.1.0 measurements

## Can 125 Hz input look smooth at 240 Hz?

For a uniform 500 px/s glide, yes in simulated coordinates. A constant eight-millisecond buffer produces a new point every frame. The cursor follows the measured path four pixels behind current ground truth while moving, then reaches the exact endpoint. Real input timing, pixel coverage and composition can change the visible result.

| Algorithm | Still frames | Step CV | Mean trajectory age | Mean current error | Stop overshoot |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 47.91% | 0.959 | 3.921 ms | 1.960 px | 0 px |
| Precision | 0% | 0.00000018 | 8.000 ms | 4.000 px | 0 px |
| Predictive | 0% | 0.538 | 0.961 ms | 0.480 px | 2 px |

The first four measurements use the constant trace. The last column uses the separate sudden stop at five seconds. Precision's final stop error was 0 px for all 32 rate pairs. The 4 px end error in the constant trace is expected because motion continues through the last frame. The buffer's 8 ms age includes the time already spent waiting for mouse reports. Compared with Baseline, average additional trajectory age here is about 4.08 ms.

The optimized matrix run averaged 0.186 µs of engine work per frame for this rate pair and constant trace. Criterion measured 217–230 ns for a report and all three evaluations with a full active interval window (15 samples, 1 s warm-up, 2 s measurement). These timings exclude rendering, logging and CSV I/O. They vary with hardware and system load.

## Methods

Each of nine traces runs from 0 to 10 seconds inclusive, with independent input clocks of 125, 250, 500 and 1,000 Hz and frame clocks of 60, 120, 144, 165, 180, 240, 360 and 480 Hz. At each frame the engine consumes only reports due by that instant. Input positions are sampled from continuous ground truth without integer rounding. Rates start in phase. Trajectories comprise three constant speeds, a circle, a cosine velocity ramp, a sudden stop, triangular reversals, 1–5 px pulses and a deterministic irregular sequence with a missing report every cycle.

- The scored interval excludes the first 250 ms and the stationary tail of the stop trace. The fine trace includes intentional pauses. CV on changing-speed trajectories also reflects genuine speed changes.
- Stationary means less than 1e-9 px displacement. Step CV is population standard deviation of Euclidean frame displacements divided by their mean. A path with no movement returns zero CV.
- Delay is frame timestamp minus trajectory timestamp. Position error uses current ground truth, without time alignment. Only the stop trace scores peak overshoot. Its scoring continues through the stationary tail. CSV rows include evaluation time, truth, output, displacement, error, delay and scoring flag.
- The live view measures active intervals up to 32 ms and estimates polling frequency from their mean. It excludes button-only events. A motionless device has no reliable polling estimate. The delay field resets to zero at rest. Edge clamping, dwell time, device resolution, focus transitions and hand speed can affect live statistics.
- Reproduce the tables from the 500 and stop rows in summary.csv. The engine_us value covers the whole engine and is repeated across its three mode rows. Timestamp quantization and floating-point arithmetic account for residual CV on ideal interpolation.

## External reference

[Cursor Smoother's testing notes](https://github.com/7amoody1985/cursor-smoother) describe sampling a real whole-pixel Windows cursor at each refresh and synchronizing its placement near vblank. CursorFlow instead evaluates floating-point positions in an isolated GPU window. Synthetic CSV measurements exclude OS cursor movement, whole-pixel rounding, the compositor and physical scanout. Running an external pointer-driving benchmark would conflict with the lab's no-injection scope.

At 180 Hz and 500 px/s the reference reports a synchronized step unevenness around 0.15 with zero still frames. At 125 Hz input and that display rate CursorFlow's simulated Precision trace has zero still frames and CV about 0.00000012. The different measurement surfaces preclude a performance ranking. A fair follow-up would measure both outputs at the same physical refresh instants, with matching pixel quantization and an external latency camera.

## Foreground test

Windows 11 x64, AMD Ryzen 7 8845HS, NVIDIA GeForce RTX 4060 Laptop GPU, 240.002 Hz configured display, stable Rust 1.100.1 GNU x64 release build. Hardware identification came from the host and DXGI. The connected Raw Input identifiers did not confirm an MX Master 4. No specific mouse model or continuous physical movement is assumed.

A development run after adding QPC pacing submitted 14,399 frames against 14,401 expected in 60.002 s (99.99%, two net misses). The counter compares submitted intervals to the rounded target. DXGI presentation and refresh counters are sampled separately. Neither metric proves that every submitted image reached the monitor. A later run with VSync toggled was excluded. The packaged cadence command locks VSync temporarily.


The final build submitted 5,211 frames in 21.709 s before focus loss. This partial run cannot certify the full 60 s criterion for the final binary. One representative one-second window reported 240.0 FPS, 4.07 / 4.58 / 4.74 ms P50 / P95 / P99, 0.3% CPU, 59 MiB working set and 2.8% GPU. Logs accompany the archive with input identifiers removed.
