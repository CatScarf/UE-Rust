use crate::{FG, SCanvas};
use slate_core::{Color, Point, Rect, style::FStyleColors as Style};

#[derive(Clone, Copy)]
pub enum Icon {
    Camera,
    Light,
    Eye,
    Grid,
    Folder,
    Add,
    Remove,
    Copy,
    Back,
    Focus,
    Reset,
    Play,
    Panels,
    Expand,
    Search,
    Map,
    Box,
    Arrow,
    Move,
    Settings,
    Home,
    Terminal,
}

impl<A: Copy> SCanvas<A> {
    /// Draw a compact button with an optional caption and drop-down arrow.
    pub fn tool(&mut self, r: Rect, icon: Icon, title: &str, action: A, active: bool, menu: bool) {
        let saved = self.draw.clip;
        let mut clip = r;
        clip.clip(saved);
        if clip.width() == 0 || clip.height() == 0 {
            return;
        }
        self.draw.set_clip(clip);
        self.hit(r, action);
        let hover = clip.contains(self.pointer);
        if active || hover {
            let fill = match (active, hover) {
                (true, true) => Style::PRIMARY_HOVER,
                (true, _) => Style::PRIMARY,
                _ => Style::HOVER,
            };
            self.draw.rounded(r, fill, 4);
        }
        let center = r.min.y + r.height() / 2;
        let fg = if hover || active { 0xffffff } else { FG };
        let tint = match icon {
            Icon::Play | Icon::Add => Style::ACCENT_GREEN,
            Icon::Folder => 0x91b9d6,
            Icon::Map => 0xf2ac45,
            _ => fg,
        };
        let x = if title.is_empty() && !menu {
            r.min.x + r.width() / 2
        } else {
            r.min.x + 14
        };
        self.icon(x, center, icon, tint);
        if !title.is_empty() {
            self.draw.text(x + 13, center + 5, title, 14, fg);
        }
        if menu {
            let x = r.max.x - 10;
            self.draw.triangle(
                [
                    Point {
                        x: x - 4,
                        y: center - 1,
                    },
                    Point {
                        x: x + 4,
                        y: center - 1,
                    },
                    Point { x, y: center + 3 },
                ],
                fg,
            );
        }
        self.draw.set_clip(saved);
    }

    /// Draw small vector marks in the toolbar's local pixel grid.
    pub fn icon(&mut self, x: i32, y: i32, icon: Icon, c: Color) {
        let p = |dx, dy| Point {
            x: x + dx,
            y: y + dy,
        };
        let r = |l, t, u, b| Rect::new(x + l, y + t, x + u, y + b);
        let lines = |ui: &mut Self, vertices: &[(i32, i32)]| {
            for segment in vertices.windows(2) {
                let (a, b) = segment[0];
                let (u, v) = segment[1];
                ui.draw.line(x + a, y + b, x + u, y + v, c);
            }
        };
        match icon {
            Icon::Play => self.draw.triangle([p(-5, -8), p(8, 0), p(-5, 8)], c),
            Icon::Camera => {
                self.draw.rounded(r(-8, -5, 3, 6), c, 2);
                self.draw.triangle([p(2, 0), p(8, -5), p(8, 6)], c);
            }
            Icon::Folder => {
                self.draw.rounded(r(-8, -6, 0, 0), c, 2);
                self.draw.rounded(r(-8, -4, 8, 7), c, 2);
                self.draw.fill(r(-7, -2, 7, -1), Style::PANEL);
            }
            Icon::Light | Icon::Settings => {
                let settings = matches!(icon, Icon::Settings);
                self.draw.rounded(r(-4, -4, 5, 5), c, 4);
                if settings {
                    self.draw.rounded(r(-2, -2, 3, 3), Style::PANEL, 2);
                }
                for (dx, dy) in [
                    (1, 1),
                    (-1, 1),
                    (-1, -1),
                    (1, -1),
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                ] {
                    let m = if dx * dy == 0 { 8 } else { 6 };
                    let n = m - if settings { 4 } else { 2 };
                    self.draw
                        .line(x + dx * n, y + dy * n, x + dx * m, y + dy * m, c);
                }
            }
            Icon::Eye => {
                lines(
                    self,
                    &[
                        (-8, 0),
                        (-4, -4),
                        (0, -5),
                        (4, -4),
                        (8, 0),
                        (4, 4),
                        (0, 5),
                        (-4, 4),
                        (-8, 0),
                    ],
                );
                self.draw.rounded(r(-2, -2, 3, 3), c, 2);
            }
            Icon::Search => {
                lines(
                    self,
                    &[
                        (-6, -1),
                        (-5, -4),
                        (-2, -6),
                        (1, -6),
                        (4, -3),
                        (4, 0),
                        (1, 4),
                        (-2, 4),
                        (-5, 2),
                        (-6, -1),
                    ],
                );
                lines(self, &[(3, 3), (7, 7), (7, 6), (4, 3)]);
            }
            Icon::Grid => {
                for n in [-6, -2, 2, 6] {
                    self.draw.line(x + n, y - 6, x + n, y + 6, c);
                    self.draw.line(x - 6, y + n, x + 6, y + n, c);
                }
            }
            Icon::Copy | Icon::Panels => {
                if matches!(icon, Icon::Copy) {
                    lines(self, &[(-4, 3), (-7, 3), (-7, -7), (3, -7), (3, -4)]);
                    lines(self, &[(-3, -3), (7, -3), (7, 7), (-3, 7), (-3, -3)]);
                } else {
                    lines(self, &[(-7, -6), (7, -6), (7, 6), (-7, 6), (-7, -6)]);
                    self.draw.fill(r(2, -5, 6, 6), c);
                }
            }
            Icon::Focus | Icon::Expand => {
                for (i, j) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
                    lines(self, &[(3 * i, 7 * j), (7 * i, 7 * j), (7 * i, 3 * j)]);
                }
                if matches!(icon, Icon::Focus) {
                    self.draw.rounded(r(-3, -3, 4, 4), c, 3);
                }
            }
            Icon::Back => {
                lines(self, &[(-2, -6), (-8, 0), (-2, 6)]);
                self.draw.fill(r(-7, 0, 8, 2), c);
            }
            Icon::Reset => {
                lines(
                    self,
                    &[
                        (-6, -1),
                        (-3, -5),
                        (2, -6),
                        (6, -3),
                        (7, 1),
                        (4, 5),
                        (0, 6),
                        (-4, 5),
                        (-6, 3),
                    ],
                );
                self.draw.triangle([p(-8, -6), p(-8, 0), p(-2, 0)], c);
            }
            Icon::Remove => {
                self.draw.fill(r(-7, -6, 8, -4), c);
                self.draw.fill(r(-2, -8, 3, -6), c);
                lines(self, &[(-5, -3), (-4, 7), (4, 7), (5, -3)]);
                for i in [-2, 2] {
                    self.draw.fill(r(i, -2, i + 1, 5), c);
                }
            }
            Icon::Add => {
                self.draw.fill(r(-7, -1, 8, 2), c);
                self.draw.fill(r(-1, -7, 2, 8), c);
            }
            Icon::Box => {
                lines(
                    self,
                    &[(0, -8), (7, -4), (7, 4), (0, 8), (-7, 4), (-7, -4), (0, -8)],
                );
                lines(self, &[(-7, -4), (0, 0), (7, -4)]);
                lines(self, &[(0, 0), (0, 8)]);
            }
            Icon::Map => {
                lines(
                    self,
                    &[
                        (-8, -4),
                        (-3, -7),
                        (3, -4),
                        (8, -7),
                        (8, 4),
                        (3, 7),
                        (-3, 4),
                        (-8, 7),
                        (-8, -4),
                    ],
                );
                lines(self, &[(-3, -7), (-3, 4)]);
                lines(self, &[(3, -4), (3, 7)]);
            }
            Icon::Arrow => {
                self.draw.triangle([p(-5, -8), p(-4, 6), p(5, 0)], c);
                self.draw.line(x - 2, y - 1, x + 3, y + 7, c);
                self.draw.line(x - 1, y - 1, x + 4, y + 7, c);
            }
            Icon::Home => {
                lines(
                    self,
                    &[
                        (-6, 6),
                        (-6, -2),
                        (0, -7),
                        (6, -2),
                        (6, 6),
                        (2, 6),
                        (2, 1),
                        (-2, 1),
                        (-2, 6),
                        (-6, 6),
                    ],
                );
            }
            Icon::Terminal => {
                lines(self, &[(-7, -4), (-3, 0), (-7, 4)]);
                self.draw.fill(r(-1, 4, 7, 6), c);
            }
            Icon::Move => {
                for sign in [-1, 1] {
                    lines(
                        self,
                        &[
                            (0, 0),
                            (8 * sign, 0),
                            (5 * sign, -3),
                            (8 * sign, 0),
                            (5 * sign, 3),
                        ],
                    );
                    lines(
                        self,
                        &[
                            (0, 0),
                            (0, 8 * sign),
                            (-3, 5 * sign),
                            (0, 8 * sign),
                            (3, 5 * sign),
                        ],
                    );
                }
            }
        }
    }
}
