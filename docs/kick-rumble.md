# Kick Rumble · V2 preview

In Studio or Performance play a four-on-the-floor 909 pattern. Turn on **Kick Rumble** with the **909** source and choose **Gallop**. Listen for three pulses between kicks. **Gallop** and **Triplet** both load at **23% Depth**. New sessions start with Gallop selected and the return off. Saved projects, scenes and USER presets retain their own values. To change just the depth of an older Gallop or Triplet patch, double-click Depth and save the result.

The selector in the header changes only the rhythm. For example, switch from **1/16** to **1/8 T** for two bars and return to **1/16** without losing your settings. The preset menu below the source buttons loads the rhythm, six knobs and Sync together. Both controls keep your current source and bypass state.

| Factory preset | Header | Pulses after each kick, in beats | Use |
| --- | --- | --- | --- |
| Gallop | 1/16 | ¼, ½, ¾ | Three rolling sixteenths with a stronger middle pulse |
| Triplet | 1/8 T | ⅓, ⅔ | Two evenly spaced replies in a triplet feel |
| Offbeat | 1/8 | ½ | One low, dark counterbeat |
| Forge | 16 + T | ¼, ⅔ | A harder asymmetric pair with more drive |
| All eight original presets | ROOM | None | Diffuse tail with the original ducking |

Pulses follow each actual hit, including an off-grid or syncopated kick. There is no independent pattern running in the background. **Sync** changes the room decay. The pulses always follow the tempo.

## Playing the return

- **Depth** sets the amount of return mixed with the dry kick.
- **Length** sets the nominal room decay from 120 to 2,400 ms. With **Sync** it selects ¼, ½, 1 or 2 beats.
- **Tone** opens the return filter. **Dirt** adds compensated soft saturation.
- **Pump** ducks the return when the source hits. Try 85–95% to keep the attack clear.
- **Width** spreads the upper harmonics of the rhythmic taps and the room. Try 0%, 50% and 100% in stereo while leaving Depth at 23%. At 0% the return is mono. The sub stays centered as Width increases.
- Drag vertically, hold Shift for fine adjustment or double-click to restore one knob from the active groove, or Bunker in ROOM mode.
- Right-click for MIDI Learn. A CC assigned to the header selects Room, Gallop, Triplet, Offbeat and Forge in order. This discrete selection stays independent of continuous performance macros.

The **RMB** shortcut above each drum machine’s BD toggles that source. Adding the second drum selects **Both**. Removing the last one bypasses the return.

## Saving sounds

The **ROOM** bank contains Basement, Bunker, Warehouse, Factory, Concrete, Underground, Freetek and Apocalypse. Loading one selects the original diffuse return and free decay. Existing saved sounds without a rhythm field still use that return with their own Sync setting.

Enter a name under **USER** and use **Save to USER**. Saving over an existing entry requires a second click. USER recalls the six controls, rhythm and Sync without switching your active source. The bank lives in `rumble-user.toml` beside the V2 preferences. Projects store their own active settings.

## Signal path

Each drum machine copies both BD voices before the snare and the other instruments reach the bus. The send follows mute, the strip level ramp and gain trim. **Both** uses half of each signal. **SMP** selects one of eight sampler lanes after its gain, gate, duck, mute and solo, before the shared sampler insert. The sampler bus gain and enable also apply.

Four preallocated feedback delays feed the room. Groove modes add a filtered mono copy of the kick through a separate delay with no feedback. A transient follower shapes each tap and lets the ducker recover between hits. Changing tempo crossfades the read positions. The stereo branch combines the room difference with harmonics from the rhythmic taps. A short reflection (7.5 ms) and a 24 dB/octave high-pass at 180 Hz separate this texture from the centered bass. The mono return takes priority. The same side signal is added on the left and subtracted on the right, with a shared headroom limit. Changing Width preserves the mono sum at the return, upstream of the master compressor and fader.

Muting the source lets pending taps and room reflections die away. Turning off Kick Rumble or lowering Depth to zero fades out the whole return.

## Verification

Run the focused checks from the workspace root.

```sh
cargo test --locked -p orb-engine --lib -- rumble kick_send
cargo test --locked -p orb-player --test no_alloc kick_return
cargo test --locked -p orb-ui --lib rumble
```

For a listening check use a copy of the project. Compare the dry loop with Bunker, Gallop, Triplet, Offbeat and Forge at the same mixer gain. Play the snare and hats alone, then one kick, a roll, both kicks and finally a muted source. Switch sources and presets at 135, 150 and 160 BPM. Monitor the master peaks and compare mono and stereo at matched loudness.
