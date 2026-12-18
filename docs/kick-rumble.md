# Kick Rumble · V2 preview

In Studio or Performance play four strong BD hits on the 909, leaving AC empty. Turn on **Kick Rumble** with the **909** source and choose **Gallop**. Listen for the weight just after the click, then three pulses between kicks. **Gallop** and **Triplet** both load at **23% Depth**. New sessions start with Gallop selected and the return off. Saved projects, scenes and USER presets retain their own values. To change just the depth of an older Gallop or Triplet patch, double-click Depth and save the result.

The selector in the header changes only the rhythm. For example, switch from **1/16** to **1/8 T** for two bars and return to **1/16** without losing your settings. The preset menu below the source buttons loads the rhythm, six knobs and Sync together. Both controls keep your current source and bypass state.

| Factory preset | Header | Pulses after each kick, in beats | Use |
| --- | --- | --- | --- |
| Gallop | 1/16 | ¼, ½, ¾ | Three rolling sixteenths with a stronger middle pulse |
| Triplet | 1/8 T | ⅓, ⅔ | Two evenly spaced replies in a triplet feel |
| Offbeat | 1/8 | ½ | One low, dark counterbeat |
| Forge | 16 + T | ¼, ⅔ | A harder asymmetric pair with more drive |
| All eight original presets | ROOM | None | Diffuse tail with the original ducking |

Pulses follow each actual hit, including an off-grid or syncopated kick. There is no independent pattern running in the background. **Sync** changes the room decay. The pulses always follow the tempo.

## A heavy kick without programming accents

In Studio, select **BD → SOUND → Impact**. The control drives a short attack envelope, reinforces the body for about a tenth of a second and rounds off loud peaks. It works on the native BD of each TR, ahead of the track delay send, the strip and the rumble. Zero bypasses this processing. Changes take effect on the next hit. User samples and other sounds assigned to the BD slot keep their own dynamics.

Blank Studio projects start with **Impact 88/127** on each BD. The strip faders and master stay at 100. The following settings refer to the instrument knobs on the expanded TR panels. Additional SOUND tuning and decay trims start at their neutral values.

| Native BD | Level | Tone | Tune | Attack | Decay |
| --- | --- | --- | --- | --- | --- |
| TR-909 | 109 | — | 51 | 113 | 80 |
| TR-808 | 117 | 115 | — | — | 80 |

An older project opens at Impact 0. Select a native kick to try the new sound. Store the scene and save a separate .recall file with alpha 13 or later. Vintage mode bypasses this processing.

At 137 BPM, start with the dry kick. Try **Gallop** at 23%, then **Triplet** at the same depth. Add the hats once the rebounds sit under the kick. If an imported kick already has a long bass tail, start lower and increase Pump.

The four rhythmic modes reinforce the body of the original kick before the first delayed pulse. The extra gain backs off on louder kicks. No accent is added to the pattern. With the return disabled, or with Depth at zero, the dry kick remains, including any Impact setting, after the short smoothing ramp. The eight ROOM presets keep their diffuse sound. Saved groove patches retain their parameters and use the revised sound. Recheck the balance on older projects, especially with high Depth.

## Playing the return

- **Depth** sets the body and tail mixed with the dry kick. The body gain tapers off at higher settings.
- **Length** sets the nominal room decay from 120 to 2,400 ms. With **Sync** it selects ¼, ½, 1 or 2 beats.
- **Tone** opens the return filter. **Dirt** adds compensated soft saturation.
- **Pump** ducks the room and the delayed pulses when the source hits. The body remains audible. Try 85–95% to keep the attack clear.
- **Width** spreads the upper harmonics of the rhythmic taps and the room. Try 0%, 50% and 100% in stereo while leaving Depth at 23%. At 0% the return is mono. The sub stays centered as Width increases.
- Drag vertically, hold Shift for fine adjustment or double-click to restore one knob from the active groove, or Bunker in ROOM mode.
- Right-click for MIDI Learn. A CC assigned to the header selects Room, Gallop, Triplet, Offbeat and Forge in order. This discrete selection stays independent of continuous performance macros.

The **RMB** shortcut above each drum machine’s BD toggles that source. Adding the second drum selects **Both**. Removing the last one bypasses the return.

## Saving sounds

The **ROOM** bank contains Basement, Bunker, Warehouse, Factory, Concrete, Underground, Freetek and Apocalypse. Loading one selects the original diffuse return and free decay. Existing saved sounds without a rhythm field still use that return with their own Sync setting.

Enter a name under **USER** and use **Save to USER**. Saving over an existing entry requires a second click. USER recalls the six controls, rhythm and Sync without switching your active source. The bank lives in `rumble-user.toml` beside the V2 preferences. Projects store their own active settings.

## Signal path

Each drum machine copies both BD voices before the snare and the other instruments reach the bus. The send follows mute, the strip level ramp and gain trim. **Both** uses half of each signal. **SMP** selects one of eight sampler lanes after its gain, gate, duck, mute and solo, before the shared sampler insert. The sampler bus gain and enable also apply.

Four preallocated feedback delays feed the room. Groove modes add a filtered mono copy of the kick through a separate delay with no feedback. A transient follower shapes each tap and lets the ducker recover between hits.

The original kick and the taps drive two broad 56 Hz band-pass filters. A squared envelope with a 16 ms attack fades in reinforcement after the initial click. The source level controls this reinforcement, keeping accented or sustained hits in check. The tap path adds an even harmonic, removes its DC component, then passes through the ducker with the room. These feed-forward paths use no additional delay buffers and follow the pitch of the kick.

Changing tempo crossfades the read positions. The stereo branch combines the room difference with harmonics from the rhythmic taps. A short reflection (7.5 ms) and a 24 dB/octave high-pass at 180 Hz separate this texture from the centered bass. The mono return takes priority. The same side signal is added on the left and subtracted on the right, with a shared headroom limit. Changing Width preserves the mono sum at the return, upstream of the master compressor and fader.

Muting the source lets pending taps and room reflections die away. Turning off Kick Rumble or lowering Depth to zero fades out the whole return.

## Verification

Run the focused checks from the workspace root.

```sh
cargo test --locked -p orb-engine --lib -- rumble kick_send
cargo test --locked -p orb-player --test no_alloc kick_return
cargo test --locked -p orb-ui --lib rumble
```

For a listening check use a copy of the project. Compare the dry loop with Bunker, Gallop, Triplet, Offbeat and Forge at the same mixer gain. Play the snare and hats alone, then one kick, a roll, both kicks and finally a muted source. Switch sources and presets at 135, 150 and 160 BPM. Monitor the master peaks and compare mono and stereo at matched loudness.
