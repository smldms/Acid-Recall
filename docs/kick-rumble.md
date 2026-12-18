# Kick Rumble · V2 preview

In Studio or Performance turn **Kick Rumble** on, select **909**, leave **Bunker** selected and raise **Depth** from zero. The **RMB** shortcut above each drum machine’s BD toggles that source. Adding the second drum selects **Both**. Removing the last one bypasses the return.

- **Depth** mixes in the return. The dry kick remains in its usual strip.
- **Length** sets the nominal decay from 120 to 2,400 ms. With **Sync** it selects ¼, ½, 1 or 2 beats and the ducking release follows the tempo.
- **Tone** opens the return filter. **Dirt** adds compensated soft saturation.
- **Pump** ducks the return when the source hits. **Width** adds side information through two high-pass stages around 120 Hz.
- Drag vertically, hold Shift for fine adjustment or double-click to restore one Bunker value. Right-click for MIDI Learn.

The preset menu offers Basement, Bunker, Warehouse, Factory, Concrete, Underground, Freetek and Apocalypse. Enter a name under **USER** and use **Save to USER**. Saving over an existing entry requires a second click. USER stores the six controls and Sync for reuse without switching your active source. The bank lives in `rumble-user.toml` beside the V2 preferences. Projects store their own active settings.

## Signal path

Each drum machine copies both BD voices before the snare and the other instruments reach the bus. The send follows mute, the strip level ramp and gain trim. **Both** uses half of each signal. **SMP** selects one of eight sampler lanes after its gain, gate, duck, mute and solo, before the shared sampler insert. The sampler bus gain and enable also apply.

Four preallocated feedback delays feed the dedicated return. Tone, drive and width operate outside the feedback loop. The stereo return joins the mix before the master compressor and fader. Muting the source allows the tail to decay. Disabling the return fades it out. To recover the original mix, disable Kick Rumble or turn Depth to zero.

## Verification

Run the focused checks from the workspace root.

```sh
cargo test --locked -p orb-engine --lib -- rumble kick_send
cargo test --locked -p orb-player --test no_alloc kick_return
cargo test --locked -p orb-ui --lib rumble
```

For a listening check use a copy of the project. Compare the dry loop with Depth at zero. Play the snare and hats alone, then one kick, a roll, both kicks and finally a muted source. Switch sources and presets at 135, 150 and 160 BPM. Monitor the master peaks and compare mono and stereo at matched loudness.
