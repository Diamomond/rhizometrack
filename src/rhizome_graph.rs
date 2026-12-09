//! Draws the rhizome: a thick, wavy underground stem runs across the page.
//! Every category sprouts from a point on the stem like a rhizome shoot, and
//! thin roots hang below the stem. Tags grow as small twigs from their
//! category node. The nodes and the whole stem can be dragged with the mouse,
//! so the user can wiggle the graph into a nicer shape.
//!
//! The idea comes from Deleuze and Guattari: a rhizome has no single centre
//! and any point can connect to any other point.

use std::collections::HashMap;

use iced::widget::canvas::{self, Frame, Path};
use iced::{Color, Point, Rectangle, Renderer, Theme, Vector, mouse};

use crate::app::{AppColors, Message};

/// One tag of one category, with the time that was tracked with it.
#[derive(Clone)]
pub struct RhizomeTag {
    pub name: String,
    pub seconds: i64,
}

/// One node of the graph. This represents one category.
#[derive(Clone)]
pub struct RhizomeNode {
    pub name: String,
    pub xp: i64,
    pub level: i64,
    pub seconds: i64,
    pub seed: u64,
    /// The tags that were used in this category, sorted by time.
    pub tags: Vec<RhizomeTag>,
}

/// All the data that the drawing needs.
pub struct RhizomeScene {
    pub nodes: Vec<RhizomeNode>,
    pub overall_level: i64,
    pub colors: AppColors,
}

/// The canvas program that draws the rhizome graph.
pub struct RhizomeGraph {
    pub scene: RhizomeScene,
}

/// What the user is dragging right now.
#[derive(Clone, Copy)]
enum DragTarget {
    Node(u64),
    Stem,
}

/// The state of the canvas between frames.
///
/// It remembers where the user has dragged the nodes and the stem to.
#[derive(Default)]
pub struct GraphState {
    /// The target that the user is dragging right now.
    dragging: Option<DragTarget>,
    /// The drag offset of each node, keyed by its seed.
    offsets: HashMap<u64, Vector>,
    /// The offset of the whole stem.
    stem_offset: Vector,
    /// Where the stem was grabbed and the offset at that moment.
    stem_anchor: Option<(Point, Vector)>,
}

/// A stable fake random number between -1.0 and 1.0 for one seed value.
fn jitter(seed: u64, salt: f32) -> f32 {
    let raw = ((seed as f32 + 1.0) * 12.9898 + salt * 78.233).sin() * 43758.5453;
    let frac = raw - raw.floor();
    frac * 2.0 - 1.0
}

fn alpha(color: Color, factor: f32) -> Color {
    Color {
        a: (color.a * factor).clamp(0.0, 1.0),
        ..color
    }
}

fn distance(a: Point, b: Point) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Estimates the pixel width of a text.
///
/// iced has no way to measure text on a canvas. We need an estimate to
/// center text by hand and to give text a finite `max_width`.
fn estimate_text_width(content: &str, size: f32) -> f32 {
    // Average character width of common sans-serif fonts is about 0.55 of
    // the font size.
    content.chars().count() as f32 * size * 0.55
}

/// Returns the position of the text so that the text is centered on the
/// given X coordinate. The Y coordinate does not change.
fn centered_position(x: f32, y: f32, content: &str, size: f32) -> Point {
    Point::new(x - estimate_text_width(content, size) / 2.0, y)
}

/// One placed node of the graph, with all the points that the drawing needs.
struct Placed {
    seed: u64,
    /// The point on the stem where this branch starts.
    attach: Point,
    /// The position without the user's drag offset.
    default: Point,
    /// The current position (default + drag offset).
    position: Point,
    /// The two control points of the branch curve.
    c1: Point,
    c2: Point,
    /// The midpoint of the branch curve, where the bud sits.
    mid: Point,
    radius: f32,
    /// A value between 0.0 and 1.0 that shows how big the XP is.
    weight: f32,
    color: Color,
}

/// The full layout of one frame: the stem, the hub, and all nodes.
struct Layout {
    stem: Stem,
    hub: Point,
    hub_radius: f32,
    placed: Vec<Placed>,
}

/// The shape of the main stem, without any nodes.
#[derive(Clone, Copy)]
struct Stem {
    left: f32,
    right: f32,
    y: f32,
    wave: f32,
    /// The offset that the user drags the stem with.
    offset: Vector,
}

impl Stem {
    /// A point on the stem at a parameter between 0.0 (left) and 1.0 (right).
    /// The stem is a soft wavy line.
    fn point(&self, t: f32) -> Point {
        let x = self.left + (self.right - self.left) * t + self.offset.x;
        let y = self.y
            + (t * std::f32::consts::TAU * 1.35 + 0.9).sin() * self.wave
            + (t * std::f32::consts::TAU * 3.7 + 2.0).sin() * self.wave * 0.35
            + self.offset.y;
        Point::new(x, y)
    }
}

impl RhizomeGraph {
    /// Computes the position of every node for the current bounds.
    fn layout(&self, state: &GraphState, bounds: Rectangle) -> Layout {
        let stem = Stem {
            left: bounds.width * 0.06,
            right: bounds.width * 0.94,
            y: bounds.height * 0.44,
            wave: (bounds.height * 0.025).clamp(6.0, 14.0),
            offset: state.stem_offset,
        };
        let hub = stem.point(0.5);
        let hub_radius = (18.0 + 34.0 * (self.scene.overall_level.max(1) as f32).sqrt() / 10.0)
            .clamp(20.0, 64.0);

        let count = self.scene.nodes.len();
        let usable = bounds
            .width
            .min(bounds.height)
            .max(200.0)
            .min(bounds.width.max(200.0));
        let branch_base = usable * 0.30;

        let max_xp = self
            .scene
            .nodes
            .iter()
            .map(|node| node.xp)
            .max()
            .unwrap_or(0)
            .max(1) as f32;

        // Attachment parameters on the stem: spread evenly, but keep the
        // branches away from the hub so they do not overlap it.
        let mut attachments: Vec<f32> = (1..=count)
            .map(|k| k as f32 / (count as f32 + 1.0))
            .collect();
        for t in attachments.iter_mut() {
            if (*t - 0.5).abs() < 0.09 {
                *t = if *t < 0.5 { 0.41 } else { 0.59 };
            }
        }

        let mut placed = Vec::new();
        for (index, node) in self.scene.nodes.iter().enumerate() {
            let attach_t = attachments[index];
            let attach = stem.point(attach_t);

            // Alternate the direction: shoots go up, others go down.
            let side = if index % 2 == 0 { -1.0 } else { 1.0 };
            let length = branch_base * (0.55 + 0.25 * (jitter(node.seed, 5.0) + 1.0) / 2.0);
            let drift = jitter(node.seed, 6.6) * branch_base * 0.35;
            let default = Point::new(
                attach.x + drift,
                (attach.y + side * length).clamp(40.0, bounds.height - 60.0),
            );

            let offset = state.offsets.get(&node.seed).copied().unwrap_or_default();
            let position = Point::new(default.x + offset.x, default.y + offset.y);

            // The branch is a soft S-curve. Both control points stay on the
            // line between the stem and the node, so the branch always meets
            // the stem with a clean angle and never loops around.
            let span = distance(attach, position).max(1.0);
            let unit = Vector::new(
                (position.x - attach.x) / span,
                (position.y - attach.y) / span,
            );
            let normal = Vector::new(-unit.y, unit.x);
            let bend1 = jitter(node.seed, 8.9) * span * 0.10;
            let bend2 = jitter(node.seed, 9.7) * span * 0.10;
            let c1 = Point::new(
                attach.x + unit.x * span * 0.40 + normal.x * bend1,
                attach.y + unit.y * span * 0.40 + normal.y * bend1,
            );
            let c2 = Point::new(
                position.x - unit.x * span * 0.40 + normal.x * bend2,
                position.y - unit.y * span * 0.40 + normal.y * bend2,
            );
            let mid = Point::new(
                (attach.x + 3.0 * c1.x + 3.0 * c2.x + position.x) / 8.0,
                (attach.y + 3.0 * c1.y + 3.0 * c2.y + position.y) / 8.0,
            );

            let radius = 10.0 + 26.0 * (node.xp as f32 / max_xp).sqrt();
            let weight = 0.5 + 0.5 * (node.xp as f32 / max_xp);
            let color = Color {
                a: 0.35 + 0.65 * weight,
                ..self.scene.colors.primary
            };

            placed.push(Placed {
                seed: node.seed,
                attach,
                default,
                position,
                c1,
                c2,
                mid,
                radius,
                weight,
                color,
            });
        }

        Layout {
            stem,
            hub,
            hub_radius,
            placed,
        }
    }

    /// Finds the node that is under the given local cursor position.
    fn node_at<'a>(&self, layout: &'a Layout, point: Point) -> Option<&'a Placed> {
        // Test in reverse order so that nodes drawn last (on top) win.
        layout
            .placed
            .iter()
            .rev()
            .find(|node| distance(node.position, point) <= node.radius + 6.0)
    }

    /// Finds out whether the cursor is close enough to the stem to grab it.
    fn stem_hit(&self, layout: &Layout, point: Point) -> bool {
        (0..=80).any(|step| {
            let t = step as f32 / 80.0;
            distance(layout.stem.point(t), point) <= 14.0
        })
    }
}

impl canvas::Program<Message> for RhizomeGraph {
    type State = GraphState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let local = match cursor.position_in(bounds) {
            Some(position) => position,
            None => return None,
        };

        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let layout = self.layout(state, bounds);
                if let Some(node) = self.node_at(&layout, local) {
                    state.dragging = Some(DragTarget::Node(node.seed));
                    Some(canvas::Action::capture())
                } else if self.stem_hit(&layout, local) {
                    // Nodes win over the stem, so the stem can only be
                    // grabbed where no node sits.
                    state.dragging = Some(DragTarget::Stem);
                    state.stem_anchor = Some((local, state.stem_offset));
                    Some(canvas::Action::capture())
                } else {
                    None
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => match state.dragging {
                Some(DragTarget::Node(seed)) => {
                    if let Some(node) = layout_node(&self.layout(state, bounds), seed) {
                        state.offsets.insert(
                            seed,
                            Vector::new(
                                local.x - node.default.x,
                                local.y - node.default.y,
                            ),
                        );
                        return Some(canvas::Action::capture());
                    }
                    None
                }
                Some(DragTarget::Stem) => {
                    if let Some((anchor, start_offset)) = state.stem_anchor {
                        state.stem_offset = Vector::new(
                            start_offset.x + local.x - anchor.x,
                            start_offset.y + local.y - anchor.y,
                        );
                        return Some(canvas::Action::capture());
                    }
                    None
                }
                None => None,
            },
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.stem_anchor = None;
                if state.dragging.take().is_some() {
                    Some(canvas::Action::capture())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if let Some(local) = cursor.position_in(bounds) {
            let layout = self.layout(state, bounds);
            if self.node_at(&layout, local).is_some() || self.stem_hit(&layout, local) {
                return mouse::Interaction::Grab;
            }
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let colors = self.scene.colors;
        let layout = self.layout(state, bounds);

        // No background panel: this page shows only the rhizome itself.

        if self.scene.nodes.is_empty() {
            let content = "No categories yet. The rhizome is still sleeping.".to_string();
            let center = frame.center();
            frame.fill_text(canvas::Text {
                position: centered_position(center.x, center.y, &content, 18.0),
                max_width: estimate_text_width(&content, 18.0),
                content,
                color: colors.outline,
                size: 18.0.into(),
                ..canvas::Text::default()
            });
            return vec![frame.into_geometry()];
        }

        // Thin roots hang below the stem.
        for k in 0..9u32 {
            let t = 0.06 + 0.88 * k as f32 / 8.0;
            let start = layout.stem.point(t);
            let spread = jitter(k as u64, 11.3);
            let length = 14.0 + 10.0 * (jitter(k as u64, 12.8) + 1.0) / 2.0;
            let elbow = Point::new(
                start.x + spread * 10.0,
                start.y + length,
            );
            let tip = Point::new(
                elbow.x + spread * 12.0,
                elbow.y + length * 0.8,
            );
            let root = Path::new(|builder| {
                builder.move_to(start);
                builder.line_to(elbow);
                builder.line_to(tip);
            });
            frame.stroke(
                &root,
                canvas::Stroke::default()
                    .with_color(alpha(colors.primary, 0.35))
                    .with_width(1.3),
            );
        }

        // The main stem: a soft wavy line across the page.
        let stem_path = Path::new(|builder| {
            builder.move_to(layout.stem.point(0.0));
            for step in 1..=48 {
                builder.line_to(layout.stem.point(step as f32 / 48.0));
            }
        });
        frame.stroke(
            &stem_path,
            canvas::Stroke::default()
                .with_color(alpha(colors.primary, 0.75))
                .with_width(9.0),
        );
        frame.stroke(
            &stem_path,
            canvas::Stroke::default()
                .with_color(alpha(colors.on_surface, 0.12))
                .with_width(3.0),
        );

        // Branches, buds, and nodes.
        for item in &layout.placed {
            let branch = Path::new(|builder| {
                builder.move_to(item.attach);
                builder.bezier_curve_to(item.c1, item.c2, item.position);
            });
            let width = 1.5 + 6.5 * item.weight;
            frame.stroke(
                &branch,
                canvas::Stroke::default()
                    .with_color(alpha(item.color, 0.8))
                    .with_width(width),
            );

            // A small bud on every branch, like a growth node of a plant.
            let bud = 2.5 + 5.0 * item.weight;
            let bud_path = Path::circle(item.mid, bud);
            frame.fill(&bud_path, alpha(colors.secondary, 0.85));
            frame.stroke(
                &bud_path,
                canvas::Stroke::default()
                    .with_color(alpha(colors.on_surface, 0.5))
                    .with_width(1.0),
            );

            // Soft halo around the node.
            let halo = Path::circle(item.position, item.radius + 6.0);
            frame.fill(&halo, alpha(item.color, 0.18));

            let node_path = Path::circle(item.position, item.radius);
            frame.fill(&node_path, item.color);
            frame.stroke(
                &node_path,
                canvas::Stroke::default()
                    .with_color(alpha(colors.on_surface, 0.7))
                    .with_width(1.5),
            );

            let node = self
                .scene
                .nodes
                .iter()
                .find(|node| node.seed == item.seed);
            if let Some(node) = node {
                // Tags grow as small twigs from the node, in a fan that
                // points away from the stem. The twig length shows the time.
                let tag_count = node.tags.len() as f32;
                let max_tag_seconds = node
                    .tags
                    .iter()
                    .map(|tag| tag.seconds)
                    .max()
                    .unwrap_or(0)
                    .max(1) as f32;
                let base_angle =
                    (item.position.y - item.attach.y).atan2(item.position.x - item.attach.x);

                for (index, tag) in node.tags.iter().enumerate() {
                    let spread = (index as f32 - (tag_count - 1.0) / 2.0) * 0.55;
                    let angle = base_angle + spread;
                    let dir = Vector::new(angle.cos(), angle.sin());
                    let length = 14.0 + 22.0 * (tag.seconds as f32 / max_tag_seconds).sqrt();
                    let start = Point::new(
                        item.position.x + dir.x * (item.radius + 3.0),
                        item.position.y + dir.y * (item.radius + 3.0),
                    );
                    let end = Point::new(start.x + dir.x * length, start.y + dir.y * length);

                    let twig = Path::new(|builder| {
                        builder.move_to(start);
                        builder.line_to(end);
                    });
                    frame.stroke(
                        &twig,
                        canvas::Stroke::default()
                            .with_color(alpha(colors.tertiary, 0.7))
                            .with_width(1.2),
                    );

                    // A small leaf bud at the end of every twig.
                    let leaf = Path::circle(end, 2.5);
                    frame.fill(&leaf, alpha(colors.tertiary, 0.9));

                    // The tag name sits next to the leaf bud.
                    let label_width = estimate_text_width(&tag.name, 10.0);
                    let label_x = if dir.x >= 0.0 {
                        end.x + 5.0
                    } else {
                        end.x - label_width - 5.0
                    };
                    frame.fill_text(canvas::Text {
                        max_width: label_width,
                        content: tag.name.clone(),
                        position: Point::new(label_x, end.y - 5.0),
                        color: alpha(colors.on_surface, 0.8),
                        size: 10.0.into(),
                        ..canvas::Text::default()
                    });
                }

                let label = format!("{}  Lv {}", node.name, node.level);
                let position = centered_position(
                    item.position.x,
                    item.position.y + item.radius + 8.0,
                    &label,
                    14.0,
                );
                frame.fill_text(canvas::Text {
                    max_width: estimate_text_width(&label, 14.0),
                    content: label,
                    position,
                    color: colors.on_surface,
                    size: 14.0.into(),
                    ..canvas::Text::default()
                });
            }
        }

        // The main rhizome node on the stem.
        let hub_halo = Path::circle(layout.hub, layout.hub_radius + 10.0);
        frame.fill(&hub_halo, alpha(colors.primary, 0.15));
        let hub = Path::circle(layout.hub, layout.hub_radius);
        frame.fill(&hub, colors.primary);
        frame.stroke(
            &hub,
            canvas::Stroke::default()
                .with_color(alpha(colors.on_surface, 0.8))
                .with_width(2.0),
        );

        // Hub labels sit below the hub, like the labels of the other nodes.
        let hub_label = "The Rhizome".to_string();
        let hub_label_position = centered_position(
            layout.hub.x,
            layout.hub.y + layout.hub_radius + 8.0,
            &hub_label,
            15.0,
        );
        frame.fill_text(canvas::Text {
            max_width: estimate_text_width(&hub_label, 15.0),
            content: hub_label,
            position: hub_label_position,
            color: colors.on_surface,
            size: 15.0.into(),
            ..canvas::Text::default()
        });
        let hub_level = format!("Lv {}", self.scene.overall_level);
        let hub_level_position = centered_position(
            layout.hub.x,
            layout.hub.y + layout.hub_radius + 26.0,
            &hub_level,
            12.0,
        );
        frame.fill_text(canvas::Text {
            max_width: estimate_text_width(&hub_level, 12.0),
            content: hub_level,
            position: hub_level_position,
            color: colors.outline,
            size: 12.0.into(),
            ..canvas::Text::default()
        });

        vec![frame.into_geometry()]
    }
}

fn layout_node<'a>(layout: &'a Layout, seed: u64) -> Option<&'a Placed> {
    layout.placed.iter().find(|node| node.seed == seed)
}