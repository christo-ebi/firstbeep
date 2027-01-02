use firstbeep_core::mission::{Health, Param};

use crate::drawing::{Drawing, Tone};

/// Everything on a card, from top to bottom. What is empty is left out.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Face {
    pub title: String,
    /// Beside the title, such as the path of a parameter.
    pub sub: String,
    /// A word about the state, at the top right.
    pub chip: Option<(Tone, String)>,
    /// Large: a number and its unit, or a short text.
    pub value: Option<(String, String)>,
    /// Beside the value.
    pub note: String,
    pub body: Body,
    /// Names of the colours in the drawing.
    pub names: Vec<(Tone, String)>,
    /// Two short facts at the foot.
    pub foot: Vec<String>,
    /// What a click opens.
    pub opens: Option<Param>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Body {
    #[default]
    None,
    /// Why there is nothing to see yet.
    Nothing(String),
    Plot(Drawing),
    Lanes(Vec<Lane>),
    Rows(Vec<Row>),
}

/// A strip with a name. All strips of a card have the same time axis.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Lane {
    pub name: String,
    pub drawing: Drawing,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Row {
    pub name: String,
    /// Beside the name, in small letters.
    pub sub: String,
    pub spark: Option<Drawing>,
    /// Part of a bar that is filled, from 0 to 1.
    pub share: Option<f64>,
    pub value: String,
    pub note: String,
    pub tone: Tone,
    pub opens: Option<Param>,
}

impl Face {
    /// About one parameter, with its present value.
    pub fn of(param: Param, value: f64) -> Face {
        Face {
            title: param.name.into(),
            sub: param.path(),
            value: Some((param.number(value), if value.is_nan() { String::new() } else { param.eng.into() })),
            opens: Some(param),
            ..Face::default()
        }
    }

    pub fn nothing(mut self, why: impl Into<String>) -> Face {
        self.body = Body::Nothing(why.into());
        self
    }
}

pub(crate) fn health_chip(health: Health) -> Option<(Tone, String)> {
    Some((Tone::of(health), health.label().into()))
}
