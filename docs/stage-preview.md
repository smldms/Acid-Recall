# ACID RECALL • V2 alpha 12

Windows x64 rehearsal build. Extract the archive in a separate folder. Keep 1.1 installed and work on **copies**. The first save of a project with performance data needs a new filename if the source is older. Preserve the originals for rollback. The preview loads S2 through SB, including .orb338 and .recall. Use alpha 12 for SB projects with custom TR sounds or timing.

## Foundry FORGE 137

Start with Foundry-FORGE-137.recall. Scene 1 plays an unaccented 909 over an 11-step 808. Select CH and move IN DLY, then try the 808 PCF in scene 3. Drop one WAV or MP3 onto a drum instrument button or use SOUND. Each voice has its own pitch, tail trim and input delay. SOUND > WHOLE KIT > Load Classic restores stock voices without discarding USER files. Use the FIT length menu or the POLYMETER grid under GROOVE GENERATOR in RACK. See Foundry-FORGE-137-FR.md for the live sequence.

## Foundry IRON 137

Start with Foundry-IRON-137.recall and see Foundry-IRON-137-FR.md for its eight scenes. New Studio sets select IRON independently on each TR and RAT on the shared distortion. Older sets retain CLASSIC and SOFT. In FIT, select a hat or ride for decay. In either drum grid drag from an empty step to write or from an existing hit to erase. Click any hit once to clear it. Right-click a 909 instrument step for a soft hit.

## Foundry Live 137

Open **Foundry-Live-137.recall** in Pattern mode. Start playback, press F12, select 5 in RECALL UNIT, press RECALL, then repeat for 6 four bars later. See Foundry-Live-137-FR.md for the eight-scene performance. The four hits and impulse response are embedded. The project is intended for alpha 10.

Studio starts with master COMP and LIMIT enabled. Recall leaves compressor settings, routing and bypass alone. Intentional compressor bypass can be saved. Limiter bypass lasts for the session. The stereo-linked sample peak limiter follows the live roll bus with a −1 dBFS ceiling. Review DIST levels on older projects as Studio saturation now uses a gentler parallel curve.

In AcidSynth, choose an Atmos preset, open Chord and select **4-bar pad from TBs**. This replaces the selected synth phrase with two sustained voicings derived from active TB notes, accents and tuning. Use Undo Random to restore the previous grid. Reapply after tuning changes. The six appended factory presets may shift intermediate positions of normalized MIDI preset controls.

## Foundry 140

Open Foundry-140.recall and play in Pattern mode. See Foundry-140-Live-FR.md for the full set. With all targets on and Recall set to one bar, select memory 5 and press RECALL. Repeat for 6. The notes stay the same while the mix, mutes and returns switch from break to drop. The sampler has three embedded sounds. The kit includes a bonus fill on A6.

EVOLVE starts directly on your current phrase. Press START during playback. DEPTH and RATE shape a four-phase arc that returns to the base. KEEP commits the current changes to the patterns. RESET removes the preview, retaining manual edits. Use STORE SCENE to capture a phrase with its mix. Click its title above the numbers to rename it. Open MORPH A/B explicitly for transitions between saved scenes.

## Play the included Bunker set

Open **Bunker-150.recall** in the preview. Start at low volume, press PLAY and switch to Performance with F12. The two endpoints are ready. Memory 1 plays the 909, synced Bunker, TB A and 808 percussion. Memory 2 mutes the 808, opens the TB filter and brings in Cold Steel. Open MORPH A/B and press AUTO for a 16-bar transition. Ride Pressure and Space. For the drop, mute the 909, select slot 1 and press RECALL one bar before the return. Use Save As to keep the supplied set intact.

## Two views of one set

F11 toggles fullscreen. F12 switches between Studio and Performance. FIT keeps five playable strips visible. The + button expands one machine. In RACK the arrows cycle rack sizes. Double-click a machine title to isolate its display and double-click again to restore the previous layout. Solo is separate. In Performance, use the bank letter and 1–8 to change patterns. An unused synth or sampler slot starts as a copy of the active phrase.

TB and SYN audio switches are independent of which editor is open. Right-click a sound parameter to pin it to the rack. Save personal sounds to USER. The 36 previous factory positions are retained. The next six are Piston, Cold Steel, Siren, Concrete, Furnace and Ratchet. Another eighteen Industrial patches precede the eight Raw sounds. Look for the Raw column in the sound editor. Recheck any hardware CC that selects a sound by scanning the entire bank.

## First transition

1. Set 150 BPM, enable the 909 BD and choose Bunker with the 909 source. Start with low Depth. Bring in TB A. Press STORE, then memory 1.
2. Select Cold Steel, mute the 808, target the percussion and raise MUTATE to 35%. The kick is protected by default. STORE into 2. Selecting a slot by itself only selects it. An occupied memory needs confirmation. Use Undo to recover the last overwrite.
3. Open MORPH A/B. Select 1 and assign A, then select 2 and assign B. Enable the targets you want. Choose FULL, SOUND or PATTERN. Set 16 bars and start AUTO. Moving the fader takes over. FLIP exchanges the ends without moving the audible mix. Engine and incompatible length changes wait for the next bar.
4. Ride Pressure and Space. A macro you move during the transition stays under your control until the next Recall or endpoint assignment. Then try a roll and the individual TR echo sends. CLEAR releases the roll. Check the separate safety steps for SILENCE in stage-soak.md before use.
5. For a drop, mute the 909, select 1, check the 909 target and choose 1 BAR. Press RECALL during the last bar of the break. Escape cancels an outstanding request. TEMP auditions on hold and queues a return on release.

Recall uses the project's resident samples and impulse response. Replacing an asset used by a memory can invalidate it. Reload the original audio or overwrite that memory deliberately. Tempo, transport, master level and momentary gestures stay live. Open LOCK / OPTIONS for operation-specific protections. NEW changes the mutation seed, RESET returns to the reference, KEEP adopts the variation. Use the options panel to undo a Keep.

## Controllers and limits

Right-click performance controls for learning and assignment. Choose a bank without changing its values. After switching banks or recalling a scene, bring the physical control through the current value. Edit macro destinations by right-clicking a macro. SILENCE has a separate, disabled-by-default session binding.

Quantized Recall prepares an audio transaction before its boundary. Continuous Morph and Mutate changes follow the UI and sixteenth-note grid. Check them under real display and audio load. The included sound check and the offline rehearsal described in stage-soak.md do not establish device latency, reliability of MIDI Clock or subjective sound quality. See kick-rumble.md for routing and README-GRAPHICS.md for DX12.
