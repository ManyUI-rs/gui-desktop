// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Instruments (MUI-056) for assistive technology.
//!
//! `manyui-raster` gives an instrument's node its name, its value text
//! and the host's text equivalent ([`manyui_raster::Role::Instrument`]).
//! AccessKit's AT-SPI adapter (`accesskit_atspi_common` 0.21) passes on a
//! node's role, name, description and numeric value (the Value interface),
//! but neither the value text nor anything the drawing shows by shape: a
//! lamp on or off, the range the needle stands in, a bar's length. The
//! bridge reads those from the instrument of the document drawn
//! ([`Instruments`], kept with the frame) and gives AccessKit a role and,
//! in the name, what the drawing shows, in the host's language
//! ([`AccessLabels`]); the description is the host's text. Never a
//! colour: a range by its role, a lamp by its state, a tier by its label.
//!
//! What Orca 50.3 says decided this (nix/tests/orca-instruments.nix):
//! instruments take no focus, so they are read with flat review, which
//! says an object's name only (or, with a Value interface, its role and
//! number instead), and with the object navigator, which says the name,
//! the role, the Value number as Python writes it ("4.2" on a French
//! screen) and the description. So no number is given (no Value
//! interface, no bounds) and everything drawn is in the name, as drawn.
//!
//! The bridge works out no alarm: it says in which of the host's ranges
//! the value is drawn, as the scale shows it, and the host's text says
//! what the host derived.

use std::collections::HashMap;

use accesskit::Role as AkRole;
use manyui_core::{
    Document, InstrumentKind, Labels, NonFinite, Range, RangeRole, TraitValue, Widget,
};
use manyui_raster::{bargraph_texts, kpi_difference_text};

use super::AccessLabels;

/// The instruments of the document a frame was drawn from, by node key
/// (`widget:<id>`), and which of them the renderer drew as their text
/// equivalent instead ([`manyui_raster::Targets::instrument_fallbacks`]).
/// The surface keeps them with the frame and publishes them with its tree
/// ([`crate::Surface::instruments`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instruments {
    by_key: HashMap<String, Instrument>,
}

/// What the document says of one instrument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Instrument {
    kind: InstrumentKind,
    ranges: Vec<Range>,
    traits: Vec<(String, TraitValue)>,
    /// Drawn as its text equivalent in a box, not as an instrument.
    fallback: bool,
}

impl Instruments {
    /// The instruments of `document`, a frame of which was drawn with the
    /// instruments `fallbacks` (widget ID, kind) drawn as text instead.
    #[must_use]
    pub fn new(document: &Document, fallbacks: &[(String, InstrumentKind)]) -> Self {
        let by_key = document
            .entries()
            .into_iter()
            .filter_map(|entry| match entry.widget {
                Widget::Instrument {
                    id,
                    kind,
                    ranges,
                    traits,
                    ..
                } => Some((
                    format!("widget:{id}"),
                    Instrument {
                        kind: *kind,
                        ranges: ranges.clone(),
                        traits: traits.clone(),
                        fallback: fallbacks.iter().any(|(widget, _)| widget == id),
                    },
                )),
                _ => None,
            })
            .collect();
        Self { by_key }
    }

    /// No instrument.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    /// How many instruments.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// Whether the instrument of node `key` was drawn as its text
    /// equivalent; `None` for a key that is no instrument.
    #[must_use]
    pub fn is_fallback(&self, key: &str) -> Option<bool> {
        self.by_key.get(key).map(|instrument| instrument.fallback)
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Instrument> {
        self.by_key.get(key)
    }
}

/// What the bridge gives AccessKit for one instrument node.
#[derive(Debug, PartialEq)]
pub(crate) struct Mapped {
    pub role: AkRole,
    /// Said in the name, in order, after the instrument's name: what the
    /// drawing shows.
    pub named: Vec<String>,
    /// Said in the description, in order, before the host's text.
    pub said: Vec<String>,
    /// The raster's value text is kept as the node's value.
    pub value: bool,
}

/// How AccessKit is given an instrument node: `value` is the raster's
/// value text, `text` the host's text equivalent, `instrument` what the
/// document says of it (`None` when the host gave no [`Instruments`]).
pub(crate) fn map(
    value: Option<&str>,
    text: Option<&str>,
    instrument: Option<&Instrument>,
    labels: &AccessLabels,
) -> Mapped {
    let Some(instrument) = instrument else {
        // Without the document: a group, its value text said, unless the
        // host's text holds it already.
        let value_said =
            value.filter(|value| !text.is_some_and(|text| text.contains(value.trim())));
        return Mapped {
            role: AkRole::Group,
            named: Vec::new(),
            said: value_said.map(str::to_owned).into_iter().collect(),
            value: value.is_some(),
        };
    };
    if instrument.fallback {
        // Drawn as its name and text equivalent only: named with both, as
        // the box shows them. No description: Orca says a panel's
        // description twice, and its flat review says the name only.
        return Mapped {
            role: AkRole::Group,
            named: text.map(str::to_owned).into_iter().collect(),
            said: Vec::new(),
            value: false,
        };
    }
    let traits = &instrument.traits[..];
    let kind = instrument.kind;
    let role = match kind {
        InstrumentKind::Led | InstrumentKind::Stacklight | InstrumentKind::Bargraph => {
            AkRole::Image
        }
        _ => AkRole::Meter,
    };
    let mut named: Vec<String> = value.map(str::to_owned).into_iter().collect();
    match kind {
        InstrumentKind::Led => {
            let on = matches!(trait_value(traits, "value"), Some(TraitValue::Bool(true)));
            named.push((if on { &labels.on } else { &labels.off }).clone());
        }
        InstrumentKind::Stacklight => named.extend(tiers(traits, labels)),
        InstrumentKind::Bargraph => named.extend(bars(traits, labels)),
        InstrumentKind::Kpitile => named.extend(from_target(traits, labels)),
        _ => {}
    }
    if role == AkRole::Meter {
        let reading = reading(trait_value(traits, "value")).filter(|value| value.is_finite());
        if let Some(value) = reading {
            named.extend(ranges_holding(value, &instrument.ranges, labels));
        }
    }
    Mapped {
        role,
        named,
        said: Vec::new(),
        value: value.is_some(),
    }
}

/// The roles of the host's ranges the value is drawn in, each once, in
/// the document's order.
fn ranges_holding(value: f64, ranges: &[Range], labels: &AccessLabels) -> Vec<String> {
    let mut roles: Vec<RangeRole> = Vec::new();
    for range in ranges {
        if range.from <= value && value <= range.to && !roles.contains(&range.role) {
            roles.push(range.role);
        }
    }
    roles
        .into_iter()
        .map(|role| match role {
            RangeRole::Normal => labels.normal_range.clone(),
            RangeRole::Warning => labels.warning_range.clone(),
            RangeRole::Alarm => labels.alarm_range.clone(),
        })
        .collect()
}

/// A stack light's tiers, top first: each label and its state, as drawn
/// (a tier is drawn only when every tier has a label).
fn tiers(traits: &[(String, TraitValue)], labels: &AccessLabels) -> Vec<String> {
    let count = match trait_value(traits, "tiers") {
        Some(TraitValue::Array(tiers)) => tiers.len(),
        _ => 3,
    };
    let names = items(traits, "labels");
    let states = items(traits, "value");
    (0..count)
        .filter_map(|index| {
            let Some(TraitValue::Text(name)) = names.get(index) else {
                return None;
            };
            let state = match states.get(index) {
                Some(TraitValue::Text(state)) if state == "on" => &labels.on,
                Some(TraitValue::Text(state)) if state == "blink" => &labels.blinking,
                _ => &labels.off,
            };
            Some(format!("{name}{}{state}", labels.colon))
        })
        .collect()
}

/// A bar graph's bars: each name, when it has one, and value, as the
/// renderer writes them ([`bargraph_texts`]), joined with the host's
/// colon.
fn bars(traits: &[(String, TraitValue)], labels: &AccessLabels) -> Vec<String> {
    let joined = Labels {
        separator: &labels.colon,
        ..Labels::english()
    };
    bargraph_texts(traits, &joined)
}

/// A KPI tile's signed difference from its target, as the renderer writes
/// it ([`kpi_difference_text`]).
fn from_target(traits: &[(String, TraitValue)], labels: &AccessLabels) -> Option<String> {
    let difference = kpi_difference_text(traits)?;
    Some(format!(
        "{}{}{difference}",
        labels.from_target, labels.colon
    ))
}

fn trait_value<'t>(traits: &'t [(String, TraitValue)], name: &str) -> Option<&'t TraitValue> {
    traits
        .iter()
        .find(|(trait_name, _)| trait_name == name)
        .map(|(_, value)| value)
}

fn items<'t>(traits: &'t [(String, TraitValue)], name: &str) -> &'t [TraitValue] {
    match trait_value(traits, name) {
        Some(TraitValue::Array(items)) => items,
        _ => &[],
    }
}

/// A number, finite or an infinity; `None` for NaN or anything else.
fn reading(value: Option<&TraitValue>) -> Option<f64> {
    match value {
        Some(TraitValue::Number(value)) => Some(*value),
        Some(TraitValue::NonFinite(NonFinite::Inf)) => Some(f64::INFINITY),
        Some(TraitValue::NonFinite(NonFinite::NegInf)) => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use manyui_core::{InstrumentKind, TraitValue};
    use manyui_raster::instrument_value_text;

    fn traits(items: &[(&str, TraitValue)]) -> Vec<(String, TraitValue)> {
        items
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect()
    }

    #[test]
    fn numbers_are_written_as_the_renderer_writes_them() {
        let text = |kind, items: &[(&str, TraitValue)]| {
            instrument_value_text(kind, &traits(items), None).unwrap()
        };
        let gauge = InstrumentKind::Gauge;
        let step = ("step", TraitValue::Number(0.1));
        assert_eq!(
            text(gauge, &[("value", TraitValue::Number(4.2)), step]),
            "4.2"
        );
        assert_eq!(text(gauge, &[("value", TraitValue::Number(4.25))]), "4.25");
        assert_eq!(text(gauge, &[("value", TraitValue::Number(4.0))]), "4");
        assert_eq!(text(gauge, &[("value", TraitValue::Number(-0.0001))]), "0");
        assert_eq!(
            text(gauge, &[("value", TraitValue::Number(f64::INFINITY))]),
            "\u{2013}"
        );
        assert_eq!(
            text(
                InstrumentKind::Thermometer,
                &[("value", TraitValue::Number(21.0))]
            ),
            "21 \u{B0}C"
        );
        let unit = ("unit", TraitValue::Text("bar".into()));
        assert_eq!(
            text(gauge, &[("value", TraitValue::Number(3.0)), unit]),
            "3 bar"
        );
    }
}
