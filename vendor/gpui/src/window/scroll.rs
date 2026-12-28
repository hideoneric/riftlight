//! Riftlight patch: reuse the last layout while a wheel animation or a
//! scrollbar drag is the only thing changing. Keep the original scene and
//! hitboxes so reversing direction never loses content at a clipped edge.

use super::*;
use crate::{ScrollHandle, SmoothScroll};

// Cover several quick wheel steps without recording an entire long page.
const OVERSCAN: Pixels = px(1536.);

pub(super) struct ScrollFrame {
    view: EntityId,
    animation: Rc<RefCell<SmoothScroll>>,
    offset: Rc<RefCell<Point<Pixels>>>,
    origin: Point<Pixels>,
    clip: ContentMask<Pixels>,
    travel: Range<Pixels>,
    first_hitbox: usize,
    hitboxes: Vec<Hitbox>,
    children: Range<usize>,
    /// The scrollbar thumb's drawing commands, and how far it moves per
    /// pixel of the offset.
    thumb: Option<(Range<usize>, f32)>,
    requested: bool,
}

impl ScrollFrame {
    fn mask(&self) -> ContentMask<Pixels> {
        let mut mask = self.clip.clone();
        mask.bounds.origin.y -= OVERSCAN;
        mask.bounds.size.height += OVERSCAN * 2.;
        mask
    }

    fn move_hitboxes(&self, frame: &mut Frame, delta: Point<Pixels>) {
        for (dest, source) in frame.hitboxes[self.first_hitbox..]
            .iter_mut()
            .zip(&self.hitboxes)
        {
            dest.bounds = source.bounds + delta;
            dest.content_mask.bounds =
                (source.content_mask.bounds + delta).intersect(&self.clip.bounds);
        }
    }
}

impl Window {
    /// During prepaint, restrict wheel replay to the rows a virtual list
    /// actually built. Pass the available interval in window coordinates.
    pub fn limit_scroll_replay(&mut self, rows: Range<Pixels>) {
        if let Some(scroll) = &mut self.scroll_frame {
            let bounds = scroll.clip.bounds;
            scroll.travel.start = scroll.travel.start.max(bounds.bottom() - rows.end);
            scroll.travel.end = scroll.travel.end.min(bounds.top() - rows.start);
        }
    }

    /// Paints the scrollbar thumb of the area that `handle` tracks, after
    /// the area itself. The thumb moves `ratio` pixels per pixel of the
    /// offset, also in frames that reuse the last layout.
    pub fn paint_scroll_thumb(
        &mut self,
        handle: &ScrollHandle,
        ratio: f32,
        f: impl FnOnce(&mut Self),
    ) {
        let start = self.next_frame.scene.len();
        f(self);
        let end = self.next_frame.scene.len();
        if let Some(scroll) = &mut self.scroll_frame
            && Rc::ptr_eq(&scroll.animation, &handle.smooth_scroll())
            && scroll.children.end <= start
        {
            scroll.thumb = Some((start..end, ratio));
        }
    }

    /// Moves the area that `handle` tracks to `offset` while its scrollbar
    /// is dragged. `view` is the view that draws the area. Call
    /// [`ScrollHandle::end_drag`] and notify `view` when the drag ends.
    pub fn drag_scroll(
        &mut self,
        handle: &ScrollHandle,
        offset: Point<Pixels>,
        view: EntityId,
        cx: &mut App,
    ) {
        handle.drag_to(offset);
        let dirty = self.invalidator.is_dirty();
        if let Some(scroll) = &mut self.scroll_frame
            && scroll.view == view
            && Rc::ptr_eq(&scroll.animation, &handle.smooth_scroll())
            && (scroll.requested || !dirty)
        {
            scroll.requested = true;
            self.invalidator.set_dirty(true);
        } else {
            cx.notify(view);
        }
    }

    pub(crate) fn scrolling(&self, animation: &Rc<RefCell<SmoothScroll>>) -> bool {
        self.scroll_frame
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(&s.animation, animation))
    }

    pub(crate) fn prepaint_scroll(
        &mut self,
        animation: &Rc<RefCell<SmoothScroll>>,
        offset: &Rc<RefCell<Point<Pixels>>>,
        f: impl FnOnce(&mut Self),
    ) {
        if self.scroll_frame.is_some() || !animation.borrow().moving() {
            return f(self);
        }
        let scroll = ScrollFrame {
            view: self.current_view(),
            animation: animation.clone(),
            offset: offset.clone(),
            origin: *offset.borrow(),
            clip: self.content_mask(),
            travel: -OVERSCAN..OVERSCAN,
            first_hitbox: self.next_frame.hitboxes.len(),
            hitboxes: Vec::new(),
            children: 0..0,
            thumb: None,
            requested: false,
        };
        self.content_mask_stack.push(scroll.mask());
        self.scroll_frame = Some(scroll);
        f(self);
        self.content_mask_stack.pop();
        let scroll = self.scroll_frame.as_mut().unwrap();
        scroll.hitboxes = self.next_frame.hitboxes[scroll.first_hitbox..].to_vec();
        scroll.move_hitboxes(&mut self.next_frame, Point::default());
    }

    pub(crate) fn paint_scroll(&mut self, f: impl FnOnce(&mut Self)) {
        let scroll = self.scroll_frame.as_ref().unwrap();
        self.content_mask_stack.push(scroll.mask());
        let start = self.next_frame.scene.len();
        // A hover highlight recorded here would move away with the row.
        // Restore hover styles on the final, stationary frame.
        let hovered = mem::take(&mut self.mouse_hit_test.hover_hitbox_count);
        f(self);
        self.mouse_hit_test.hover_hitbox_count = hovered;
        self.scroll_frame.as_mut().unwrap().children = start..self.next_frame.scene.len();
        self.content_mask_stack.pop();
    }

    pub(crate) fn request_scroll_frame(&self, view: EntityId) {
        self.on_next_frame(move |window, cx| {
            if let Some(scroll) = &mut window.scroll_frame
                && scroll.view == view
                && !window.invalidator.is_dirty()
            {
                scroll.requested = true;
                window.invalidator.set_dirty(true);
            } else {
                cx.notify(view);
            }
        });
    }

    pub(super) fn draw_scroll_frame(&mut self, cx: &mut App) -> bool {
        let Some(mut scroll) = self.scroll_frame.take() else {
            return false;
        };
        if scroll.requested
            && self.dirty_views.is_empty()
            && !self.refreshing
            && self.rendered_frame.deferred_draws.is_empty()
        {
            let mut offset = scroll.offset.borrow_mut();
            let mut animation = scroll.animation.borrow_mut();
            animation.advance(&mut offset);
            let delta = *offset - scroll.origin;
            if animation.moving() && delta.x.is_zero() && scroll.travel.contains(&delta.y) {
                let running = animation.running();
                drop(animation);
                drop(offset);
                scroll.requested = false;
                scroll.move_hitboxes(&mut self.rendered_frame, delta);
                self.mouse_hit_test = self.rendered_frame.hit_test(self.mouse_position);
                self.reset_cursor_style(cx);
                self.invalidator.set_dirty(false);
                // A drag asks for a frame when the mouse moves.
                if running {
                    self.request_scroll_frame(scroll.view);
                }
                self.scroll_frame = Some(scroll);
                self.clip_scroll_frame();
                self.needs_present.set(true);
                return true;
            }
        }
        self.next_frame.scene.clear();
        self.mark_view_dirty(scroll.view);
        false
    }

    pub(super) fn clip_scroll_frame(&mut self) {
        if let Some(scroll) = &self.scroll_frame {
            let delta = *scroll.offset.borrow() - scroll.origin;
            let scale = self.scale_factor();
            self.next_frame.scene.replay_scroll(
                &self.rendered_frame.scene,
                scroll.children.clone(),
                delta.scale(scale).map(|p| p.round()),
                scroll.thumb.clone().map(|(thumb, ratio)| {
                    (thumb, point(px(0.), delta.y * ratio).scale(scale))
                }),
                scroll.clip.bounds.scale(scale),
            );
        }
    }
}
