mod hud;
mod net;
mod scene;
mod valley;
use bevy::prelude::*;
use net::{InputFrame, Session};
use valley::Valley;

fn main() -> std::io::Result<()> {
    let mut valley = Valley::new();
    let session = Session::start(&std::env::args().skip(1).collect::<Vec<_>>(), &mut valley)?;
    App::new()
        .insert_resource(valley)
        .insert_resource(session)
        .init_resource::<InputFrame>()
        .init_resource::<hud::Selected>()
        .insert_resource(Time::<Fixed>::from_hz(10.))
        .insert_resource(ClearColor(Color::srgb_u8(33, 51, 48)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Lantern Vale  |  Native preview".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, (scene::setup, hud::setup))
        .add_systems(FixedUpdate, net::tick)
        .add_systems(
            Update,
            (
                scene::buildings,
                scene::animate,
                hud::status,
                (hud::controls, hud::preview).chain(),
            ),
        )
        .run();
    Ok(())
}
