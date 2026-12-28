// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Fixed plant screens of instruments (MUI-056), in French or English, for
//! checking what a screen reader is given and says: the instruments of
//! `manyui-raster`'s "scales" and "lamps" golden screens (7d31370), with a
//! KPI tile below its target, a seven-segment display and KPI tiles with no
//! bounds, and a stack light drawn as its text equivalent. Each page fits a
//! 1024 × 768 window; Enter on "Next page" shows the next one.
//!
//! `cargo run --example instruments -- fr` (or `en`; a page number from 1
//! may follow). Needs a Wayland or X11 display.

use std::process::ExitCode;

use manyui_desktop::manyui_core::{
    Choice, Document, DocumentError, IconLabels, InstrumentKind, Labels, Range, RangeRole,
    TraitValue, Widget,
};
use manyui_desktop::{run, AccessLabels, Application, Control, Input, Surface, WindowOptions};

/// The French labels of the golden screens, with a narrow no-break space
/// before the colon (MUI-049).
const FRENCH: Labels<'static> = Labels {
    unknown: "inconnu",
    not_provided: "absent",
    passed: "réussi",
    failed: "échoué",
    skipped: "ignoré",
    pending: "en attente",
    unavailable: "indisponible",
    warning: "Attention",
    caution: "à surveiller",
    critical: "critique",
    untrusted: "non vérifié",
    masked_field: "champ masqué",
    first_of_two: "1 sur 2",
    confirmation: "confirmation",
    empty: "vide",
    character: "caractère",
    characters: "caractères",
    cleared: "tout effacé",
    separator: "\u{202F}: ",
    ok: "OK",
    back: "Retour",
    key_ctrl: "Ctrl",
    key_shift: "Maj",
    key_alt: "Alt",
    key_delete: "Suppr",
    key_insert: "Inser",
    key_function: "F",
    copy: "Copier",
    cut: "Couper",
    paste: "Coller",
    menu_hints: "Entrée choisir, Échap fermer",
    menu_closed: "Menu fermé : l’écran a changé",
    regions: "Régions",
    status: "État",
    icons: IconLabels {
        folder: "dossier",
        file: "fichier",
        text: "texte",
        document: "document",
        image: "image",
        audio: "audio",
        video: "vidéo",
        archive: "archive",
        code: "code",
        executable: "exécutable",
        link: "lien",
        home: "dossier personnel",
        desktop: "bureau",
        downloads: "téléchargements",
        computer: "ordinateur",
        drive: "disque",
        removable: "disque amovible",
        network: "réseau",
        trash: "corbeille",
        unknown: "inconnu",
    },
};

/// The screen's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    French,
    English,
}

impl Language {
    fn parse(code: &str) -> Option<Self> {
        match code {
            "fr" => Some(Self::French),
            "en" => Some(Self::English),
            _ => None,
        }
    }

    fn pick(self, french: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::French => french,
            Self::English => english,
        }
    }
}

/// One instrument: its ID, kind, (name, text, display), ranges and traits.
fn instrument(
    id: &str,
    kind: InstrumentKind,
    (name, text, display): (&str, &str, Option<&str>),
    ranges: Vec<Range>,
    traits: Vec<(&str, TraitValue)>,
) -> Widget {
    Widget::Instrument {
        id: id.into(),
        kind,
        name: name.into(),
        text: text.into(),
        display: display.map(str::to_owned),
        ranges,
        traits: traits
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    }
}

fn range(from: f64, to: f64, role: RangeRole) -> Range {
    Range { from, to, role }
}

fn n(value: f64) -> TraitValue {
    TraitValue::Number(value)
}

fn t(text: &str) -> TraitValue {
    TraitValue::Text(text.into())
}

fn texts(items: &[&str]) -> TraitValue {
    TraitValue::Array(items.iter().map(|item| t(item)).collect())
}

/// The pages, each a list of instruments, in `language`: the golden
/// screens' instruments in their order, then the additions.
#[allow(clippy::too_many_lines)]
fn pages(language: Language) -> Vec<Vec<Widget>> {
    let l = |french, english| language.pick(french, english);
    let scale = || {
        vec![
            range(0.0, 6.0, RangeRole::Normal),
            range(6.0, 8.0, RangeRole::Warning),
            range(8.0, 10.0, RangeRole::Alarm),
        ]
    };
    let pressure = instrument(
        "pressure",
        InstrumentKind::Gauge,
        (
            l("Pression d’entrée", "Inlet pressure"),
            l("4,2 bar, normale", "4.2 bar, normal"),
            Some(l("4,2 bar", "4.2 bar")),
        ),
        scale(),
        vec![
            ("value", n(4.2)),
            ("max", n(10.0)),
            ("ticks", n(10.0)),
            ("lo", n(1.0)),
            ("hi", n(7.0)),
            ("hihi", n(9.0)),
            ("setpoint", n(5.0)),
        ],
    );
    let flow = instrument(
        "flow",
        InstrumentKind::Meter,
        (l("Débit", "Flow"), "38 m³/h", Some("38 m³/h")),
        Vec::new(),
        vec![("value", n(38.0)), ("max", n(60.0)), ("ticks", n(6.0))],
    );
    let speed = instrument(
        "speed",
        InstrumentKind::Gauge,
        (
            l("Vitesse", "Speed"),
            l("1 450 tr/min", "1,450 rpm"),
            Some(l("1 450 tr/min", "1,450 rpm")),
        ),
        vec![range(1600.0, 1800.0, RangeRole::Alarm)],
        vec![
            ("value", n(1450.0)),
            ("max", n(1800.0)),
            ("variant", t("semicircular")),
        ],
    );
    let level = instrument(
        "level",
        InstrumentKind::Tank,
        (
            l("Niveau", "Level"),
            l(
                "1,2 m (bas 0,5 m, haut 4,5 m)",
                "1.2 m (low 0.5 m, high 4.5 m)",
            ),
            Some(l("1,2 m", "1.2 m")),
        ),
        vec![
            range(0.0, 0.5, RangeRole::Alarm),
            range(4.5, 5.0, RangeRole::Warning),
        ],
        vec![
            ("value", n(1.2)),
            ("max", n(5.0)),
            ("lo", n(0.5)),
            ("hi", n(4.5)),
            ("markers", TraitValue::Array(vec![n(2.5)])),
        ],
    );
    let temperature = instrument(
        "temperature",
        InstrumentKind::Thermometer,
        (l("Température", "Temperature"), "62 °C", None),
        vec![range(80.0, 120.0, RangeRole::Warning)],
        vec![("value", n(62.0)), ("step", n(1.0))],
    );
    let tower = instrument(
        "tower",
        InstrumentKind::Stacklight,
        (
            l("Colonne lumineuse", "Stack light"),
            l("Défaut en cours, marche", "Fault active, running"),
            None,
        ),
        Vec::new(),
        vec![
            ("value", texts(&["blink", "off", "on"])),
            (
                "labels",
                match language {
                    Language::French => texts(&["Défaut", "Attention", "Marche"]),
                    Language::English => texts(&["Fault", "Warning", "Running"]),
                },
            ),
        ],
    );
    let pump = instrument(
        "pump",
        InstrumentKind::Led,
        (
            l("Pompe 1", "Pump 1"),
            l("En marche", "Running"),
            Some(l("Marche", "Running")),
        ),
        Vec::new(),
        vec![("value", TraitValue::Bool(true))],
    );
    let spare = instrument(
        "spare",
        InstrumentKind::Led,
        (
            l("Pompe 2", "Pump 2"),
            l("À l’arrêt", "Stopped"),
            Some(l("Arrêt", "Stopped")),
        ),
        Vec::new(),
        vec![("value", TraitValue::Bool(false)), ("shape", t("square"))],
    );
    let cells = instrument(
        "cells",
        InstrumentKind::Bargraph,
        (
            l("Charge des lignes", "Line load"),
            l("A 40 %, B 75 %, C 90 %", "A 40%, B 75%, C 90%"),
            None,
        ),
        vec![range(80.0, 100.0, RangeRole::Alarm)],
        vec![
            ("value", TraitValue::Array(vec![n(40.0), n(75.0), n(90.0)])),
            ("bars", texts(&["A", "B", "C"])),
            ("unit", t("%")),
        ],
    );
    let counter = instrument(
        "counter",
        InstrumentKind::Sevensegment,
        (
            l("Compteur", "Counter"),
            l("12 345,6 m³", "12,345.6 m³"),
            Some(l("12 345,6", "12,345.6")),
        ),
        Vec::new(),
        vec![("value", n(12345.6))],
    );
    let yield_tile = instrument(
        "yield",
        InstrumentKind::Kpitile,
        (
            l("Rendement", "Yield"),
            l(
                "92 %, 2 points au-dessus de l’objectif",
                "92%, 2 points above target",
            ),
            Some(l("92 %", "92%")),
        ),
        Vec::new(),
        vec![("value", n(92.0)), ("target", n(90.0))],
    );
    let valve = instrument(
        "valve",
        InstrumentKind::Fillslide,
        (l("Ouverture de vanne", "Valve opening"), "35 %", None),
        Vec::new(),
        vec![("value", n(35.0)), ("unit", t("%")), ("step", n(1.0))],
    );
    // Below its target: the difference is said with a minus sign (U+2212).
    let availability = instrument(
        "availability",
        InstrumentKind::Kpitile,
        (
            l("Disponibilité", "Availability"),
            l("Sous l’objectif", "Below target"),
            None,
        ),
        Vec::new(),
        vec![("value", n(87.0)), ("target", n(90.0)), ("unit", t("%"))],
    );
    // A tier without a label: drawn as its text equivalent in a box. The
    // French text has a narrow no-break space before its colon.
    let line2 = instrument(
        "line2",
        InstrumentKind::Stacklight,
        (
            l("Colonne ligne 2", "Line 2 stack light"),
            l("Défaut\u{202F}: allumé", "Fault: on"),
            None,
        ),
        Vec::new(),
        vec![
            ("labels", texts(&["Défaut", " ", "Marche"])),
            ("value", texts(&["on"])),
        ],
    );
    vec![
        vec![pressure, flow],
        vec![speed, level],
        vec![temperature, tower],
        vec![pump, spare, cells],
        vec![counter, yield_tile],
        vec![valve, availability, line2],
    ]
}

struct Plant {
    language: Language,
    page: usize,
    revision: u64,
}

impl Plant {
    fn pages(&self) -> Vec<Vec<Widget>> {
        pages(self.language)
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let language = self.language;
        let mut pages = self.pages();
        let count = pages.len();
        let page = self.page % count;
        let choice = |id: &str, label: &str| {
            Widget::Choice(Choice {
                id: id.into(),
                label: label.into(),
                enabled: true,
            })
        };
        let mut children = vec![
            choice("next", language.pick("Page suivante", "Next page")),
            choice("quit", language.pick("Quitter", "Quit")),
        ];
        children.append(&mut pages[page]);
        let title = format!(
            "{} ({}/{count})",
            language.pick("Station de pompage", "Pumping station"),
            page + 1
        );
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        };
        Ok(Document::new(format!("plant-{}", page + 1), title, root)?.with_revision(self.revision))
    }

    fn show(&mut self, surface: &mut Surface) -> Control {
        self.revision += 1;
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Plant {
    fn labels(&self) -> Labels<'_> {
        match self.language {
            Language::French => FRENCH,
            Language::English => Labels::english(),
        }
    }

    fn access_labels(&self) -> AccessLabels {
        match self.language {
            Language::French => AccessLabels::french(),
            Language::English => AccessLabels::english(),
        }
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        self.show(surface)
    }

    fn input(&mut self, surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => Control::Quit,
            Input::Select(select) => match select.choice_id.as_str() {
                "next" => {
                    self.page = (self.page + 1) % self.pages().len();
                    self.show(surface)
                }
                "quit" => Control::Quit,
                _ => Control::Continue,
            },
            _ => Control::Continue,
        }
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(language) = args.next().as_deref().and_then(Language::parse) else {
        eprintln!("usage: instruments fr|en [page]");
        return ExitCode::FAILURE;
    };
    let page = args
        .next()
        .and_then(|page| page.parse::<usize>().ok())
        .map_or(0, |page| page.saturating_sub(1));
    let options = WindowOptions {
        title: language
            .pick("Instruments ManyUI", "ManyUI instruments")
            .into(),
        product: Some("ManyUI".into()),
        // Names and texts here are the example's own: a character none of
        // the fonts draws is replaced, never refused.
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    let plant = Plant {
        language,
        page,
        revision: 0,
    };
    match run(options, plant) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("instruments: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_raster::{PixelRect, Role};
    use manyui_desktop::{PlatformError, PresentTarget, Presented, Theme};

    struct Screen;

    impl PresentTarget for Screen {
        fn present(
            &mut self,
            width: u32,
            height: u32,
            fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
        ) -> Result<(), PlatformError> {
            let mut buffer = vec![0; (width * height) as usize];
            fill(0, &mut buffer);
            Ok(())
        }
    }

    #[test]
    fn every_instrument_of_every_page_is_drawn_whole_in_the_window() {
        for language in [Language::French, Language::English] {
            let mut plant = Plant {
                language,
                page: 0,
                revision: 0,
            };
            let count = plant.pages().len();
            let mut seen = 0;
            let mut outside = Vec::new();
            for page in 0..count {
                plant.page = page;
                let mut surface =
                    Surface::new(Theme::default(), manyui_desktop::MissingGlyphs::Replace).unwrap();
                surface.resize(1024, 768, 1.0);
                assert_eq!(plant.show(&mut surface), Control::Continue);
                surface.draw(&plant.labels()).unwrap();
                assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
                let tree = surface.accessibility().unwrap();
                let instruments: Vec<_> = tree
                    .nodes()
                    .iter()
                    .filter(|node| node.role == Role::Instrument)
                    .collect();
                assert_eq!(instruments.len(), plant.pages()[page].len());
                for node in instruments {
                    let bounds = node.bounds.unwrap();
                    let bottom = i64::from(bounds.y) + i64::from(bounds.height);
                    println!(
                        "{language:?} page {} {}: bottom {bottom}",
                        page + 1,
                        node.key
                    );
                    if node.offscreen || bottom > 768 {
                        outside.push(format!("{language:?} page {}: {}", page + 1, node.key));
                    }
                    seen += 1;
                }
                let fallbacks = surface.shown_targets().unwrap().instrument_fallbacks();
                let expected: &[&str] = if page == count - 1 { &["line2"] } else { &[] };
                let ids: Vec<&str> = fallbacks.iter().map(|(id, _)| id.as_str()).collect();
                assert_eq!(ids, expected);
            }
            assert!(outside.is_empty(), "{outside:?}");
            assert_eq!(seen, 14);
        }
    }
}
