# The manual in Spanish and Portuguese (Brazil) (2026-12-03)

Callum asked whether the manual matches the selected language; it did not (English only). He agreed to translated
manuals with screenshots of the app in that language, Spanish and Portuguese first.
- `MANUAL_LANG=es python make_manual.py` builds tilesmith-desktop/TileSmith-Manual-es.pdf: the app is screenshotted
  with that UI language (localStorage `tilesmith-lang`, shots in manual-src/shots-<lang>/, gitignored), then each text
  block of the manual page is swapped for its translation from manual-src/manual-i18n/<lang>.json (manual_i18n.py).
  The key is the English block's HTML; a block whose only change is a number or a date still matches (the numbers
  are carried over, `{date}` becomes the date in that language). Blocks with no translation stay English and are listed
  in manual-i18n/missing-<lang>.json (gitignored), and the build prints how many.
- Submenus are found by their English title (TR_EN), so the screenshot steps work in any language.
- UI names in bold use the app's own TR text; names the app has not translated yet stay English, as on screen.
- 📖 Manual passes the UI language: main.js `ts-manual` opens TileSmith-Manual-<lang>.pdf when it ships, otherwise
  the English one, and switches an open manual window when the language changed. Web: the release asset of that
  language. MANUAL_LANGS in index.html must match manual_i18n.LANGS (tests/manuallang_test.py checks it).
- docs.yml builds every language in manual_i18n.LANGS after a release (a failed translation does not stop the English
  manual), checks the version, attaches and commits them.
- Editing the English manual text: the changed blocks fall back to English in the translations until
  manual-i18n/<lang>.json gets the new text (see missing-<lang>.json after a build).
- Adding a language: write manual-i18n/<lang>.json, add the code to manual_i18n.LANGS, WORDS and MANUAL_LANGS.
