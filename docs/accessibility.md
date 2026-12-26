<!--
SPDX-FileCopyrightText: 2026 Sébastien Celles
SPDX-License-Identifier: MIT
-->

# What Orca says for instruments (MUI-056)

Observed by the NixOS VM test `nix build -f nix tests.orca`
(`nix/tests/orca-instruments.nix`): the `instruments` example, French then
English, in an X11 session (IceWM) with Orca 50.3 (nixos-26.05), and its
AT-SPI tree read with pyatspi under X11 and Wayland (cage). The speech is
recorded, never played, in two places:

- Orca's debug log: each `SPEECH OUTPUT` line, the text Orca sends;
- speech-dispatcher 0.12.1 with one output module, `sd_generic`, that writes
  the language and the text it would synthesise, after speech-dispatcher's
  own symbol processing (default symbol files, Orca's default punctuation
  level, "most").

Each step is bracketed by markers Orca speaks itself (D-Bus
`PresentMessage`), so what follows a key belongs to that key.

Instruments take no focus (no Focus action): Tab never reaches them, so
there is no "focus mode" for them. A screen reader user reads them with:

- flat review (keypad, desktop layout): `KP_9` next line, which says each
  object's **name** only;
- the current object in full (`Orca+KP_5`) and the object navigator
  (`Orca+Ctrl+arrows`): name, role, value (Value interface) and
  description, as Orca says a focused object.

## Before: the mapping of 609d457

Meters carried the value as a number (Value interface, with bounds, or
f64::MIN and f64::MAX from the adapter when unset), the description said
the value text, the shape, the range and the host's text.

| Kind | Flat review line (fr) | Object (fr) |
|---|---|---|
| Gauge | « vide » | Pression d’entrée · barre de niveau · 4.2 · dans la plage normale, 4,2 bar, normale |
| Seven-segment (no bounds) | « vide » | Compteur · barre de niveau · 12345.6 · 12 345,6 m³ |
| KPI tile (no bounds) | « vide » | Disponibilité · barre de niveau · 87 · 87 %, écart à la cible : −3 %, Sous l’objectif |
| LED | Pompe 1 | Pompe 1 · image Marche, allumé, En marche |
| Stack light | Colonne lumineuse | Colonne lumineuse · image Défaut : clignotant, Attention : éteint, Marche : allumé, Défaut en cours, marche |
| Bar graph | Charge des lignes | Charge des lignes · image A : 40 %, B : 75 %, C : 90 %, A 40 %, B 75 %, C 90 % |
| Box drawn as text (Group) | Colonne ligne 2 | Colonne ligne 2 · Défaut : allumé · tableau de bord · Défaut : allumé |

In English the same, with "blank", "level bar", "panel" and the number
"4.2", "12345.6". What was wrong:

- a level bar's flat review line said "vide" / "blank": nothing, not even
  its name (Orca makes a value zone of any object with a Value interface);
- the object said the Value number as Python writes it, "4.2" and
  "12345.6" on the French screen (speech-dispatcher: « 4 point 2 »,
  « 12345 point 6 »), before the value text: not the screen's language,
  and the value twice;
- images and the box said their name only in flat review: no state, no
  value;
- the box (an AT-SPI panel with no children) said its text twice: Orca
  says a panel's description as its text and again as its description.

## After: what the drawing shows is in the name

The name is the instrument's name, then its value text as drawn, what it
shows by shape and the range the value is drawn in; the description is the
host's text, unless it only repeats the value. No number, no bounds: no
Value interface. Roles are unchanged (level bar, image, panel).

### French

| Kind | Flat review line | Object (Orca+KP_5, navigator) |
|---|---|---|
| Gauge | Pression d’entrée, 4,2 bar, dans la plage normale | … · barre de niveau · 4,2 bar, normale |
| Meter | Débit, 38 m³/h | … · barre de niveau |
| Gauge (semicircular) | Vitesse, 1 450 tr/min | … · barre de niveau |
| Tank | Niveau, 1,2 m | … · barre de niveau · 1,2 m (bas 0,5 m, haut 4,5 m) |
| Thermometer | Température, 62 °C | … · barre de niveau |
| Stack light | Colonne lumineuse, Défaut : clignotant, Attention : éteint, Marche : allumé | … · image Défaut en cours, marche |
| LED on | Pompe 1, Marche, allumé | … · image En marche |
| LED off | Pompe 2, Arrêt, éteint | … · image À l’arrêt |
| Bar graph | Charge des lignes, A : 40 %, B : 75 %, C : 90 % | … · image A 40 %, B 75 %, C 90 % |
| Seven-segment | Compteur, 12 345,6 | … · barre de niveau · 12 345,6 m³ |
| KPI tile, above target | Rendement, 92 %, écart à la cible : +2 | … · barre de niveau · 92 %, 2 points au-dessus de l’objectif |
| Fill | Ouverture de vanne, 35 % | … · barre de niveau |
| KPI tile, below target | Disponibilité, 87 %, écart à la cible : −3 % | … · barre de niveau · Sous l’objectif |
| Box drawn as text | Colonne ligne 2, Défaut : allumé | … · tableau de bord |

("…" is the flat review line again: the object says the name first.)

### English

| Kind | Flat review line | Object |
|---|---|---|
| Gauge | Inlet pressure, 4.2 bar, in the normal range | … · level bar · 4.2 bar, normal |
| Meter | Flow, 38 m³/h | … · level bar |
| Gauge (semicircular) | Speed, 1,450 rpm | … · level bar |
| Tank | Level, 1.2 m | … · level bar · 1.2 m (low 0.5 m, high 4.5 m) |
| Thermometer | Temperature, 62 °C | … · level bar |
| Stack light | Stack light, Fault: blinking, Warning: off, Running: on | … · image Fault active, running |
| LED on | Pump 1, Running, on | … · image |
| LED off | Pump 2, Stopped, off | … · image |
| Bar graph | Line load, A: 40 %, B: 75 %, C: 90 % | … · image A 40%, B 75%, C 90% |
| Seven-segment | Counter, 12,345.6 | … · level bar · 12,345.6 m³ |
| KPI tile, above target | Yield, 92%, from target: +2 | … · level bar · 92%, 2 points above target |
| Fill | Valve opening, 35 % | … · level bar |
| KPI tile, below target | Availability, 87 %, from target: −3 % | … · level bar · Below target |
| Box drawn as text | Line 2 stack light, Fault: on | … · panel |

## Answers

- **Level bar.** Orca 50.3 never says a percentage for a level bar. With
  a Value interface it says the number as Python writes it ("4.2",
  "12345.6": the AT-SPI adapter gives no value text), and its flat review
  says "blank". It says the description only for the object, not in flat
  review. Now the value text is in the name, in the screen's language.
- **No bounds.** For a seven-segment display or a KPI tile, the adapter's
  f64::MIN and f64::MAX were never spoken: Orca said the bare number, as
  for any level bar. There is no Value interface any more, so no bounds
  at all.
- **Images.** Orca says an image's description with the object
  (Orca+KP_5, navigator: "image" then the description), never in flat
  review, which says the name only. The states are now in the name.
- **Empty Group.** A box drawn as text (a panel without children) is
  announced: its name, then its description twice. It is now named with
  its text and has no description: "Colonne ligne 2, Défaut : allumé,
  tableau de bord".
- **Characters.** Orca passes U+2212, U+00A0 and U+202F through
  unchanged; speech-dispatcher says U+2212 « moins » / "minus" (and "+"
  « pluss » / "plus"), and the no-break spaces, narrow or not, as plain
  spaces: « Défaut deux points : allumé », "Fault colon: on" (":" is said
  at Orca's default punctuation level, "most"). "%" is « pour cent » /
  "percent", "°C" « degré C » / "degrees C".

Never a colour: no name or description holds one; lamps say their state,
tiers their label, ranges their role.

## Not ours, seen on the way

At Orca's default punctuation level, speech-dispatcher separates a decimal
separator from the digits after it: « 4 ,2 bar », "4 .2 bar",
"12,345 .6". Any application's numbers are spoken so; the texts given are
the drawn ones.

# Text in both directions over AT-SPI (MUI-057, UT-34)

What the bridge gives AccessKit, from the document drawn
(`Surface::locale`, `AccessBridge::update_with_locale`):

- the screen's language (`Document::with_lang`, a BCP 47 tag) on every
  node (`Node::language`), and its base direction (`Document::with_dir`,
  left to right by default) on the window (`Node::text_direction`);
- each text entry as a `TextInput`, editable unless disabled, holding
  one text run (`Role::TextRun`): the value, its characters
  as grapheme clusters (`character_lengths`), the language, and the
  direction of the field by the first-strong rule, else the screen's
  base direction (UT-05). The caret is a collapsed text selection in
  that run. A masked field has no run: its content is never given.
  An entry with an error is `invalid`.

What assistive technology may ask of an editable text entry, each
request going through the renderer like a key, so that the value stays
the host's (MUI-048 §2, §5 "Desktop"):

- `SetTextSelection`, collapsed and in the entry's run: move the caret
  there (`AccessAction::SetCaret`, a `Target::Entry` press);
- `ReplaceSelectedText`: insert the text at the caret
  (`AccessAction::Insert`, a `TextEdit::Insert`);
- `SetValue` is refused: the host owns the value, and a value set from
  outside would skip its checks.

A disabled entry and a masked field take none of them.

What `accesskit_atspi_common` 0.21.2 passes on to AT-SPI:

- **Language: text entries only.** It exports the language as one AT-SPI
  text attribute, `language` (`GetAttributes`, `GetDefaultAttributes`,
  `GetAttributeRun` of the Text interface), and a node has the Text
  interface only if AccessKit's consumer says it supports text ranges: a
  text input, or a label or document, with text runs. The bridge gives
  runs to text entries only, so labels, headings, buttons, list items,
  cells and instruments say no language over AT-SPI; AccessKit itself
  still has it on them (inherited from the window).
- **No locale.** The Accessible interface's `Locale` property is always
  the empty string, and the Document interface's `GetLocale` is not
  supported.
- **No direction.** No text direction is exported, neither as an
  attribute nor as a state.
- **Entries.** AT-SPI role "entry", states editable, enabled and
  sensitive (read-only for a disabled entry), interfaces Text and
  EditableText. `SetCaretOffset` of the Text interface moves the caret
  (as `SetTextSelection`). The EditableText interface of 0.21.2 offers
  only `SetTextContents`, which it sends as `SetValue`: the window
  refuses it, so the call changes nothing even though the adapter
  answers true. Typing, pasting and input methods reach the entry
  through the keyboard as for anyone; `ReplaceSelectedText` comes from
  adapters on other platforms. Not yet observed under Orca: the VM test
  checks reading only.

Speech follows the logical order of the text, which is right for
right-to-left text and is also why a bidirectional override cannot
disguise a name in speech: the characters are said as stored, whatever
the drawing shows.

Observed by the VM test `nix build -f nix tests.orca` under Wayland with
the `names` example (`examples/names.rs`), Arabic then Hebrew: each
entry's AT-SPI text is its value and its `language` text attribute is
the screen's (`ar`, `he`); labels have no Text interface. The probe's
dump of each tree is in `report.json` (`names`). Orca's speech for these
screens, with Arabic and Hebrew voices, is not checked yet.
