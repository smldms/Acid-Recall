# VST3 alpha 7: MIDI transfer and pattern audition

## Status and scope

Validation candidate on `feat/windows-vst3`, not a production certification.
No changes to main, standalone sources, DSP, parameter IDs or MIDI assignment architecture.
The stable reference is 1.1 (`89e6057`, 2 December 2026). Comparing 1.0 to 1.1 shows
graphics startup/release changes, not a new audio engine. The VST remains versioned
1.0.0-alpha.7 because it is a separate, not yet stable product.

## Changelog

- GENERATE retains the existing 1-64 step TB/TR generator and stops previous audition.
- PREVIEW replays the generated note list through the selected machine, its current sound
  controls and effects. STOP releases voices and clears effect tails. Loop is optional.
- Preview advances at the host tempo even with transport stopped; the current step is highlighted.
  Its phase starts at the button press (not quantized to the DAW bar).
- Incoming host note-on takes priority and cancels preview before triggering the host note.
  Old host note-offs are ignored during preview. Panic/CC120/123, transport discontinuity,
  target/mode change, reset, closing the editor or Random window stop audition.
- DRAG MIDI stops audition and starts a deferred, copy-only OLE file transfer on the UI thread.
  Escape/right button/source destruction cancel. No OLE, disk access or blocking wait on audio.
- EXPORT MIDI saves the same phrase to an editable destination path, refusing overwrites.
  OPEN MIDI FILE IN EXPLORER remains an independent fallback.
- Unique temporary files survive editor closure/drop. Active clips and retained COM data objects
  hold read leases. On generation, at most 32 unused exports older than seven days are removed;
  live/locked files, symlinks and unrelated filenames are skipped. Save imported clips in the DAW
  project or export permanently: the temporary directory is not a permanent sample library.
- No new dependencies. Preview storage is bounded to 4096 MIDI events (above generator maximum).
  Audio tries a mailbox lock once per block; on contention it continues without waiting. Event
  scheduling, looping and start/stop do not allocate/free heap objects in the audio callback.

## Crash investigation: evidence versus inference

History: alpha 5 (`22595ff`) introduced Shell data objects and SHDoDragDrop; alpha 6
(`fd0fa90`) removed that path after a crash at gesture start and retained Explorer export.
The December 1 Live 11.1.6 dump records exception 0xc0000005, access to 0x14 in
windows.storage.dll at module offset 0x5eb8e7. This identifies the fault location, not the
original programming error. No symbolized call stack or reproducible debugger diagnosis has
established the precise root cause. A null SHDoDragDrop source is documented as supported;
it must not be presented as a proven API violation. Private dumps/sets are not committed.

Alpha 7 removes SHCreateItemFromParsingName, Shell BindToHandler and SHDoDragDrop entirely.
It implements IDataObject (CF_HDROP, UTF-16 double-NUL paths, independently owned HGLOBAL,
format enumeration, COM reference counts) and an explicit IDropSource, then calls DoDragDrop.
The owner thread is checked before subclassing. A posted window message starts OLE only after
the borrowed egui callback has returned. Mouse capture is released; button-up is forwarded to
baseview afterwards. Queued work is reclaimed on window destruction; active work has an atomic
cancel flag and checks the source window. OleInitialize success is balanced with OleUninitialize,
after releasing the local COM references. Incompatible apartment setup fails with a visible error.

This is a replacement of the implicated path, not proof that the original crash is permanently
fixed in every DAW. Native interaction tests below remain release gates. Automated creation of
a data object alone was insufficient for alpha 5; alpha 7 also enters/cancels the actual OLE loop.

References:
- https://learn.microsoft.com/en-us/windows/win32/api/ole2/nf-ole2-dodragdrop
- https://learn.microsoft.com/en-us/windows/win32/api/ole2/nf-ole2-oleinitialize
- https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shdodragdrop
- https://learn.microsoft.com/en-us/windows/win32/shell/clipboard

## Graphics / Windows 1.1

The stable DX12 fix configures eframe/wgpu before Vulkan adapter enumeration. This VST uses
nih_plug_egui/egui_baseview OpenGL and creates no wgpu/Vulkan instance. The pinned integration
supports OpenGL only. Setting WGPU_BACKEND here would do nothing; changing a DAW-wide environment
variable would be inappropriate. The standalone DX12 fix is preserved on main. Any future wgpu
VST renderer must use the 1.1 Windows DX12 instance configuration before adapter enumeration.
This candidate still requires a functioning OpenGL driver; DX12 renderer migration is not included.

## Automated validation

The Windows workflow runs formatting, unit/audio tests, reference corpus, clippy, packaging and
pluginval. Inspect the final commit's green run; intermediate artifacts are not validated releases.
New tests cover preview loop/one-shot, tempo change, event equality for all four machines,
nonblocking mailbox contention, machine changes, zero audio-path allocations, CF_HDROP lifetime
after source release, format enumeration, Unicode paths, 32 actual OLE enter/cancel cycles and
temporary cleanup protecting active readers. Existing tests cover instrument audio, MIDI, effects,
automation IDs and instance independence. None proves successful drops into a real DAW or absence
of leaks over long musical sessions.

## Manual Ableton Live protocol (not yet executed for alpha 7)

Use a new empty test Set. Record Live version, Windows version, GPU/driver, sample rate/buffer,
plugin version and workflow commit. Close Live before replacing the entire VST3 bundle; rescan.

1. Create four MIDI tracks, one instance per machine. Select HOST MIDI; arm/monitor as appropriate.
2. With transport stopped, generate 1/7/16/32/64 steps. Preview twice without generating again.
   Check identical notes/rhythm and full selected duration, including trailing rests. Toggle Loop.
3. During preview adjust cutoff, accents, reverb, delay, distortion and PCF. Check the actual
   selected machine and sends are heard. Stop; check no held notes or residual runaway effects.
4. Change tempo 80 -> 130 -> 180 BPM. Check loop speed follows it and the highlight tracks notes.
5. Start dragging; move over the track, cancel with Escape, repeat and release on a MIDI clip
   destination. Confirm no crash at drag start, during motion or on release; check editor controls
   respond afterwards. Repeat 20 times, stopped and playing. Repeat outside Live and cancel.
6. Compare imported MIDI notes, velocities and overlap against preview. TB accents are >=102;
   slides use overlap between different pitches. MIDI has no tempo override. Some hosts round
   clip loop boundaries: set the loop to the chosen number of sixteenths when necessary.
7. Play a host clip during audition: the first incoming note cancels audition, with no doubled
   note or stuck gate. Switch machine/mode, seek, stop/start transport, close/reopen the editor,
   close Random and delete the device. Confirm audition stops and host MIDI remains playable.
8. Preview/drag from different instances successively. Save/reopen the Set; check settings,
   automation, effects and imported clips. Generator previews themselves are session-only.
9. Save via EXPORT MIDI to a Unicode path, import that file, then use Explorer fallback. Confirm
   identical notes/duration. Existing destination files must not be overwritten silently.
10. Run 30 minutes with repeated generate/preview/drop/cancel/editor close. Monitor memory and
    audio dropouts. Keep imported MIDI in the project before any manual temp-directory cleanup.

For cleanup validation use the automated isolated-directory test; do not age/delete real project
assets. Close all test instances before manually removing their unused temporary MIDI files.
If a crash remains, record the exact gesture and retain the new local dump; do not use alpha 5.

## Compatibility matrix

| Host | Native drop | Preview / transport | Status |
| --- | --- | --- | --- |
| Ableton Live | Manual protocol above | Manual protocol above | Not yet tested |
| FL Studio | Import .mid on a suitable MIDI/piano-roll target | Same checks | Not yet tested |
| Bitwig Studio | MIDI track/clip target | Same checks | Not yet tested |
| Cubase | Instrument/MIDI track target | Same checks | Not yet tested |
| REAPER | MIDI item/track target | Same checks | Not yet tested |
| Studio One | Instrument track target | Same checks | Not yet tested |

CF_HDROP/standard MIDI avoids a vendor-specific extension, but each host decides its accepted
drop zones. No production or cross-DAW compatibility claim until those gestures are observed.
The legacy engine applies note events on its next native 64-sample block (up to 1.45 ms), as with
host MIDI. Exact event/velocity/length correspondence does not imply sample-identical host audio
when FX phase, transport or automation differs.
