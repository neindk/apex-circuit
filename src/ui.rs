//! Menu, in-race HUD, pause overlay and results screen.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui::{ColorStop, LinearGradient, Pressed};
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

use crate::car::{Car, NITRO_CRITICAL_LEVEL, NITRO_MIN_ACTIVATION};
use crate::race::{
    GameState, Paused, RacePhase, RaceState, RestartRace, SfxEvent, fmt_time, ordinal,
};
use crate::track::{NUM_CARS, Track};
use crate::util::hex;
use crate::weather::Weather;

// Fonts are compiled into the binary (see `embedded_asset!` calls in main.rs).
const FONT_TITLE: &str = "embedded://asphalt_legend/fonts/RussoOne-Regular.ttf";
const FONT_UI: &str = "embedded://asphalt_legend/fonts/ChakraPetch-SemiBold.ttf";
const FONT_BOLD: &str = "embedded://asphalt_legend/fonts/ChakraPetch-Bold.ttf";

const MINI_CARS: [(&str, &str, bool); NUM_CARS] = [
    ("VIPER", "ff385c", false),
    ("BLAZE", "ff8a2a", false),
    ("NOVA", "a855ff", false),
    ("GHOST", "d7e0ee", false),
    ("TITAN", "ffd23f", false),
    ("YOU", "12d6f2", true),
];

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct HudRoot;

/// Full-screen lap-distance chooser shown after pressing START RACE.
#[derive(Component)]
struct LapSelectOverlay;

/// Lap count attached to one of the distance buttons.
#[derive(Component)]
struct LapChoice {
    laps: u32,
}

/// Top-centre HUD pill announcing rain or a wet track.
#[derive(Component)]
struct WeatherChip;

#[derive(Component)]
struct MenuButton {
    primary: bool,
}

#[derive(Component, Clone, Copy)]
enum Panel {
    Countdown,
    Banner,
    Pause,
    Finish,
}

#[derive(Component, Clone, Copy)]
enum HudTextKind {
    Position,
    PositionTotal,
    Lap,
    RaceTime,
    LapTime,
    BestLap,
    LastLap,
    Speed,
    NitroHint,
    Weather,
    Countdown,
    Banner,
    FinishHeadline,
    FinishSub,
    FinishCell { row: usize, col: usize },
}

#[derive(Component)]
struct HudText(HudTextKind);

#[derive(Component)]
struct NitroFill;

#[derive(Component)]
struct NitroLabel;

#[derive(Component)]
struct MiniDot {
    name: &'static str,
}

#[derive(Component)]
struct FinishRow(usize);

// ---------------------------------------------------------------------------
// Small UI helpers
// ---------------------------------------------------------------------------

fn cyan() -> Color {
    hex("28e0f5")
}
fn orange() -> Color {
    hex("ff9a45")
}
fn muted() -> Color {
    Color::srgb(0.64, 0.70, 0.84)
}
fn text_bright() -> Color {
    Color::srgb(0.95, 0.97, 1.0)
}
fn panel_bg() -> Color {
    Color::srgba(0.025, 0.035, 0.09, 0.78)
}
fn panel_border() -> Color {
    Color::srgba(0.45, 0.68, 0.95, 0.26)
}

fn tf(asset_server: &AssetServer, path: &'static str, size: f32) -> TextFont {
    TextFont::from_font_size(FontSize::Px(size)).with_font(asset_server.load(path))
}

fn shadow(y: f32, alpha: f32) -> TextShadow {
    TextShadow {
        offset: Vec2::new(0.0, y),
        color: Color::srgba(0.0, 0.0, 0.0, alpha),
    }
}

fn button_colors(primary: bool) -> (Color, Color) {
    if primary {
        (
            Color::srgba(0.045, 0.14, 0.27, 0.94),
            Color::srgba(0.16, 0.88, 0.96, 0.95),
        )
    } else {
        (
            Color::srgba(0.05, 0.065, 0.13, 0.82),
            Color::srgba(0.75, 0.82, 0.95, 0.35),
        )
    }
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    label: &str,
    width: f32,
    height: f32,
    font_size: f32,
    primary: bool,
) -> Entity {
    let (bg, border) = button_colors(primary);
    parent
        .spawn((
            Button,
            ActivateOnPress,
            Hovered::default(),
            MenuButton { primary },
            Node {
                width: px(width),
                height: px(height),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(px(2.0)),
                border_radius: BorderRadius::all(px(9.0)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label.to_string()),
                tf(asset_server, FONT_UI, font_size),
                TextColor(Color::WHITE),
                shadow(2.0, 0.5),
            ));
        })
        .id()
}

fn card_node(width: f32) -> Node {
    Node {
        width: px(width),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        padding: UiRect::all(px(32.0)),
        row_gap: px(12.0),
        border: UiRect::all(px(1.0)),
        border_radius: BorderRadius::all(px(18.0)),
        ..default()
    }
}

fn briefing_row(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    key: &str,
    desc: &str,
) {
    parent
        .spawn(Node {
            width: percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(key.to_string()),
                tf(asset_server, FONT_UI, 15.0),
                TextColor(orange()),
            ));
            row.spawn((
                Text::new(desc.to_string()),
                tf(asset_server, FONT_UI, 15.0),
                TextColor(text_bright()),
            ));
        });
}

// ---------------------------------------------------------------------------
// Button observers
// ---------------------------------------------------------------------------

fn on_start_race(
    _: On<Activate>,
    mut overlays: Query<&mut Node, With<LapSelectOverlay>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    for mut overlay in &mut overlays {
        overlay.display = Display::Flex;
    }
    sfx.write(SfxEvent::UiClick);
}

fn on_close_lap_select(
    _: On<Activate>,
    mut overlays: Query<&mut Node, With<LapSelectOverlay>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    for mut overlay in &mut overlays {
        overlay.display = Display::None;
    }
    sfx.write(SfxEvent::UiBack);
}

fn on_pick_laps(
    event: On<Activate>,
    choices: Query<&LapChoice>,
    mut race: ResMut<RaceState>,
    mut next: ResMut<NextState<GameState>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    let Ok(choice) = choices.get(event.entity) else {
        return;
    };
    race.total_laps = choice.laps;
    next.set(GameState::Racing);
    sfx.write(SfxEvent::UiClick);
}

fn lap_choice_from_keys(keys: &ButtonInput<KeyCode>) -> Option<u32> {
    if keys.just_pressed(KeyCode::Digit1) || keys.just_pressed(KeyCode::Numpad1) {
        Some(1)
    } else if keys.just_pressed(KeyCode::Digit3) || keys.just_pressed(KeyCode::Numpad3) {
        Some(3)
    } else if keys.just_pressed(KeyCode::Digit5) || keys.just_pressed(KeyCode::Numpad5) {
        Some(5)
    } else if keys.just_pressed(KeyCode::Digit0) || keys.just_pressed(KeyCode::Numpad0) {
        Some(10)
    } else {
        None
    }
}

fn on_quit(_: On<Activate>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}

fn on_resume(_: On<Activate>, mut paused: ResMut<Paused>, mut sfx: MessageWriter<SfxEvent>) {
    paused.0 = false;
    sfx.write(SfxEvent::UiClick);
}

fn on_restart(_: On<Activate>, mut restart: MessageWriter<RestartRace>) {
    restart.write(RestartRace);
}

fn on_main_menu(
    _: On<Activate>,
    mut next: ResMut<NextState<GameState>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    next.set(GameState::Menu);
    sfx.write(SfxEvent::UiBack);
}

// ---------------------------------------------------------------------------
// Main menu
// ---------------------------------------------------------------------------

pub fn setup_menu(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands
        .spawn((
            MenuRoot,
            Node {
                width: percent(100.0),
                height: percent(100.0),
                ..default()
            },
        ))
        .with_children(|root| {
            // Left-to-right dark gradient so the title reads over the 3D scene.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::new(Color::srgba(0.012, 0.018, 0.065, 0.96), percent(0.0)),
                    ColorStop::new(Color::srgba(0.012, 0.018, 0.065, 0.86), percent(30.0)),
                    ColorStop::new(Color::srgba(0.012, 0.018, 0.065, 0.34), percent(48.0)),
                    ColorStop::new(Color::srgba(0.012, 0.018, 0.065, 0.0), percent(66.0)),
                    ColorStop::new(Color::srgba(0.012, 0.018, 0.065, 0.16), percent(100.0)),
                ])),
            ));

            // Left content column: title, tagline and main actions.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                left: px(72.0),
                top: px(0.0),
                bottom: px(0.0),
                width: px(680.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                ..default()
            })
            .with_children(|col| {
                col.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(12.0),
                    margin: UiRect::bottom(px(2.0)),
                    ..default()
                })
                .with_children(|eyebrow| {
                    eyebrow.spawn((
                        Node {
                            width: px(46.0),
                            height: px(4.0),
                            ..default()
                        },
                        BackgroundColor(orange()),
                    ));
                    eyebrow.spawn((
                        Text::new("SUNSET GRAND PRIX  /  ROUND 01"),
                        tf(&asset_server, FONT_UI, 19.0),
                        TextColor(cyan()),
                    ));
                });

                col.spawn((
                    Text::new("APEX"),
                    tf(&asset_server, FONT_TITLE, 138.0),
                    TextColor(Color::WHITE),
                    TextShadow {
                        offset: Vec2::new(0.0, 6.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.55),
                    },
                    Node {
                        margin: UiRect {
                            top: px(-16.0),
                            ..default()
                        },
                        ..default()
                    },
                ));
                col.spawn((
                    Text::new("CIRCUIT"),
                    tf(&asset_server, FONT_TITLE, 110.0),
                    TextColor(orange()),
                    TextShadow {
                        offset: Vec2::new(0.0, 6.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.5),
                    },
                    Node {
                        margin: UiRect {
                            top: px(-28.0),
                            bottom: px(10.0),
                            ..default()
                        },
                        ..default()
                    },
                ));
                col.spawn((
                    Text::new("SIX CARS. ONE SUNSET. YOUR RACE."),
                    tf(&asset_server, FONT_TITLE, 25.0),
                    TextColor(text_bright()),
                ));
                col.spawn((
                    Text::new("A single-player arcade racer built in Rust."),
                    tf(&asset_server, FONT_UI, 18.0),
                    TextColor(muted()),
                    Node {
                        margin: UiRect::bottom(px(28.0)),
                        ..default()
                    },
                ));

                let start = spawn_button(col, &asset_server, "START RACE", 390.0, 64.0, 27.0, true);
                col.commands().entity(start).observe(on_start_race);
                col.spawn(Node {
                    height: px(12.0),
                    ..default()
                });
                let quit = spawn_button(col, &asset_server, "QUIT", 390.0, 54.0, 22.0, false);
                col.commands().entity(quit).observe(on_quit);
                col.spawn((
                    Text::new("ENTER  START RACE      ESC  QUIT"),
                    tf(&asset_server, FONT_UI, 15.0),
                    TextColor(Color::srgba(0.62, 0.70, 0.86, 0.85)),
                    Node {
                        margin: UiRect::top(px(18.0)),
                        ..default()
                    },
                ));
            });

            // Bottom-left credit.
            root.spawn((
                Text::new("APEX CIRCUIT  v0.1  /  RUST + BEVY"),
                tf(&asset_server, FONT_UI, 14.0),
                TextColor(Color::srgba(0.55, 0.63, 0.80, 0.8)),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(72.0),
                    bottom: px(26.0),
                    ..default()
                },
            ));

            // Bottom-right race briefing card.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(44.0),
                    top: px(32.0),
                    width: px(372.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(px(18.0)),
                    row_gap: px(4.0),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(16.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.022, 0.032, 0.085, 0.82)),
                BorderColor::all(panel_border()),
            ))
            .with_children(|card| {
                card.spawn(Node {
                    width: percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(px(4.0)),
                    ..default()
                })
                .with_children(|head| {
                    head.spawn((
                        Text::new("RACE BRIEFING"),
                        tf(&asset_server, FONT_TITLE, 21.0),
                        TextColor(cyan()),
                    ));
                    head.spawn((
                        Text::new("1-10 LAPS  /  6 CARS"),
                        tf(&asset_server, FONT_UI, 13.0),
                        TextColor(muted()),
                    ));
                });

                let rows = [
                    ("W / UP", "Accelerate"),
                    ("S / DOWN", "Brake / Reverse"),
                    ("A D / LEFT RIGHT", "Steer"),
                    ("SPACE", "Handbrake drift"),
                    ("SHIFT", "Nitro boost"),
                    ("C", "Toggle camera"),
                    ("R", "Reset to track"),
                    ("ESC", "Pause"),
                ];
                for (key, desc) in rows {
                    briefing_row(card, &asset_server, key, desc);
                }
                card.spawn((
                    Text::new("Nitro refills in 15s; drifting speeds it up. Hold SHIFT with at least 20% nitro to boost. Blue bottles +40%, rare yellow bottles refill fully; they respawn every lap."),
                    tf(&asset_server, FONT_UI, 13.5),
                    TextColor(muted()),
                    Node {
                        margin: UiRect::top(px(4.0)),
                        ..default()
                    },
                ));
            });

            // --- Race distance selector (opened by START RACE) --------------
            root.spawn((
                LapSelectOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: percent(100.0),
                    height: percent(100.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.008, 0.012, 0.045, 0.74)),
                ZIndex(100),
            ))
            .with_children(|overlay| {
                overlay
                    .spawn((
                        card_node(700.0),
                        BackgroundColor(Color::srgba(0.022, 0.032, 0.09, 1.0)),
                        BorderColor::all(panel_border()),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new("SELECT RACE DISTANCE"),
                            tf(&asset_server, FONT_TITLE, 42.0),
                            TextColor(Color::WHITE),
                            shadow(4.0, 0.5),
                        ));
                        card.spawn((
                            Text::new("How many laps around the sunset circuit?"),
                            tf(&asset_server, FONT_UI, 17.0),
                            TextColor(muted()),
                        ));
                        card.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: px(12.0),
                            margin: UiRect::top(px(10.0)),
                            ..default()
                        })
                        .with_children(|row| {
                            for (laps, label) in [
                                (1u32, "1 LAP"),
                                (3, "3 LAPS"),
                                (5, "5 LAPS"),
                                (10, "10 LAPS"),
                            ] {
                                let button = spawn_button(
                                    row,
                                    &asset_server,
                                    label,
                                    146.0,
                                    68.0,
                                    21.0,
                                    laps == 3,
                                );
                                row.commands()
                                    .entity(button)
                                    .insert(LapChoice { laps })
                                    .observe(on_pick_laps);
                            }
                        });
                        card.spawn((
                            Text::new("Longer races (5 or 10 laps) can bring rain showers. Wet puddles make the road slippery."),
                            tf(&asset_server, FONT_UI, 14.5),
                            TextColor(hex("9be8ff")),
                            Node {
                                margin: UiRect::top(px(10.0)),
                                ..default()
                            },
                        ));
                        card.spawn((
                            Text::new("1  ONE LAP      3  THREE LAPS      5  FIVE LAPS      0  TEN LAPS      ESC  BACK"),
                            tf(&asset_server, FONT_UI, 13.5),
                            TextColor(muted()),
                        ));
                        let back = spawn_button(card, &asset_server, "BACK", 190.0, 46.0, 19.0, false);
                        card.commands().entity(back).observe(on_close_lap_select);
                    });
            });
        });
}

fn menu_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut next: ResMut<NextState<GameState>>,
    mut exit: MessageWriter<AppExit>,
    mut sfx: MessageWriter<SfxEvent>,
    mut race: ResMut<RaceState>,
    mut overlays: Query<&mut Node, With<LapSelectOverlay>>,
) {
    let Some(mut overlay) = overlays.iter_mut().next() else {
        return;
    };
    if overlay.display != Display::None {
        // Lap-distance selector is open.
        let chosen = lap_choice_from_keys(&keys).or_else(|| {
            keys.just_pressed(KeyCode::Enter)
                .then_some(race.total_laps.clamp(1, 10))
        });
        if let Some(laps) = chosen {
            race.total_laps = laps;
            next.set(GameState::Racing);
            sfx.write(SfxEvent::UiClick);
        } else if keys.just_pressed(KeyCode::Escape) {
            overlay.display = Display::None;
            sfx.write(SfxEvent::UiBack);
        }
        return;
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        overlay.display = Display::Flex;
        sfx.write(SfxEvent::UiClick);
    }
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

// ---------------------------------------------------------------------------
// HUD construction
// ---------------------------------------------------------------------------

fn hud_label(asset_server: &AssetServer, text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text.to_string()),
        tf(asset_server, FONT_UI, size),
        TextColor(color),
    )
}

fn timing_row(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    label: &str,
    kind: HudTextKind,
    initial: &str,
    color: Color,
) {
    parent
        .spawn(Node {
            width: percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn(hud_label(asset_server, label, 14.0, muted()));
            row.spawn((
                Text::new(initial.to_string()),
                tf(asset_server, FONT_BOLD, 23.0),
                TextColor(color),
                HudText(kind),
            ));
        });
}

fn map_percent(pos: Vec3, track: &Track) -> (f32, f32) {
    let u =
        ((pos.x - track.bounds_min.x) / (track.bounds_max.x - track.bounds_min.x)).clamp(0.0, 1.0);
    let v =
        ((pos.z - track.bounds_min.y) / (track.bounds_max.y - track.bounds_min.y)).clamp(0.0, 1.0);
    (7.0 + u * 84.0, 14.0 + v * 78.0)
}

pub fn setup_hud(mut commands: Commands, asset_server: Res<AssetServer>, track: Res<Track>) {
    commands
        .spawn((
            HudRoot,
            Node {
                width: percent(100.0),
                height: percent(100.0),
                ..default()
            },
        ))
        .with_children(|root| {
            // --- Top-left: position, lap, race time -------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(32.0),
                    top: px(26.0),
                    padding: UiRect::axes(px(22.0), px(14.0)),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexEnd,
                    column_gap: px(26.0),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(14.0)),
                    ..default()
                },
                BackgroundColor(panel_bg()),
                BorderColor::all(panel_border()),
            ))
            .with_children(|panel| {
                // Position block.
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        ..default()
                    })
                    .with_children(|block| {
                        block.spawn(hud_label(&asset_server, "POSITION", 13.0, muted()));
                        block
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::FlexEnd,
                                column_gap: px(3.0),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn((
                                    Text::new("6"),
                                    tf(&asset_server, FONT_TITLE, 80.0),
                                    TextColor(Color::WHITE),
                                    shadow(4.0, 0.45),
                                    HudText(HudTextKind::Position),
                                ));
                                row.spawn((
                                    Text::new("/6"),
                                    tf(&asset_server, FONT_UI, 23.0),
                                    TextColor(muted()),
                                    Node {
                                        margin: UiRect::bottom(px(17.0)),
                                        ..default()
                                    },
                                    HudText(HudTextKind::PositionTotal),
                                ));
                            });
                    });
                // Lap block.
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        padding: UiRect::bottom(px(12.0)),
                        ..default()
                    })
                    .with_children(|block| {
                        block.spawn(hud_label(&asset_server, "LAP", 13.0, muted()));
                        block.spawn((
                            Text::new("1/3"),
                            tf(&asset_server, FONT_BOLD, 42.0),
                            TextColor(Color::WHITE),
                            HudText(HudTextKind::Lap),
                        ));
                    });
                // Race clock block.
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexStart,
                        padding: UiRect::bottom(px(12.0)),
                        ..default()
                    })
                    .with_children(|block| {
                        block.spawn(hud_label(&asset_server, "RACE TIME", 13.0, muted()));
                        block.spawn((
                            Text::new("00:00.00"),
                            tf(&asset_server, FONT_BOLD, 32.0),
                            TextColor(Color::WHITE),
                            HudText(HudTextKind::RaceTime),
                        ));
                    });
            });

            // --- Top-right: lap timings -------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(32.0),
                    top: px(26.0),
                    width: px(292.0),
                    padding: UiRect::all(px(16.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5.0),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(14.0)),
                    ..default()
                },
                BackgroundColor(panel_bg()),
                BorderColor::all(panel_border()),
            ))
            .with_children(|panel| {
                timing_row(panel, &asset_server, "LAP TIME", HudTextKind::LapTime, "00:00.00", Color::WHITE);
                timing_row(panel, &asset_server, "BEST LAP", HudTextKind::BestLap, "--:--.--", cyan());
                timing_row(panel, &asset_server, "LAST LAP", HudTextKind::LastLap, "--:--.--", text_bright());
            });

            // --- Bottom-right: speed ---------------------------------------
            root.spawn(Node {
                position_type: PositionType::Absolute,
                right: px(36.0),
                bottom: px(28.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(4.0),
                ..default()
            })
            .with_children(|panel| {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::FlexEnd,
                        column_gap: px(10.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Text::new("000"),
                            tf(&asset_server, FONT_TITLE, 98.0),
                            TextColor(Color::WHITE),
                            TextShadow {
                                offset: Vec2::new(0.0, 5.0),
                                color: Color::srgba(0.0, 0.0, 0.0, 0.55),
                            },
                            HudText(HudTextKind::Speed),
                        ));
                        row.spawn((
                            Text::new("KM/H"),
                            tf(&asset_server, FONT_UI, 22.0),
                            TextColor(orange()),
                            Node {
                                margin: UiRect {
                                    bottom: px(20.0),
                                    left: px(8.0),
                                    ..default()
                                },
                                ..default()
                            },
                        ));
                    });
            });

            // --- Bottom-left: nitrous / boost bar --------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(32.0),
                    bottom: px(44.0),
                    width: px(310.0),
                    padding: UiRect::axes(px(16.0), px(12.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(7.0),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(14.0)),
                    ..default()
                },
                BackgroundColor(panel_bg()),
                BorderColor::all(panel_border()),
            ))
            .with_children(|nitro| {
                nitro
                    .spawn(Node {
                        width: percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Text::new("NITRO"),
                            tf(&asset_server, FONT_UI, 16.0),
                            TextColor(cyan()),
                            NitroLabel,
                        ));
                        row.spawn((
                            Text::new("READY - HOLD SHIFT"),
                            tf(&asset_server, FONT_UI, 14.0),
                            TextColor(cyan()),
                            HudText(HudTextKind::NitroHint),
                        ));
                    });
                nitro
                    .spawn((
                        Node {
                            width: percent(100.0),
                            height: px(18.0),
                            border: UiRect::all(px(1.0)),
                            border_radius: BorderRadius::MAX,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.02, 0.03, 0.08, 0.85)),
                        BorderColor::all(Color::srgba(0.8, 0.9, 1.0, 0.32)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0.0),
                                top: px(0.0),
                                bottom: px(0.0),
                                width: percent(100.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(cyan()),
                            NitroFill,
                        ));
                        // Lock-out zone: the first 20% cannot start a nitro burn.
                        bar.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0.0),
                                top: px(0.0),
                                bottom: px(0.0),
                                width: percent(NITRO_MIN_ACTIVATION * 100.0),
                                border: UiRect::right(px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.30, 0.035, 0.04, 0.42)),
                            BorderColor::all(Color::srgba(1.0, 0.38, 0.32, 0.95)),
                        ));
                    });
            });

            // --- Left side, under the stats: mini-map -----------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(32.0),
                    top: px(162.0),
                    width: px(204.0),
                    height: px(172.0),
                    padding: UiRect::all(px(10.0)),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(14.0)),
                    ..default()
                },
                BackgroundColor(panel_bg()),
                BorderColor::all(panel_border()),
            ))
            .with_children(|panel| {
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        height: percent(100.0),
                        ..default()
                    })
                    .with_children(|map| {
                        map.spawn((
                            Text::new("CIRCUIT"),
                            tf(&asset_server, FONT_UI, 12.0),
                            TextColor(Color::srgba(0.62, 0.72, 0.9, 0.75)),
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(2.0),
                                top: px(0.0),
                                ..default()
                            },
                        ));

                        // Dotted track outline.
                        let step = (track.len() / 84).max(1);
                        for i in (0..track.len()).step_by(step) {
                            let (left, top) = map_percent(track.samples[i].pos, &track);
                            map.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: percent(left),
                                    top: percent(top),
                                    width: px(3.5),
                                    height: px(3.5),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.80, 0.90, 1.0, 0.42)),
                            ));
                        }

                        // Car markers, player spawned last so it sits on top.
                        for (name, color_hex, is_player) in MINI_CARS {
                            let size = if is_player { 11.0 } else { 8.0 };
                            let mut node = Node {
                                position_type: PositionType::Absolute,
                                left: percent(50.0),
                                top: percent(50.0),
                                width: px(size),
                                height: px(size),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            };
                            if is_player {
                                node.border = UiRect::all(px(1.5));
                            }
                            map.spawn((
                                node,
                                BackgroundColor(hex(color_hex)),
                                BorderColor::all(Color::WHITE),
                                MiniDot { name },
                            ));
                        }
                    });
            });

            // --- Weather chip (rain / wet track) ---------------------------
            root.spawn((
                WeatherChip,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    right: px(0.0),
                    top: px(26.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ))
            .with_children(|row| {
                row.spawn((
                    Node {
                        padding: UiRect::axes(px(16.0), px(8.0)),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(12.0)),
                        ..default()
                    },
                    BackgroundColor(panel_bg()),
                    BorderColor::all(Color::srgba(0.60, 0.85, 1.0, 0.50)),
                ))
                .with_children(|pill| {
                    pill.spawn((
                        Text::new(""),
                        tf(&asset_server, FONT_UI, 15.0),
                        TextColor(hex("9be8ff")),
                        HudText(HudTextKind::Weather),
                    ));
                });
            });

            // --- Controls strip ---------------------------------------------
            root.spawn((
                Text::new("WASD DRIVE  |  SPACE DRIFT  |  SHIFT NITRO  |  C CAMERA  |  R RESET  |  ESC PAUSE"),
                tf(&asset_server, FONT_UI, 12.5),
                TextColor(Color::srgba(0.9, 0.94, 1.0, 0.62)),
                TextShadow {
                    offset: Vec2::new(0.0, 2.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.6),
                },
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    right: px(0.0),
                    bottom: px(12.0),
                    ..default()
                },
            ));

            // --- Countdown big number ---------------------------------------
            root.spawn((
                Panel::Countdown,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    right: px(0.0),
                    top: percent(23.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new("3"),
                    tf(&asset_server, FONT_TITLE, 178.0),
                    TextColor(Color::WHITE),
                    TextShadow {
                        offset: Vec2::new(0.0, 8.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.55),
                    },
                    HudText(HudTextKind::Countdown),
                ));
            });

            // --- Banner (lap messages) --------------------------------------
            root.spawn((
                Panel::Banner,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    right: px(0.0),
                    top: percent(19.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|box_node| {
                box_node.spawn((
                    Text::new(""),
                    tf(&asset_server, FONT_TITLE, 54.0),
                    TextColor(orange()),
                    TextShadow {
                        offset: Vec2::new(0.0, 6.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.55),
                    },
                    HudText(HudTextKind::Banner),
                ));
            });

            // --- Pause overlay ----------------------------------------------
            root.spawn((
                Panel::Pause,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: percent(100.0),
                    height: percent(100.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.008, 0.012, 0.045, 0.72)),
            ))
            .with_children(|overlay| {
                overlay
                    .spawn((
                        card_node(460.0),
                        BackgroundColor(Color::srgba(0.03, 0.042, 0.115, 0.97)),
                        BorderColor::all(panel_border()),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new("PAUSED"),
                            tf(&asset_server, FONT_TITLE, 64.0),
                            TextColor(Color::WHITE),
                            shadow(5.0, 0.5),
                        ));
                        card.spawn((
                            Text::new("Take a breath. The sunset will wait."),
                            tf(&asset_server, FONT_UI, 18.0),
                            TextColor(muted()),
                            Node {
                                margin: UiRect::bottom(px(10.0)),
                                ..default()
                            },
                        ));
                        let resume = spawn_button(card, &asset_server, "RESUME", 330.0, 56.0, 23.0, true);
                        card.commands().entity(resume).observe(on_resume);
                        let restart = spawn_button(card, &asset_server, "RESTART RACE", 330.0, 50.0, 20.0, false);
                        card.commands().entity(restart).observe(on_restart);
                        let menu = spawn_button(card, &asset_server, "MAIN MENU", 330.0, 50.0, 20.0, false);
                        card.commands().entity(menu).observe(on_main_menu);
                        card.spawn((
                            Text::new("ESC  RESUME      R  RESTART      Q  MAIN MENU"),
                            tf(&asset_server, FONT_UI, 14.0),
                            TextColor(muted()),
                            Node {
                                margin: UiRect::top(px(8.0)),
                                ..default()
                            },
                        ));
                    });
            });

            // --- Finish / results overlay -----------------------------------
            root.spawn((
                Panel::Finish,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: percent(100.0),
                    height: percent(100.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.008, 0.012, 0.045, 0.80)),
            ))
            .with_children(|overlay| {
                overlay
                    .spawn((
                        Node {
                            width: px(840.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(px(30.0)),
                            row_gap: px(10.0),
                            border: UiRect::all(px(1.0)),
                            border_radius: BorderRadius::all(px(20.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.03, 0.042, 0.115, 0.97)),
                        BorderColor::all(panel_border()),
                    ))
                    .with_children(|card| {
                        card.spawn(Node {
                            width: percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|head| {
                            head.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::FlexStart,
                                ..default()
                            })
                            .with_children(|left| {
                                left.spawn(hud_label(&asset_server, "RACE COMPLETE", 18.0, orange()));
                                left.spawn((
                                    Text::new("1ST PLACE"),
                                    tf(&asset_server, FONT_TITLE, 64.0),
                                    TextColor(Color::WHITE),
                                    shadow(5.0, 0.5),
                                    HudText(HudTextKind::FinishHeadline),
                                ));
                            });
                            head.spawn((
                                Text::new("TOTAL 00:00.00   /   BEST LAP 00:00.00"),
                                tf(&asset_server, FONT_UI, 17.0),
                                TextColor(muted()),
                                Node {
                                    margin: UiRect::bottom(px(8.0)),
                                    ..default()
                                },
                                HudText(HudTextKind::FinishSub),
                            ));
                        });

                        card.spawn((
                            Node {
                                width: percent(100.0),
                                height: px(1.0),
                                margin: UiRect::vertical(px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                        ));

                        // Column headers.
                        card.spawn(Node {
                            width: percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(10.0)),
                            ..default()
                        })
                        .with_children(|header| {
                            for (label, width, right) in [
                                ("POS", 10.0, false),
                                ("DRIVER", 32.0, false),
                                ("BEST LAP", 26.0, false),
                                ("TIME", 32.0, true),
                            ] {
                                let mut text = header.spawn((
                                    Text::new(label),
                                    tf(&asset_server, FONT_UI, 14.0),
                                    TextColor(muted()),
                                    Node {
                                        width: percent(width),
                                        ..default()
                                    },
                                ));
                                if right {
                                    text.insert(TextLayout::justify(Justify::Right));
                                }
                            }
                        });

                        // Six static result rows updated in place.
                        for row_index in 0..NUM_CARS {
                            card.spawn((
                                FinishRow(row_index),
                                Node {
                                    width: percent(100.0),
                                    height: px(38.0),
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::horizontal(px(10.0)),
                                    border_radius: BorderRadius::all(px(7.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                            ))
                            .with_children(|row| {
                                for (col, width, font_size, right) in [
                                    (0usize, 10.0f32, 20.0f32, false),
                                    (1, 32.0, 20.0, false),
                                    (2, 26.0, 18.0, false),
                                    (3, 32.0, 20.0, true),
                                ] {
                                    let color = match col {
                                        0 => orange(),
                                        2 => muted(),
                                        _ => Color::WHITE,
                                    };
                                    let font = if col == 2 { FONT_UI } else { FONT_BOLD };
                                    let mut text = row.spawn((
                                        Text::new(""),
                                        tf(&asset_server, font, font_size),
                                        TextColor(color),
                                        Node {
                                            width: percent(width),
                                            ..default()
                                        },
                                        HudText(HudTextKind::FinishCell { row: row_index, col }),
                                    ));
                                    if right {
                                        text.insert(TextLayout::justify(Justify::Right));
                                    }
                                }
                            });
                        }

                        card.spawn(Node {
                            height: px(6.0),
                            ..default()
                        });

                        card.spawn(Node {
                            width: percent(100.0),
                            justify_content: JustifyContent::Center,
                            column_gap: px(16.0),
                            ..default()
                        })
                        .with_children(|actions| {
                            let again = spawn_button(actions, &asset_server, "RACE AGAIN", 310.0, 56.0, 23.0, true);
                            actions.commands().entity(again).observe(on_restart);
                            let menu = spawn_button(actions, &asset_server, "MAIN MENU", 310.0, 56.0, 23.0, false);
                            actions.commands().entity(menu).observe(on_main_menu);
                        });
                        card.spawn((
                            Text::new("ENTER  RACE AGAIN      ESC  MAIN MENU"),
                            tf(&asset_server, FONT_UI, 14.0),
                            TextColor(muted()),
                            Node {
                                align_self: AlignSelf::Center,
                                margin: UiRect::top(px(2.0)),
                                ..default()
                            },
                        ));
                    });
            });
        });
}

fn cleanup_menu(mut commands: Commands, query: Query<Entity, With<MenuRoot>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

fn cleanup_hud(mut commands: Commands, query: Query<Entity, With<HudRoot>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

// ---------------------------------------------------------------------------
// Runtime UI systems
// ---------------------------------------------------------------------------

fn button_style(
    mut buttons: Query<(
        &Hovered,
        Has<Pressed>,
        &MenuButton,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    for (hovered, pressed, kind, mut bg, mut border) in &mut buttons {
        let (normal_bg, normal_border) = button_colors(kind.primary);
        let (new_bg, new_border) = if pressed {
            (Color::srgb(0.85, 0.38, 0.12), Color::WHITE)
        } else if hovered.get() {
            if kind.primary {
                (Color::srgb(0.04, 0.50, 0.64), Color::WHITE)
            } else {
                (Color::srgba(0.16, 0.22, 0.42, 0.95), Color::WHITE)
            }
        } else {
            (normal_bg, normal_border)
        };
        bg.0 = new_bg;
        *border = BorderColor::all(new_border);
    }
}

fn race_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    race: Res<RaceState>,
    mut paused: ResMut<Paused>,
    mut next: ResMut<NextState<GameState>>,
    mut restart: MessageWriter<RestartRace>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    if race.phase == RacePhase::Finished {
        if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyR) {
            restart.write(RestartRace);
        }
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyQ) {
            next.set(GameState::Menu);
            sfx.write(SfxEvent::UiBack);
        }
    } else if paused.0 {
        if keys.just_pressed(KeyCode::Escape) {
            paused.0 = false;
            sfx.write(SfxEvent::UiClick);
        }
        if keys.just_pressed(KeyCode::KeyR) {
            restart.write(RestartRace);
        }
        if keys.just_pressed(KeyCode::KeyQ) {
            next.set(GameState::Menu);
            sfx.write(SfxEvent::UiBack);
        }
    } else if keys.just_pressed(KeyCode::Escape) {
        paused.0 = true;
        sfx.write(SfxEvent::UiBack);
    }
}

/// Low-nitro warning colour: flashing red below the 20% activation floor,
/// then solid red at or below 10%.
fn low_nitro_color(nitro: f32, elapsed: f32) -> Option<Color> {
    if nitro <= NITRO_CRITICAL_LEVEL {
        Some(hex("ff3b30"))
    } else if nitro < NITRO_MIN_ACTIVATION {
        if (elapsed * 9.0).sin() > 0.0 {
            Some(hex("ff3b30"))
        } else {
            Some(hex("7a1c17"))
        }
    } else {
        None
    }
}

fn hud_text_update(
    time: Res<Time>,
    race: Res<RaceState>,
    weather: Res<Weather>,
    cars: Query<&Car>,
    mut texts: Query<(&mut Text, &HudText, &mut TextColor)>,
) {
    let Some(player) = cars.iter().find(|c| c.is_player) else {
        return;
    };
    let elapsed = time.elapsed_secs();
    let total_laps = race.total_laps.max(1);
    let mut sorted: Vec<&Car> = cars.iter().collect();
    sorted.sort_by_key(|c| c.place);

    for (mut text, hud, mut color) in &mut texts {
        let new_value = match hud.0 {
            HudTextKind::Position => player.place.to_string(),
            HudTextKind::PositionTotal => format!("/{}", NUM_CARS),
            HudTextKind::Lap => {
                format!("{}/{}", (player.laps_done + 1).min(total_laps), total_laps)
            }
            HudTextKind::RaceTime => fmt_time(race.race_time),
            HudTextKind::LapTime => match race.phase {
                RacePhase::Countdown => "00:00.00".to_string(),
                RacePhase::Racing => fmt_time(race.race_time - player.lap_start_time),
                RacePhase::Finished => fmt_time(player.last_lap),
            },
            HudTextKind::BestLap => player
                .best_lap
                .map(fmt_time)
                .unwrap_or_else(|| "--:--.--".to_string()),
            HudTextKind::LastLap => {
                if player.last_lap > 0.0 {
                    fmt_time(player.last_lap)
                } else {
                    "--:--.--".to_string()
                }
            }
            HudTextKind::Speed => {
                let kmh = (player.speed.max(0.0) * 3.6).round().min(999.0) as i32;
                format!("{kmh:03}")
            }
            HudTextKind::NitroHint => {
                if player.boosting {
                    let left = player.nitro_time_left();
                    if player.boost_ending() {
                        format!("BOOST ENDING {left:.1}s")
                    } else {
                        format!("BOOSTING {left:.1}s")
                    }
                } else if player.nitro >= NITRO_MIN_ACTIVATION {
                    "READY - HOLD SHIFT".to_string()
                } else {
                    format!("REFILLING {:.0}s", player.nitro_refill_seconds())
                }
            }
            HudTextKind::Weather => {
                if weather.raining {
                    format!("RAIN  {:.0}s", weather.rain_remaining)
                } else if weather.puddles_active {
                    "WET TRACK - SLIPPERY PUDDLES".to_string()
                } else {
                    String::new()
                }
            }
            HudTextKind::Countdown => match race.phase {
                RacePhase::Countdown => {
                    format!("{}", (race.countdown.ceil() as i32).clamp(1, 3))
                }
                RacePhase::Racing if race.go_timer > 0.0 => "GO!".to_string(),
                _ => String::new(),
            },
            HudTextKind::Banner => {
                if race.banner_timer > 0.0 {
                    race.banner_text.clone()
                } else {
                    String::new()
                }
            }
            HudTextKind::FinishHeadline => match race.finish_position {
                Some(pos) => format!("{}{} PLACE", pos, ordinal(pos)),
                None => String::new(),
            },
            HudTextKind::FinishSub => {
                let total = player.finish_time.unwrap_or(race.race_time);
                let best = player
                    .best_lap
                    .map(fmt_time)
                    .unwrap_or_else(|| "--:--.--".to_string());
                format!("TOTAL {}   /   BEST LAP {}", fmt_time(total), best)
            }
            HudTextKind::FinishCell { row, col } => match sorted.get(row) {
                Some(car) => match col {
                    0 => car.place.to_string(),
                    1 => car.name.to_string(),
                    2 => car
                        .best_lap
                        .map(fmt_time)
                        .unwrap_or_else(|| "--:--.--".to_string()),
                    _ => match car.finish_time {
                        Some(t) => fmt_time(t),
                        None => {
                            format!("LAP {}/{}", (car.laps_done + 1).min(total_laps), total_laps)
                        }
                    },
                },
                None => String::new(),
            },
        };

        if text.0 != new_value {
            text.0 = new_value;
        }
        if matches!(hud.0, HudTextKind::NitroHint) {
            color.0 = low_nitro_color(player.nitro, elapsed).unwrap_or_else(|| {
                if player.boosting {
                    hex("ffb347")
                } else {
                    cyan()
                }
            });
        }
    }
}

fn hud_panels_update(
    race: Res<RaceState>,
    paused: Res<Paused>,
    mut panels: Query<(&mut Node, &Panel)>,
) {
    for (mut node, panel) in &mut panels {
        let show = match panel {
            Panel::Countdown => {
                race.phase == RacePhase::Countdown
                    || (race.phase == RacePhase::Racing && race.go_timer > 0.0)
            }
            Panel::Banner => {
                race.phase == RacePhase::Racing
                    && race.banner_timer > 0.0
                    && !race.banner_text.is_empty()
            }
            Panel::Pause => paused.0 && race.phase != RacePhase::Finished,
            Panel::Finish => race.phase == RacePhase::Finished,
        };
        node.display = if show { Display::Flex } else { Display::None };
    }
}

fn hud_weather_chip_update(weather: Res<Weather>, mut chips: Query<&mut Node, With<WeatherChip>>) {
    let show = weather.raining || weather.puddles_active;
    let next = if show { Display::Flex } else { Display::None };
    for mut node in &mut chips {
        if node.display != next {
            node.display = next;
        }
    }
}

fn hud_nitro_update(
    time: Res<Time>,
    cars: Query<&Car>,
    mut fills: Query<(&mut Node, &mut BackgroundColor), With<NitroFill>>,
    mut labels: Query<&mut TextColor, With<NitroLabel>>,
) {
    let Some(player) = cars.iter().find(|c| c.is_player) else {
        return;
    };
    let nitro = player.nitro.clamp(0.0, 1.0);
    let elapsed = time.elapsed_secs();
    let warning = low_nitro_color(nitro, elapsed);
    let width = percent(nitro * 100.0);
    let color = warning.unwrap_or_else(|| {
        if player.boosting {
            hex("ff9a45")
        } else if player.drifting {
            hex("3ad6f0")
        } else {
            cyan()
        }
    });
    for (mut node, mut bg) in &mut fills {
        node.width = width;
        bg.0 = color;
    }
    for mut label in &mut labels {
        label.0 = warning.unwrap_or_else(cyan);
    }
}

fn hud_minimap_update(
    track: Res<Track>,
    cars: Query<&Car>,
    mut dots: Query<(&mut Node, &MiniDot)>,
) {
    for (mut node, dot) in &mut dots {
        let Some(car) = cars.iter().find(|c| c.name == dot.name) else {
            continue;
        };
        let (left, top) = map_percent(car.pos, &track);
        node.left = percent(left);
        node.top = percent(top);
    }
}

fn finish_rows_update(
    race: Res<RaceState>,
    cars: Query<&Car>,
    mut rows: Query<(&mut BackgroundColor, &FinishRow)>,
) {
    if race.phase != RacePhase::Finished {
        return;
    }
    let mut sorted: Vec<&Car> = cars.iter().collect();
    sorted.sort_by_key(|c| c.place);
    for (mut bg, row) in &mut rows {
        bg.0 = match sorted.get(row.0) {
            Some(car) if car.is_player => Color::srgba(0.12, 0.76, 0.92, 0.22),
            Some(_) if row.0 % 2 == 0 => Color::srgba(1.0, 1.0, 1.0, 0.035),
            _ => Color::srgba(0.0, 0.0, 0.0, 0.0),
        };
    }
}

// Public system-set helper so `main.rs` stays readable.
pub fn register_ui_systems(app: &mut App) {
    app.add_systems(OnEnter(GameState::Menu), setup_menu)
        .add_systems(OnExit(GameState::Menu), cleanup_menu)
        .add_systems(OnEnter(GameState::Racing), setup_hud)
        .add_systems(OnExit(GameState::Racing), cleanup_hud)
        .add_systems(Update, button_style)
        .add_systems(Update, menu_hotkeys.run_if(in_state(GameState::Menu)))
        .add_systems(
            Update,
            (
                race_hotkeys,
                hud_text_update,
                hud_panels_update,
                hud_weather_chip_update,
                hud_nitro_update,
                hud_minimap_update,
                finish_rows_update,
            )
                .run_if(in_state(GameState::Racing)),
        );
}
