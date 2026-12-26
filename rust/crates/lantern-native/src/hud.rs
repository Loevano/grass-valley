use crate::{
    net::{InputFrame, Session},
    scene::{Preview, at, frame, project, unproject},
    valley::{Build, Kind, Valley},
};
use bevy::{input::mouse::AccumulatedMouseScroll, prelude::*, window::PrimaryWindow};

#[derive(Component)]
pub struct Tool(Kind);
#[derive(Default, Resource)]
pub struct Selected {
    kind: Option<Kind>,
    click: bool,
}
#[derive(Component)]
pub struct Status;

fn panel() -> Node {
    Node {
        position_type: PositionType::Absolute,
        padding: UiRect::axes(px(18), px(12)),
        column_gap: px(10),
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(px(14)),
        ..default()
    }
}
fn label(text: &str, size: f32) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(Color::srgb_u8(255, 235, 185)),
    )
}
pub fn setup(mut commands: Commands) {
    let backdrop = BackgroundColor(Color::srgba_u8(27, 44, 40, 245));
    commands
        .spawn((
            Node {
                top: px(18),
                left: px(18),
                ..panel()
            },
            backdrop,
        ))
        .with_children(|row| {
            row.spawn(label("LANTERN VALE", 20.));
            row.spawn((Status, label("", 15.)));
        });
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(18),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|root| {
            root.spawn((
                Node {
                    position_type: PositionType::Relative,
                    ..panel()
                },
                backdrop,
            ))
            .with_children(|row| {
                for (i, k) in [Kind::Cottage, Kind::Well, Kind::Woodcutter]
                    .into_iter()
                    .enumerate()
                {
                    row.spawn((
                        Button,
                        Tool(k),
                        Node {
                            position_type: PositionType::Relative,
                            ..panel()
                        },
                        BackgroundColor(Color::srgb_u8(55, 78, 65)),
                    ))
                    .with_child(label(
                        &format!("{}  {}  [{}]", i + 1, k.name(), k.cost()),
                        16.,
                    ));
                }
                row.spawn(label("WASD Move   Scroll Zoom   Esc Cancel", 14.));
            });
        });
}

pub fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    wheel: Res<AccumulatedMouseScroll>,
    mut camera: Single<&mut Projection, With<Camera2d>>,
    mut tools: Query<(&Tool, &Interaction, &mut BackgroundColor)>,
    mut selected: ResMut<Selected>,
    mut input: ResMut<InputFrame>,
) {
    selected.click = mouse.just_pressed(MouseButton::Left);
    let axis = |a, b| i8::from(keys.pressed(a)) - i8::from(keys.pressed(b));
    let h = axis(KeyCode::KeyD, KeyCode::KeyA);
    let v = axis(KeyCode::KeyS, KeyCode::KeyW);
    input.dx = (h + v).signum();
    input.dy = (v - h).signum();
    if let Projection::Orthographic(p) = &mut **camera {
        p.scale = (p.scale * (-wheel.delta.y * 0.08).exp()).clamp(0.28, 1.6);
    }
    if keys.just_pressed(KeyCode::Escape) || mouse.just_pressed(MouseButton::Right) {
        selected.kind = None
    }
    for (tool, interaction, _) in &tools {
        let key = match tool.0 {
            Kind::Cottage => KeyCode::Digit1,
            Kind::Well => KeyCode::Digit2,
            Kind::Woodcutter => KeyCode::Digit3,
        };
        if keys.just_pressed(key)
            || (*interaction == Interaction::Pressed && mouse.just_pressed(MouseButton::Left))
        {
            selected.kind = Some(tool.0);
        }
    }
    for (tool, interaction, mut color) in &mut tools {
        color.0 = if selected.kind == Some(tool.0) {
            Color::srgb_u8(137, 85, 41)
        } else if *interaction == Interaction::Hovered {
            Color::srgb_u8(75, 102, 84)
        } else {
            Color::srgb_u8(55, 78, 65)
        };
    }
}
pub fn preview(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut ghost: Single<(&mut Sprite, &mut Transform, &mut Visibility), With<Preview>>,
    selected: Res<Selected>,
    s: Res<Session>,
    v: Res<Valley>,
    mut input: ResMut<InputFrame>,
) {
    *ghost.2 = Visibility::Hidden;
    let Some(kind) = selected.kind else { return };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if cursor.y < 75. || cursor.y > window.height() - 95. {
        return;
    }
    let Ok(world) = camera.0.viewport_to_world_2d(camera.1, cursor) else {
        return;
    };
    let tile = unproject(world);
    let b = Build {
        x: tile.x,
        y: tile.y,
        kind,
    };
    *ghost.2 = Visibility::Visible;
    *ghost.1 = at(project(tile.x as f32, tile.y as f32));
    ghost.1.translation.z = 400.;
    ghost.0.texture_atlas.as_mut().unwrap().index = frame(kind);
    ghost.0.color = if v.check(s.slot, b).is_ok() {
        Color::srgba(0.8, 1., 0.8, 0.8)
    } else {
        Color::srgba(1., 0.25, 0.25, 0.7)
    };
    if selected.click {
        input.build = Some(b)
    }
}
pub fn status(s: Res<Session>, v: Res<Valley>, mut text: Single<&mut Text, With<Status>>) {
    let message = format!(
        "{} | Town {} | {} online | Wood {} | Session only  {}",
        s.mode,
        s.slot + 1,
        v.players.iter().filter(|p| p.online).count(),
        v.players[s.slot].wood,
        s.notice
    );
    if text.0 != message {
        text.0 = message
    }
}
