# ACID RECALL 1.0 — Windows VST3 alpha

Dedicated branch: `feat/windows-vst3`, based on the exact `acid-recall-v1.0.0`
release (`5b8d4c19f31e16c8376b72d8de8acee5a538603e`). The standalone engine source
is unchanged. This is a first plugin edition, not yet feature parity with the
standalone application and not a production release.

## Install and play

Download the Windows VST3 workflow artifact. Copy the entire **ACID RECALL.vst3**
directory into `C:\Program Files\Common Files\VST3` (or your DAW's custom VST3
folder), then rescan plugins. Load ACID RECALL on a stereo instrument track.

The patterns initially contain no notes. In each machine tab click **Demo pattern**
or enter steps. Start the DAW transport. **Follow host** is enabled by default;
disable it to use **Internal play** and the internal tempo. The four machines mix
into one stereo output. No ASIO device or physical MIDI port is opened by the plugin.

Use the DAW's automation and MIDI mappings for controls. MIDI channels 1, 2, 3, 4
select TB-A, TB-B, TR-808, TR-909 respectively; note numbers 36 through 67 select
patterns 1 through 32. These are pattern triggers, not pitched keyboard notes.
Changing the on-screen/automated pattern parameter takes control back from MIDI.
MIDI-selected patterns are performance overrides; the saved pattern parameter
remains the project's default selection.
Pattern changes follow the original engine's bar-boundary switching behavior.

## Implemented

- Original 1.0 TB-303 A/B, TR-808 and TR-909 engine and embedded drum samples.
- 32 editable patterns per machine, 1–16 steps, TB note/gate/slide/accent/octaves,
  drum hits and accents, sound controls, mute/level/pan/delay send/distortion.
- Delay, distortion amount, shuffle, smoothed output gain.
- Plugin editor, DAW parameter automation, parameter/pattern recall in DAW projects.
- Host tempo, start/stop, position jumps and loop returns; internal play option.
- Stereo output at 44.1 kHz directly; prepared 32-tap, 1024-phase windowed-sinc
  conversion at higher host rates up to 384 kHz. Conversion latency is reported
  to the host. Rates below 44.1 kHz are deliberately rejected.
- Independent engine and delay state per instance, fixed audio buffers, no audio
  device startup or file access in the processing callback.

## Alpha limits

This editor is specific to the plugin; it is not the standalone rack interface.
The custom editor requires a working modern OpenGL driver. The Windows CI runner
uses Mesa software OpenGL alongside pluginval to exercise the editor; Mesa is not
included in the plugin bundle. Systems limited to Microsoft's basic OpenGL driver
cannot open this editor; update the GPU driver before using the custom interface.
Standalone `.recall`/RBS import/export, sampler/time warp, convolution, extended
drum patterns, generators, internal MIDI Learn, song arrangement, separate audio
outputs, PCF/compressor editing and pitched live MIDI are not exposed in this alpha.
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
