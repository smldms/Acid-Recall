# Stage controls and reproducible offline rehearsal

## Playing the pads

In Performance, open **Q 1/16** to select OFF, 1/16 (default), 1/8, 1/4 or BAR. Mouse, touch and MIDI launches share the audio clock. Amber QUEUED changes to green on the first sample of the selected grid, with the display following on its next redraw. OFF and a stopped transport respond immediately. SILENCE always follows the independent safety hold.

- In HOLD, press ahead of the beat. A tap released before launch plays for one division, capped at one beat. Release an already sounding pad to start its fade immediately.
- In LATCH, tap again to cancel a queued launch or release an active pad.
- CLEAR FX cancels pending hits and releases the pads. Changing the grid, switching HOLD/LATCH or leaving Performance also clears them. Existing delay and room tails decay. Permanent inserts and macro values stay in place.
- The four Rolls, Reverse, Brake and Freeze share one tape head. A new tape gesture replaces its predecessor. The sequencer keeps playing underneath. Brake winds down over two beats and returns automatically. A short history uses the available audio.

Try holding **GATE 332** for two bars. It accents steps 1, 4 and 7 of each eight-step group above the bass band. Tap **DUB ECHO** on the last closed hat. The filtered 3/16 repeat crosses the stereo field and dips around the kick. **GHOST 5** adds an independent 5/16 answer. Release the two sends separately to hear the rhythm shift. **IRON HALL** adds damped, short reflections. **METAL** feeds two inharmonic resonances. **FURNACE** saturates the mid and high bands while preserving the low end.

The macro still controls Crush. Existing MIDI pad slots 8, 12, 13 and 15 now play Gate 332, Iron Hall, Ghost 5 and Furnace respectively (counting from 1). The bus follows sample previews. Live gestures and grid selection stay outside project files and offline song exports.

Right-click a pad for MIDI Learn. SILENCE has a separate session-only opt-in in its context menu. It requires a press and release for learning and a fresh deliberate hold to actuate. It never uses LATCH or regular assignment slots. Hold for 600 ms to lower gain in 10 ms. Releasing restores the current output over 40 ms. Changing views, focus loss, touch cancellation, loss of a MIDI input or CLEAR FX cancels the gesture. An interrupted UI heartbeat releases the mute independently in the audio path. As a secondary safeguard against a lost release, the full press times out at four seconds. Lift and press again to rearm. Test this at low listening level before a show.

## Rehearsal

Use a release build on a quiet machine. The three arguments are seconds of musical time, output sample rate and stereo device frames per callback. The renderer runs without waiting for a sound card. It exercises the native player and the same output conversion used by the device stream.

```sh
cargo run --locked --release -p orb-player --example stage_soak -- 7200 48000 256
cargo run --locked --release -p orb-player --example stage_soak -- 110 48000 256 ACID-RECALL-Stage-65.wav
cargo test --locked -p orb-player --test reserved --test no_alloc
```

For short comparisons, use 110 seconds at 44100 or 48000 with buffers of 128, 256 or 512. The optional fourth argument records up to the first 65 measures as a new stereo 16-bit WAV. The example uses more conservative levels for unattended runs (master 79, channels 51/48/50/73). The recorded version uses the reference master 100 with channels 70/67/74/94. The recording ends with an 8 ms fade, performed outside the driver routine. It never replaces an existing file.

Both TB lines, both synth layers, a short sample, a convolution return and TR patterns run at 150 BPM. Every bar, the rehearsal queues an audio transaction one beat in advance. The program sends the target parameters directly. The separate UI, MIDI and gesture tests cover the controls used to create those changes.

| Measures | Programmed gesture |
|---|---|
| 1–16 | Two TB patterns, Cold Steel, Concrete and a 909 with the synced Bunker return |
| 17–32 | Mute 808, switch the second synth to Furnace and change the drum figure |
| 33–48 | Restore 808 and sweep timbre, space, cutoff and rumble drive in steps |
| 49–56 | Alternate Roll divisions with Dub Echo |
| 57–64 | Mute 909 and briefly combine time and color effects |
| 65 | Restore the first scene including the 909 |

The long rehearsal repeats this 64-bar cycle. The command reports output peak, RMS, full-scale and non-finite sample counts, longest quiet span, eight activity peaks, sequencer timing error, missed 909 mute transitions, engine faults and resampler errors. Tick error is computed against actual internal 44.1 kHz frames. The exported counter is integer-valued, so a discrepancy below one tick is expected.

Peak and p99 upper bin are percentages of each callback's duration allowance. At 48 kHz and 256 frames, 100% corresponds to 5.33 ms. The histogram resolution is five percentage points. A reported 70% upper bin is at the proposed budget boundary. Scheduling interruptions count toward elapsed time. Inspect every over-budget count, peak and dropout on the real device before considering performance verified. A completed offline run cannot certify actual hardware deadlines, DX12, acoustic quality or external MIDI synchronization.

## On-device check

Use copies of existing projects. Record build SHA, Windows version, GPU, CPU, audio driver, effective sample rate, buffer size, display and controller. Rehearse on the portable machine for two hours with MIDI Clock both ways. Change view under held notes, check the 65th downbeat and test lost releases and unplug events. Keep the stable installation and original sessions separate. Stop release qualification on transport loss, data loss, unintended silence, device errors, persistent drift or crashes.
