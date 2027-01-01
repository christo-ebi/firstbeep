use firstbeep_core::format;
use firstbeep_core::ground::{Event, EventKind, Ground, SentCommand};
use firstbeep_core::mission::Subsystem;
use firstbeep_core::proto::Severity;

use super::is_marked;
use super::plot::Plot;
use crate::state::Marks;

/// Events so close together that they share a place. The most severe event of
/// the subsystems and the most severe check of the ground each show their symbol.
struct EventGroup {
    x: f64,
    subsystem: Option<Severity>,
    ground: Option<Severity>,
    count: usize,
}

impl EventGroup {
    fn add(&mut self, event: &Event) {
        let worst = if event.from_ground { &mut self.ground } else { &mut self.subsystem };
        *worst = (*worst).max(Some(event.severity));
        self.count += 1;
    }

    /// The most severe first, because the line below belongs to it.
    fn symbols(&self) -> Vec<EventKind> {
        let subsystem = self.subsystem.map(|level| EventKind { level, from_ground: false });
        let ground = self.ground.map(|level| EventKind { level, from_ground: true });
        let mut both: Vec<EventKind> = subsystem.into_iter().chain(ground).collect();
        both.sort_by_key(|kind| std::cmp::Reverse(kind.level));
        both
    }

    /// Room it takes to the right, in units of the text size.
    fn width(&self) -> f64 {
        let symbols = self.symbols().len();
        let count = if self.count > symbols { 0.7 } else { 0.0 };
        symbols as f64 + 0.4 + count
    }
}

impl Plot<'_> {
    /// Events in their own lane. Each kind has its own shape as well as colour.
    pub fn draw_events(&self, ground: &Ground, subsystems: &[Subsystem]) {
        if self.event_lane == 0.0 {
            return;
        }
        let mut groups: Vec<EventGroup> = vec![];
        let shown = ground.events.iter().filter(|e| self.time.contains(e.t) && is_marked(e, self.marks, subsystems));
        for event in shown {
            let x = self.x(event.t);
            match groups.last_mut().filter(|group| x - group.x < group.width() * self.em()) {
                Some(group) => group.add(event),
                None => {
                    let mut group = EventGroup { x, subsystem: None, ground: None, count: 0 };
                    group.add(event);
                    groups.push(group);
                }
            }
        }
        groups.iter().for_each(|group| self.draw_event_group(group));
    }

    fn draw_event_group(&self, group: &EventGroup) {
        let (c, em) = (self.canvas, self.em());
        let y = self.top - 0.75 * em;
        if let Some(worst) = group.subsystem.max(group.ground).filter(|worst| *worst >= Severity::Medium) {
            let colour = self.theme.severity(worst);
            let line = self.fade(y, self.bottom, &format!("{colour}90"), &format!("{colour}00"));
            c.set_stroke_style_canvas_gradient(&line);
            c.set_line_width(1.0);
            self.stroke_vertical(group.x, y + 0.45 * em, self.bottom);
        }
        let symbols = group.symbols();
        let mut x = group.x;
        for kind in &symbols {
            self.draw_event_symbol(*kind, x, y, 0.4 * em);
            x += em;
        }
        if group.count > symbols.len() {
            c.set_fill_style_str(&self.theme.ink2);
            self.text(&group.count.to_string(), x - 0.4 * em, y + 0.5);
        }
    }

    /// The shapes of [`event_symbol`](crate::components::event_symbol): octagon,
    /// triangle, ring and dot for subsystems, diamonds and a tick for ground checks.
    fn draw_event_symbol(&self, kind: EventKind, x: f64, y: f64, size: f64) {
        let c = self.canvas;
        let trace = |corners: &[(f64, f64)]| {
            c.begin_path();
            corners.iter().for_each(|(dx, dy)| c.line_to(x + dx * size, y + dy * size));
        };
        let polygon = |corners: &[(f64, f64)]| {
            trace(corners);
            c.close_path();
        };
        let diamond = |r: f64| polygon(&[(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)]);
        let colour = self.theme.severity(kind.level);
        c.set_fill_style_str(colour);
        c.set_stroke_style_str(colour);
        c.set_line_width(1.6);
        match (kind.from_ground, kind.level) {
            (false, Severity::High) => {
                let (a, b) = (1.05, 0.44);
                polygon(&[(-b, -a), (b, -a), (a, -b), (a, b), (b, a), (-b, a), (-a, b), (-a, -b)]);
                c.fill();
            }
            (false, Severity::Medium) => {
                polygon(&[(0.0, -1.1), (1.15, 0.9), (-1.15, 0.9)]);
                c.fill();
            }
            (false, Severity::Low) => {
                self.circle(x, y, size * 0.8);
                c.stroke();
            }
            (false, Severity::Info) => {
                self.circle(x, y, size * 0.5);
                c.fill();
            }
            (true, Severity::High) => {
                diamond(1.2);
                c.stroke();
                diamond(0.5);
                c.fill();
            }
            (true, Severity::Medium) => {
                diamond(1.2);
                c.stroke();
            }
            (true, Severity::Low | Severity::Info) => {
                trace(&[(-0.85, 0.05), (-0.25, 0.65), (0.9, -0.65)]);
                c.stroke();
            }
        }
    }

    /// Notes hang from the foot of the plot, clear of the command labels.
    pub fn draw_notes(&self, ground: &Ground, subsystems: &[Subsystem]) {
        let (c, em) = (self.canvas, self.em());
        let here = |subsystem: Option<Subsystem>| subsystem.is_none_or(|u| subsystems.contains(&u));
        for note in ground.notes.iter().filter(|n| self.time.contains(n.t) && here(n.subsystem)) {
            let x = self.x(note.t);
            c.set_stroke_style_str(&self.theme.ink2);
            c.set_line_width(1.0);
            self.dash(&[2.0, 3.0]);
            self.stroke_vertical(x, self.top, self.bottom);
            self.dash(&[]);
            let y = self.bottom - 0.9 * em;
            let left = self.label_box(x, y, self.text_width("Note") + 0.9 * em, 0.35 * em);
            c.set_fill_style_str(&self.theme.ink2);
            c.fill();
            c.set_fill_style_str(&self.theme.card);
            self.text("Note", left + 0.45 * em, y + 0.5);
        }
    }

    /// Commands, on every chart: a command to one subsystem can affect another. Those
    /// to other subsystems are drawn more quietly and name their subsystem.
    pub fn draw_commands(&self, ground: &Ground, subsystems: &[Subsystem]) {
        if !self.marks.shows(Marks::COMMANDS) {
            return;
        }
        let is_mixed = subsystems.iter().any(|subsystem| Some(subsystem) != subsystems.first());
        // Labels that are already drawn, as left and right edges. The chart's
        // own commands come first.
        let mut taken: Vec<(f64, f64)> = vec![];
        for own in [true, false] {
            let sent = ground.commands.iter().filter(|c| c.left_the_ground() && self.time.contains(c.t));
            for command in sent.filter(|c| subsystems.contains(&c.app.subsystem) == own) {
                self.draw_command(command, own, is_mixed || !own, &mut taken);
            }
        }
    }

    fn draw_command(&self, command: &SentCommand, own: bool, names_subsystem: bool, taken: &mut Vec<(f64, f64)>) {
        let (c, em, theme) = (self.canvas, self.em(), self.theme);
        let x = self.x(command.t);
        let y = self.top - self.event_lane - 1.1 * em;
        let strength = if own { "ff" } else { "70" };
        let line = self.fade(y, self.bottom, &format!("{}{strength}", theme.ink3), &format!("{}00", theme.ink3));
        c.set_stroke_style_canvas_gradient(&line);
        c.set_line_width(1.0);
        self.stroke_vertical(x, y, self.bottom);

        let name = if names_subsystem { command.app.subsystem.key } else { "TC" };
        let label = format!("{name} {}", command.count);
        let width = self.text_width(&label) + 0.95 * em;
        let left = self.label_box(x, y, width, 0.72 * em);
        if taken.iter().any(|(from, to)| left < to + 3.0 && left + width > from - 3.0) {
            return;
        }
        taken.push((left, left + width));
        c.set_fill_style_str(if own { &theme.raise } else { &theme.card });
        c.fill();
        c.set_stroke_style_str(if own { &theme.ink3 } else { &theme.grid });
        c.stroke();
        c.set_fill_style_str(if own { &theme.ink } else { &theme.ink3 });
        self.text(&label, left + 0.475 * em, y + 0.5);
    }

    /// The moment that a link points to.
    pub fn draw_moment(&self) {
        let Some(t) = self.moment.filter(|t| *t >= self.time.t0 && *t <= self.time.t1) else { return };
        let (c, em) = (self.canvas, self.em());
        let x = self.x(t);
        c.set_stroke_style_str(&self.theme.ink);
        c.set_line_width(1.5);
        self.stroke_vertical(x, self.top, self.bottom);
        let label = format::clock(t);
        let y = self.bottom - 0.2 * em;
        let left = self.label_box(x, y, self.text_width(&label) + em, 0.35 * em);
        c.set_fill_style_str(&self.theme.ink);
        c.fill();
        c.set_fill_style_str(&self.theme.card);
        self.text(&label, left + 0.5 * em, y + 0.5);
    }
}
