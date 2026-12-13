# ACID RECALL 1.0 — Windows VST3 alpha

Dedicated branch: `feat/windows-vst3`, based on the exact `acid-recall-v1.0.0`
release (`5b8d4c19f31e16c8376b72d8de8acee5a538603e`). Alpha 8 includes live MIDI input
extensions to the engine on this branch. This is not yet feature parity with the
standalone application and not a production release.

## Alpha 8 changes

- Both TBs now initialize from the engine's factory settings. Cutoff, resonance,
  envelope, decay and accent change from 75/75/70/65/70 to 20/90/20/100/64.
  Tune stays at 64 and the oscillator starts on saw. Saved parameter values
  still take precedence. In HOST MIDI, **TB INIT** restores only the selected
  synth's seven sound controls, leaving effects, patterns and mixer intact.
- For a dry A/B test, use a fresh standalone song and TB INIT in the plug-in.
  Match levels, disable effects, use MIDI 36 at velocity 80 with no overlap,
  and hold for half a sixteenth note. The internal sequencer normally gates
  halfway through a step. Random MIDI still uses three quarters for ordinary
  notes. Overlapping pitches and accented notes also affect articulation.
- The four Studio spaces are available in both views. The plug-in prepares
  all four responses per instance at initialization and reuses them through
  Studio's 100 ms crossfade. Fast changes converge on the latest selection.
  Test all four with one repeating pattern, automate changes, save and reopen
  the project, then check a second instance with a different space.
- Alpha 7 drag and preview were confirmed in Ableton Live by the user. Both
  paths are unchanged. Alpha 8 still needs a listening test in a host.

## Install and play

Download the Windows VST3 workflow artifact. Copy the entire **ACID RECALL.vst3**
directory into `C:\Program Files\Common Files\VST3` (or your DAW's custom VST3
folder), then rescan plugins. Load ACID RECALL on a stereo instrument track.
Close your DAW before replacing an older bundle. For an alpha-1 project using internal
patterns, select **INTERNAL RACK** after upgrading; MIDI no longer selects patterns.

**HOST MIDI** is the default mode. Create one MIDI track and one plugin instance
per machine. On each instance choose **TB-303 A**, **TB-303 B**, **TR-808** or
**TR-909** with the selector at the top. Only that machine is audible in MIDI mode.
Draw notes in a host
MIDI clip, or arm/monitor the track to play a keyboard. Live playback also works
with the transport stopped. Incoming MIDI channels all address the selected
machine; no channel-routing setup is needed.
The selected instrument fills a dedicated view with larger sound controls, its mixer
and sends, and the shared effects. Other machines and their unused internal sequencers
are hidden. The view scales to the plug-in window. **INTERNAL RACK** restores all four
machines and their pattern editors; switching views preserves their settings.

### Controller assignments and automation

The **MIDI / AUTOMATION HELP** button explains the host mapping workflow. Parameter
names include their machine (for example **TB A Cutoff** or **909 Kick decay**).
All existing parameter IDs remain stable, so saved automation and assignments retain
their original target. Selecting another machine does not redirect an existing mapping.
Keep a separate instance per MIDI track.

In Ableton Live, enable **Configure** on the plug-in device and move the desired knobs
in the plug-in window. Then leave Configure, enter **MIDI Map** (Ctrl+M on Windows),
select an exposed parameter and move a hardware control. Enable **Remote** for that
controller's input in Live's MIDI settings. Save an Instrument Rack to retain the
instrument and its parameter configuration/macros.
Other hosts provide their own automation and MIDI assignment controls.
See [Ableton's plug-in manual](https://www.ableton.com/en/manual/using-plug-ins/).

TB notes are chromatic, with last-note priority. Overlapping notes slide without
retriggering the envelope; releasing the newest note returns to the previous
held note. Velocity 102-127 adds accent. Note-off, velocity-zero note-on, host
stop, reset, target changes and **PANIC** release held notes. MIDI CC 120/123
also clear voices. Pitch bend and sustain pedal are not implemented.

Drum mapping (octave names vary by host; MIDI numbers are authoritative):

| Voice | Note | TR-808 | TR-909 |
| --- | --- | --- | --- |
| Kick | C1 / 36 | BD | BD |
| Rim | C#1 / 37 | Rim/clave | Rim |
| Snare | D1 / 38 | SD | SD |
| Clap | D#1 / 39 | Clap/maraca | Clap |
| Low tom | F1 / 41 | Tom/conga | Tom |
| Closed hat | F#1 / 42 | CH | CH |
| Mid tom | A1 / 45 | Tom/conga | Tom |
| Open hat | A#1 / 46 | OH | OH |
| High tom | C2 / 48 | Tom/conga | Tom |
| Cymbal | C#2 / 49 | Cymbal | Crash |
| Ride | D#2 / 51 | - | Ride |
| Cowbell | G#2 / 56 | Cowbell | - |

Velocity controls hit level and high velocity engages the machine's accent amount.
Drum note-offs do not truncate one-shot sounds. Draw repeated notes in your DAW for
rolls/flams. Use your DAW's automation/MIDI mapping for the exposed sound parameters.

**INTERNAL RACK** plays all four machines' internal patterns, mixed to stereo.
Use the bank A-D and pattern 1-8 buttons; **RND** creates a pattern, **CLEAR**
empties it, **COPY/PASTE** copies compatible patterns. Click a TB step for its gate,
right-click for pitch/accent/slide/octaves. Select a drum voice, then edit its
16 pads; right-click a 909 pad for accent/flam. **HOST SYNC** follows the host's
tempo/transport. With sync off, **PLAY** and **TEMPO** control internal playback.
Pattern changes retain the engine's bar-boundary behavior. No audio device or
physical MIDI port is opened by the plugin.

## Random MIDI generator (alpha 7)

In the dedicated HOST MIDI view, open **RANDOM MIDI**. Choose 1-64 sixteenth-note
steps (quick choices: 8/16/32/64), then **RANDOM / GENERATE**. TB controls include
root, scale, density, accents, slides and variation. TR patterns reuse the Studio's
Techno/IDM/Break rhythm generator, with the correct 808/909 MIDI note mapping.

Click **PREVIEW** to audition through the selected instrument and effects at host tempo,
including with transport stopped. **STOP** releases voices; **Loop** enables repeat.
Incoming host notes take priority and cancel preview. **DRAG MIDI** transfers the phrase
directly onto a MIDI track. **EXPORT MIDI** saves to an editable destination path.
**OPEN MIDI FILE IN EXPLORER** remains the fallback. This imports editable notes, durations and
velocities. It does not write into the currently open clip automatically.
Notes use 960 PPQ and follow the host tempo; the file contains no tempo override.
The exact selected length is stored even when the phrase ends in rests. Some
hosts round the visible clip boundary to a bar; adjust the clip loop if needed.
TB slides use overlapping different-pitch notes and accents use velocity >=102.
No note extends beyond the export boundary; wraparound slides are not exported.

Changing generator controls prepares the next generation; the existing phrase
changes only when **RANDOM / GENERATE** is pressed again. Each machine retains
its own last phrase while the editor is open. The generator does not alter
the instrument's sound or internal patterns. Save the dropped clip in your DAW
project; generator settings/previews are not persisted in plug-in presets.

Alpha 7 replaces the former Shell drag path with explicit OLE data/source objects.
It is a validation candidate: the original exact crash cause and successful real-DAW
gestures remain unconfirmed. See [changelog, investigation and manual test protocol](vst3-alpha7-validation.md).
Files stay under the Windows temporary directory's ACID-RECALL-MIDI folder after closing
the editor, for asynchronous imports. Unused files older than seven days are cleaned on
generation; live clips and retained transfer objects hold protective read leases.
Save imported MIDI in your project or export to a permanent destination.

## Effects

- **REVERB** uses the standalone Studio's stereo convolution engine. Choose
  **Tight room**, **Concrete chamber** (default), **Warehouse** or **Diffuse plate**
  with the automatable **Reverb space** selector. Duration is fixed at 1.8 seconds
  for all four. Turn up each machine's **REVERB** send and the
  global **RETURN**. Pre-delay, low cut, high cut and stereo width are automatable.
  This is ACID RECALL's Studio addition, not an original ReBirth effect.
- **PCF**: the native ReBirth pattern-controlled filter. A machine's **PCF** button
  routes it through the filter (one machine at a time, as in the original).
  Controls: frequency, resonance, envelope amount, 55 patterns (0-54), decay and
  low-pass/band-pass mode. Its rhythm follows the host even in external MIDI mode.
- **DISTORTION**: enable **DIST** on each desired machine; use the global amount
  and shape knobs. Shape zero is the native hard-clip mode. The global button
  bypasses the distortion without losing the machine routing or knob values.
- All routing and controls are recalled in host projects. New reverb sends default
  to zero and PCF routing to off, preserving existing projects' dry sound.
- Reset, seek and panic clear the reverb tail without realtime allocation.
  Ordinary note release lets the reverb decay.

## Implemented

- Original 1.0 TB-303 A/B, TR-808 and TR-909 engine and embedded drum samples.
- 32 editable patterns per machine, 1–16 steps, TB note/gate/slide/accent/octaves,
  drum hits and accents, sound controls, mute/level/pan/delay send/distortion.
- Delay, distortion amount, shuffle, smoothed output gain.
- Graphite four-machine rack with rotary knobs, per-voice drum controls and
  tom/conga, rim/clave and clap/maraca switches. Separate 909 closed-hat level.
- Pitched TB MIDI and velocity-sensitive drum MIDI, per-instance target selection.
- DAW parameter automation, parameter/pattern/input-mode recall in DAW projects.
- Host tempo, start/stop, position jumps and loop returns; internal play option.
- Stereo output at 44.1 kHz directly; prepared 32-tap, 1024-phase windowed-sinc
  conversion at higher host rates up to 384 kHz. Conversion latency is reported
  to the host. Rates below 44.1 kHz are deliberately rejected.
- Independent engine and delay state per instance, fixed audio buffers, no audio
  device startup or file access in the processing callback.

## Alpha limits

The editor adapts the standalone Graphite rack layout and rotary controls to host
parameters. It does not yet embed every standalone Studio panel.
The custom editor requires a working modern OpenGL driver. The Windows CI runner
uses Mesa software OpenGL alongside pluginval to exercise the editor; Mesa is not
included in the plugin bundle. Systems limited to Microsoft's basic OpenGL driver
cannot open this editor; update the GPU driver before using the custom interface.
Standalone `.recall`/RBS import/export, sampler/time warp, external IR loading, extended
drum patterns, advanced generators, internal MIDI Learn, song arrangement, separate
audio outputs and compressor editing are not exposed in this alpha.
Save/reopen using the DAW project or plugin presets instead.

The legacy engine computes 64-sample blocks at 44.1 kHz. MIDI/parameter edits
take effect at the next engine block (up to 1.45 ms); do not assume sample-accurate
automation. Seeking starts the current pattern at the corresponding musical
position with cleared effect history, not with a reconstructed tail from earlier
playback. Pattern timing is sixteenths; meter changes do not change pattern length.
Patterns and lengths are stored as hidden parameters for project recall. Edit
them in the plugin editor; automate the pattern selector and sound controls in
the DAW. This keeps packed step data out of automation menus.

## Build and validation

Install the pinned Rust toolchain and Windows MSVC C++ build tools. From the repo:

```powershell
cargo test --manifest-path plugins/windows-vst3/Cargo.toml --release --locked
cargo clippy --manifest-path plugins/windows-vst3/Cargo.toml --all-targets --locked -- -D warnings
./scripts/package-vst3.ps1
```

The plugin is a separate Cargo workspace so its GUI/framework dependency graph
does not alter the standalone lockfile. NIH-plug is pinned to a commit and the
plugin's own Cargo.lock pins the resolved dependencies. The Windows
VST3 workflow builds, tests and runs pluginval, then retains the bundle and resolved
Cargo.lock as an artifact. Check the run result: artifact presence alone does not
mean validation passed. Manual listening, editor interaction, project recall and
long-session tests in the target DAW remain necessary before a stable release.

The plugin and engine are GPL-3.0-only; retain LICENSE when redistributing.
