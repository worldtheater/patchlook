use crate::strings::tr;
use gpui_kit::{
    base::TestSupportExt,
    component::{
        ActiveTheme,
        diff::{Diff, DiffState},
        h_flex,
        scroll::{Scrollbar, ScrollbarMode, ScrollbarThumbStyle},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};

pub const DEFAULT_WIDTH: Pixels = px(28.);
const MIN_WIDTH: Pixels = px(22.);
const MAX_WIDTH: Pixels = px(96.);
const MIN_MARK_HEIGHT: Pixels = px(3.);

#[derive(Clone, Copy)]
struct ResizeOverview;

impl Render for ResizeOverview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub fn view(
    diff: Diff,
    state: &Entity<DiffState>,
    width: Pixels,
    resize: impl Fn(Pixels, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let overview = state.read(cx).overview();
    if overview.marks().is_empty() {
        return diff.size_full().into_any_element();
    }
    let rows = overview.row_count() as f32;
    let removed = cx.theme().red;
    let added = cx.theme().green;
    let foreground = cx.theme().muted_foreground;
    let thumb = |style: ScrollbarThumbStyle| {
        style
            .width(width - px(2.))
            .inset(px(1.))
            .radius(px(3.))
            .min_length(px(5.))
    };
    let scrollbar = Scrollbar::vertical(&overview)
        .id("diff-overview-scrollbar")
        .mode(ScrollbarMode::Always)
        .viewport_from_layout()
        .show_when_fitting(true)
        .styles(|styles| {
            styles
                .track(|track| track.width(width))
                .thumb(|style| thumb(style).bg(foreground.opacity(0.24)))
                .thumb_hover(|style| thumb(style).bg(foreground.opacity(0.38)))
                .thumb_active(|style| thumb(style).bg(foreground.opacity(0.48)))
        });
    let wheel_overview = overview.clone();
    let wheel_state = state.clone();
    h_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .child(diff.vertical_scrollbar(false).h_full().flex_1().min_w_0())
        .child(
            div()
                .id("diff-overview-resize")
                .test_support()
                .flex_none()
                .h_full()
                .w(px(4.))
                .cursor_col_resize()
                .bg(cx.theme().sidebar)
                .hover(|style| style.bg(foreground.opacity(0.28)))
                .role(accesskit::Role::Splitter)
                .on_drag(ResizeOverview, |drag, _, _, cx| cx.new(|_| *drag))
                .on_drag_move(move |event: &DragMoveEvent<ResizeOverview>, _, cx| {
                    let right = event.bounds.right() + width;
                    resize(
                        (right - event.event.position.x).clamp(MIN_WIDTH, MAX_WIDTH),
                        cx,
                    );
                }),
        )
        .child(
            div()
                .id("diff-overview")
                .test_support()
                .relative()
                .flex_none()
                .h_full()
                .w(width)
                .overflow_hidden()
                .bg(cx.theme().sidebar)
                .on_scroll_wheel(move |event, window, cx| {
                    let distance = -event.delta.pixel_delta(window.rem_size() * 1.5).y;
                    if !distance.is_zero() {
                        wheel_overview.scroll_by(distance);
                        wheel_state.update(cx, |_, cx| cx.notify());
                        cx.stop_propagation();
                    }
                })
                .child(scrollbar)
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .right(px(8.))
                        .top(px(1.))
                        .bottom(MIN_MARK_HEIGHT + px(1.))
                        .children(overview.marks().iter().enumerate().map(|(index, mark)| {
                            let state = state.clone();
                            let target = mark.target.clone();
                            let kind = match (mark.removed, mark.added) {
                                (true, true) => "modified",
                                (true, false) => "deleted",
                                _ => "added",
                            };
                            let label = format!("{} · {}", tr(kind), target.line());
                            h_flex()
                                .id(("diff-overview-mark", index))
                                .test_support()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(relative(mark.rows.start as f32 / rows))
                                .h(relative(mark.rows.len() as f32 / rows))
                                .min_h(MIN_MARK_HEIGHT)
                                .overflow_hidden()
                                .rounded(px(1.5))
                                .opacity(0.78)
                                .hover(|style| style.opacity(1.))
                                .occlude()
                                .cursor_pointer()
                                .role(accesskit::Role::Button)
                                .aria_label(label.clone())
                                .tooltip(move |window, cx| {
                                    Tooltip::new(label.clone()).build(window, cx)
                                })
                                .when(mark.removed, |bar| {
                                    bar.child(div().flex_1().h_full().bg(removed))
                                })
                                .when(mark.added, |bar| {
                                    bar.child(div().flex_1().h_full().bg(added))
                                })
                                .on_click(move |_, _, cx| {
                                    state.update(cx, |diff, cx| {
                                        diff.scroll_to_line(target.clone(), cx)
                                    });
                                })
                        })),
                ),
        )
        .into_any_element()
}
