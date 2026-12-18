# Musical Random and LINK TB

Each of the four pattern sections has an **RND** button. It replaces that machine's selected
pattern slot, using the length already shown by its **STEPS** display (1-16). Select a slot
and length first, then click RND. The changes can be heard while playing and save normally
in the `.rbs` song. Drum sample kits and sound/effect settings are kept.

Open **Options > Pattern Generator...**, or right-click an RND button and choose **Generator
settings...**, to choose a key, scale, note density, accent/slide probabilities and variation.
Scales: natural minor, Dorian, Phrygian, minor pentatonic and major. The default is D minor.

TB patterns build a short recurring motif, weighted toward root/third/fifth on strong beats.
Rests, octave moves, accents and slides add variation. Slides connect active notes, including
the loop boundary, and inactive steps beyond the requested length are cleared.

## POLYMETER

Open **Options > Pattern Generator...** and choose **Hypnotic**, **Industrial** or **Raw**.
Set the key and density, then press **Generate polymeter**. The four selected patterns
share a sixteenth-note clock. In Pattern mode, the 909 marks the quarter notes while
the 808 percussion and TB B continue through the bar line. In modern Studio, changing
pattern number to or from a short loop starts the new pattern on step one at the next
downbeat. Song loops and transport seeks still relocate playback.

| Groove | TB A | TB B | TR-808 | TR-909 | Optional SYN A / B | Four-machine cycle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hypnotic | 16 | 15 | 12 | 16 | 5 / 12 | 15 bars |
| Industrial | 16 | 13 | 7 | 16 | 7 / 13 | 91 bars |
| Raw | 16 | 7 | 12 | 16 | 12 / 7 | 21 bars |

Try **Industrial** in D Phrygian with 55% notes and 45% drums. Listen for the upper
answer moving against the root. The bass can lean up one semitone while the response
uses the fourth and minor sixth. Lock TB A and the 909, then generate again to change
only the surrounding parts. For a custom loop, edit the step counts afterwards.

This action works independently of LINK. It writes the selected TB patterns (even
behind a synth), both drum patterns and enabled AcidSynth sequencers. **Layer locks**
protect individual parts. **Lock 808** and **Lock 909** apply to this action only.
Zero note or drum density writes rests to the corresponding unlocked parts.
Tuning, sounds, shuffle and steps beyond each new loop are left in place.

**Short synth cycles** switches participating synths to the lengths above at 1/16.
With it off, synth phrases keep their current grid. Legacy bar phrases with a separate
playback rate retain their original grid either way. **Undo Random** restores the whole
generation together, including the previous lengths and rates, until the next edit to
generated notes or grids. Save as a Studio project to retain synth layers.

## LINK TB

The two **LINK** buttons show the same shared state. When enabled, clicking RND on either TB
generates both selected TB slots together. Each TB keeps its own selected length, such as
8 steps on A and 16 on B. They share the clicked TB's shuffle and tuning and the generator's
key/scale. TB A is a bass call; TB B answers in a higher register. The notes avoid seconds
and tritones at every meeting over the complete common cycle, including lengths like 7/11.
If necessary, a bass phase moves to nearby tonic-triad notes to keep that full cycle consonant.

The TBs keep their own envelopes, filter settings and effects. Matching their tune controls
ensures the generated scales also agree audibly. Turn LINK off to randomize only one TB.

## TR-808 / TR-909

Choose **Techno**, **IDM** or **Break**, then set drum density. Kick anchors,
backbeats, hats and percussion are placed in structured rhythms, with random variation.
909 hits use normal/accent/flam values. Open and closed hats are independently editable.
Each machine's selected slot is independent; LINK affects the TBs only.

## Undo Random

Right-click RND, or open the generator window, then choose **Undo Random** to restore the
patterns before the last generation. Linked generation restores both TBs and their previous
tuning together. It is one generation deep. Undo is disabled if those patterns/lengths or
the linked tuning have since been edited; opening a new song also clears it.

For ongoing variations you want to keep, save your song or use a different pattern slot
before generating another version.

## MIDI routing files

In **Options > MIDI Controller...**, **Export routing...** writes a portable `.toml` file
containing all learned CC/channel assignments and the soft-takeover preference.
**Import routing...** validates and replaces those assignments. On another computer, choose
its MIDI input locally: port names and MIDI activation are intentionally local preferences.
Unknown targets, conflicting assignments, unsupported versions and damaged files are rejected
before changing your current assignments. Existing MIDI configuration remains compatible.
