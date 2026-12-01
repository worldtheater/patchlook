use crate::{strings::tr, ui::icon_button};
use chrono::Datelike;
use gpui_kit::{
    assets::IconName,
    base::{SelectableText, TestSupportExt},
    component::{
        ActiveTheme, Sizable, WindowExt, clipboard::Clipboard, h_flex, tooltip::Tooltip, v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use patchlook::git::RepositoryDetails;
use std::path::PathBuf;

const DAYS_PER_WEEK: usize = 7;
const DAY_SIZE: f32 = 8.;
const DAY_GAP: f32 = 2.;
const MONTH_ROW_HEIGHT: f32 = 16.;
const MONTH_LABEL_WIDTH: f32 = 36.;

pub fn show(root: PathBuf, name: String, window: &mut Window, cx: &mut App) {
    let details = cx.new(|cx: &mut Context<DetailsView>| {
        let load_root = root.clone();
        let load = cx.background_spawn(async move { RepositoryDetails::load(&load_root) });
        let task = cx.spawn(async move |this, cx| {
            let result = load.await.map_err(|error| format!("{error:#}"));
            let _ = this.update(cx, |this, cx| {
                this.details = Some(result);
                cx.notify();
            });
        });
        DetailsView {
            root,
            details: None,
            _task: task,
        }
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(name.clone())
            .w(px(620.))
            .child(details.clone())
    });
}

struct DetailsView {
    root: PathBuf,
    details: Option<Result<RepositoryDetails, String>>,
    _task: Task<()>,
}

impl Render for DetailsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = self.root.clone();
        let path = root.to_string_lossy().into_owned();
        let panel =
            v_flex()
                .id("repository-details")
                .test_support()
                .text_sm()
                .gap_4()
                .pb_1()
                .child(
                    v_flex()
                        .gap_1()
                        .child(section_title("repository_path"))
                        .child(
                            h_flex()
                                .gap_2()
                                .w_full()
                                .min_w_0()
                                .child(div().flex_1().min_w_0().child(SelectableText::new(
                                    "repository-detail-path",
                                    path.clone(),
                                )))
                                .child(
                                    icon_button(
                                        "repository-open-folder",
                                        IconName::FolderOpen,
                                        "repository_open_folder",
                                    )
                                    .xsmall()
                                    .on_click(move |_, _, cx| cx.open_with_system(&root)),
                                )
                                .child(
                                    Clipboard::new("repository-copy-path")
                                        .value(path)
                                        .tooltip(tr("repository_copy_path"))
                                        .accessibility_label(tr("repository_copy_path")),
                                ),
                        ),
                );
        match &self.details {
            None => panel.child(secondary(tr("loading"), cx)),
            Some(Err(error)) => {
                panel.child(secondary(format!("{}: {error}", tr("load_failed")), cx))
            }
            Some(Ok(details)) => panel
                .child(remotes(details, cx))
                .child(activity(details, cx))
                .child(languages(details, cx)),
        }
    }
}

fn section_title(key: &str) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(tr(key))
}

fn secondary(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

fn section(cx: &App) -> Div {
    v_flex()
        .pt_3()
        .gap_2()
        .border_t_1()
        .border_color(cx.theme().border)
}

fn remotes(details: &RepositoryDetails, cx: &App) -> Div {
    section(cx)
        .child(section_title("repository_remotes"))
        .when(details.remotes.is_empty(), |section| {
            section.child(secondary(tr("repository_no_remotes"), cx))
        })
        .children(
            details
                .remotes
                .iter()
                .enumerate()
                .map(|(index, (name, urls))| {
                    let mut row = v_flex()
                        .id(("repository-remote", index))
                        .gap_1()
                        .child(div().child(name.clone()));
                    for (kind, entries) in [
                        ("repository_fetch_url", &urls.fetch),
                        ("repository_push_url", &urls.push),
                    ] {
                        let show_label = !urls.push.is_empty();
                        for (url_index, url) in entries.iter().enumerate() {
                            row = row.child(
                                h_flex()
                                    .min_w_0()
                                    .items_start()
                                    .gap_2()
                                    .when(show_label, |row| {
                                        row.child(secondary(tr(kind), cx).flex_none())
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(SelectableText::new(
                                                (kind, url_index),
                                                url.clone(),
                                            )),
                                    ),
                            );
                        }
                    }
                    row
                }),
        )
}

fn activity(details: &RepositoryDetails, cx: &App) -> Div {
    let total: u64 = details.activity.iter().map(|day| day.commits).sum();
    let theme = cx.theme();
    let colors = [0., 0.32, 0.53, 0.76, 1.]
        .map(|intensity| theme.border.blend(theme.green.opacity(intensity)));
    section(cx)
        .child(
            h_flex()
                .justify_between()
                .gap_2()
                .child(section_title("repository_activity"))
                .child(secondary(
                    tr("repository_activity_total").replace("{count}", &total.to_string()),
                    cx,
                )),
        )
        .child(secondary(tr("repository_activity_range"), cx))
        .child(activity_calendar(details, colors, cx))
        .child(
            h_flex()
                .justify_end()
                .gap_1()
                .child(secondary(tr("repository_activity_less"), cx))
                .children(colors.map(activity_square))
                .child(secondary(tr("repository_activity_more"), cx)),
        )
}

fn activity_calendar(details: &RepositoryDetails, colors: [Hsla; 5], cx: &App) -> impl IntoElement {
    let days = &details.activity;
    let leading = days[0].date.weekday().num_days_from_sunday() as usize;
    let weeks = (leading + days.len()).div_ceil(DAYS_PER_WEEK);
    let step = DAY_SIZE + DAY_GAP;
    let width = weeks as f32 * step - DAY_GAP;
    let month_names = tr("repository_activity_months").split(',');
    let weekday_names = tr("repository_activity_weekdays").split(',');
    h_flex()
        .gap_2()
        .items_start()
        .child(
            v_flex()
                .w(px(30.))
                .flex_none()
                .pt(px(MONTH_ROW_HEIGHT + step))
                .gap(px(DAY_SIZE + 2. * DAY_GAP))
                .children(
                    weekday_names.map(|label| h_flex().h(px(DAY_SIZE)).child(secondary(label, cx))),
                ),
        )
        .child(
            v_flex()
                .id("repository-activity-calendar")
                .test_support()
                .flex_none()
                .child(
                    div()
                        .relative()
                        .w(px(width))
                        .h(px(MONTH_ROW_HEIGHT))
                        .children(days.iter().enumerate().filter_map(|(index, day)| {
                            if day.date.day() != 1 {
                                return None;
                            }
                            let week = (leading + index) / DAYS_PER_WEEK;
                            let left = step * week as f32;
                            if left + MONTH_LABEL_WIDTH > width {
                                return None;
                            }
                            let label = month_names.clone().nth(day.date.month0() as usize)?;
                            Some(secondary(label, cx).absolute().left(px(left)).top_0())
                        })),
                )
                .child(h_flex().gap(px(DAY_GAP)).children((0..weeks).map(|week| {
                    v_flex()
                        .gap(px(DAY_GAP))
                        .children((0..DAYS_PER_WEEK).map(|weekday| {
                            let slot = week * DAYS_PER_WEEK + weekday;
                            let day = slot.checked_sub(leading).and_then(|index| days.get(index));
                            let Some(day) = day else {
                                return div().size(px(DAY_SIZE)).into_any_element();
                            };
                            let level = match day.commits {
                                0 => 0,
                                1 => 1,
                                2..=3 => 2,
                                4..=7 => 3,
                                _ => 4,
                            };
                            let label = format!(
                                "{}\n{}",
                                day.date,
                                tr("repository_activity_total")
                                    .replace("{count}", &day.commits.to_string())
                            );
                            activity_square(colors[level])
                                .id(("repository-activity-day", slot))
                                .tooltip(move |window, cx| {
                                    Tooltip::new(label.clone()).build(window, cx)
                                })
                                .into_any_element()
                        }))
                }))),
        )
}

fn activity_square(color: Hsla) -> Div {
    div()
        .size(px(DAY_SIZE))
        .flex_none()
        .rounded(px(2.))
        .bg(color)
}

fn languages(details: &RepositoryDetails, cx: &App) -> Div {
    let theme = cx.theme();
    let palette = [
        theme.blue,
        theme.yellow,
        theme.magenta,
        theme.green,
        theme.red,
    ];
    let total: u64 = details
        .languages
        .iter()
        .map(|language| language.bytes)
        .sum();
    let groups = details
        .languages
        .iter()
        .zip(palette)
        .map(|(language, color)| (language.name.as_str(), language.bytes, color))
        .chain((details.languages.len() > palette.len()).then(|| {
            let other = details.languages[palette.len()..]
                .iter()
                .map(|language| language.bytes)
                .sum();
            (
                tr("repository_other_languages"),
                other,
                theme.muted_foreground,
            )
        }))
        .collect::<Vec<_>>();
    section(cx)
        .child(section_title("repository_languages"))
        .child(secondary(tr("repository_language_basis"), cx))
        .when(groups.is_empty(), |section| {
            section.child(secondary(tr("repository_no_languages"), cx))
        })
        .when(!groups.is_empty(), |section| {
            section
                .child(
                    h_flex()
                        .w_full()
                        .h(px(6.))
                        .overflow_hidden()
                        .rounded_full()
                        .children(groups.iter().map(|(_, bytes, color)| {
                            div()
                                .h_full()
                                .flex_none()
                                .w(relative(*bytes as f32 / total as f32))
                                .bg(*color)
                        })),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .children(groups.iter().map(|(name, bytes, color)| {
                            h_flex()
                                .gap_2()
                                .child(div().size(px(8.)).rounded_full().bg(*color))
                                .child(div().flex_1().child((*name).to_owned()))
                                .child(secondary(
                                    format!("{:.1}%", 100. * *bytes as f64 / total as f64),
                                    cx,
                                ))
                        })),
                )
        })
}
