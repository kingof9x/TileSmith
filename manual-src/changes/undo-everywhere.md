# Ctrl+Z undoes from anywhere (2026-12-01)

Callum: "make ctrl-z work to undo the last action anywhere in the app."
- Before: Ctrl/Cmd+Z did nothing while a text or number box had focus. After typing a value and pressing Enter the box
  keeps focus, so Ctrl+Z was ignored until you clicked somewhere else. Picture uploads were not their own step (they
  were folded into the next change), output windows ignored Ctrl+Z, and with the bug report open Ctrl+Z undid the design
  behind it instead of the pen stroke.
- unKeys(e): one handler for Ctrl/Cmd+Z, Ctrl/Cmd+Y and Ctrl/Cmd+Shift+Z. In a focused box (unTx) the box's own undo
  is used only while typing there has not changed the design (UN.key is the same as when the box got focus): search
  boxes, a number not yet applied. Otherwise the box is blurred, the design undone or redone, and focus put back.
  Bug report open: pops the last stroke. New Project / Open project questions: left alone. Output windows call unKeys.
- unCheck(): edits to the same control within 1.5 s merge by control name (the part before " → "), and the step keeps
  the newest label.
- Pictures: the loadImgFile callbacks call unCheck('Pattern picture' / 'Wall logo picture' / 'Screensaver picture' /
  'Crew face picture' / 'Vest logo picture') once loaded. TR group "// Undo".
- Test: manual-src/tests/undo_test.py ("Ctrl+Z from anywhere"). Also checked in real Electron 44 on Linux with
  webContents.sendInputEvent: Ctrl+Z / Ctrl+Shift+Z in a focused number box undo and redo once (no double undo from the
  default Edit menu). Not checked on a Mac (Cmd+Z goes through the same handler).
