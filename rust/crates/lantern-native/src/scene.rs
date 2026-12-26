use crate::{
    net::Session,
    valley::{Kind, Valley},
};
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lantern_core::units::Tile;

pub fn project(x: f32, y: f32) -> Vec2 {
    vec2((x - y) * 23., -(x + y) * 11.5)
}
pub fn unproject(p: Vec2) -> IVec2 {
    vec2((p.x - 2. * p.y) / 46., (-p.x - 2. * p.y) / 46.)
        .round()
        .as_ivec2()
}

#[derive(Resource)]
pub struct Art {
    image: Handle<Image>,
    layout: Handle<TextureAtlasLayout>,
}
impl Art {
    pub fn sprite(&self, index: usize) -> Sprite {
        let mut sprite = Sprite::from_atlas_image(
            self.image.clone(),
            TextureAtlas {
                layout: self.layout.clone(),
                index,
            },
        );
        sprite.custom_size = Some(Vec2::splat(256.));
        sprite
    }
}
pub fn frame(kind: Kind) -> usize {
    match kind {
        Kind::Cottage => 1,
        Kind::Well => 2,
        Kind::Woodcutter => 3,
    }
}
pub fn at(p: Vec2) -> Transform {
    Transform::from_xyz(p.x, p.y + 32., 5. - p.y / 10.)
}

fn ground(v: &Valley, cx: i32, cy: i32) -> Mesh {
    let mut points = vec![];
    let mut colors = vec![];
    let mut indices = vec![];
    for x in cx..cx + 12 {
        for y in cy..cy + 12 {
            let biome = v.biome(x, y);
            if biome == Some('v') {
                continue;
            }
            let rgb = if v.spatial.water().contains(&Tile { x, y }) {
                0x508994
            } else {
                match biome {
                    Some('m') => 0x83945e,
                    Some('f') => 0x55764c,
                    Some('s') => 0xb4a575,
                    Some('r') => 0x8b8d7c,
                    Some('b') => 0x59674b,
                    Some('d') => 0xd6b575,
                    Some('i') => 0xc6e2e8,
                    Some('p') => 0xa18b67,
                    Some('c') => 0xa5aa94,
                    Some('w') => 0xa48a60,
                    _ => 0x68865a,
                }
            };
            let shade = (((x * 17 + y * 31) % 7) % 3 - 1) * 4;
            let channel = |n: u32| (((rgb >> n) & 255) + shade) as u8;
            let color = Color::srgb_u8(channel(16), channel(8), channel(0))
                .to_linear()
                .to_f32_array();
            let p = project(x as f32, y as f32);
            let start = points.len() as u32;
            for corner in [
                vec2(0., 11.5),
                vec2(-23., 0.),
                vec2(0., -11.5),
                vec2(23., 0.),
            ] {
                points.push((p + corner).extend(0.).to_array());
                colors.push(color);
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + start));
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

#[derive(Component)]
pub struct Founder(pub usize);
#[derive(Component)]
pub struct Preview;

pub fn setup(
    mut commands: Commands,
    v: Res<Valley>,
    s: Res<Session>,
    mut images: ResMut<Assets<Image>>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let image = Image::from_buffer(
        include_bytes!("../valley.png"),
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("embedded valley sprites");
    let art = Art {
        image: images.add(image),
        layout: layouts.add(TextureAtlasLayout::from_grid(
            UVec2::splat(512),
            4,
            3,
            None,
            None,
        )),
    };
    let me = v.players[s.slot];
    let center = project(me.x as f32, me.y as f32);
    commands.spawn((
        Camera2d,
        Transform::from_translation(center.extend(0.)),
        Projection::Orthographic(OrthographicProjection {
            scale: 0.52,
            ..OrthographicProjection::default_2d()
        }),
    ));
    let material = materials.add(ColorMaterial::from(Color::WHITE));
    for x in (0..120).step_by(12) {
        for y in (0..120).step_by(12) {
            let mesh = ground(&v, x, y);
            if mesh.count_vertices() > 0 {
                commands.spawn((Mesh2d(meshes.add(mesh)), MeshMaterial2d(material.clone())));
            }
        }
    }
    for r in &v.map.landscape.resources {
        let index = match r.kind {
            "tree" if (r.x + r.y) % 2 == 1 => 11,
            "tree" => 4,
            "rock" => 5,
            "herb_patch" => 6,
            "berry_bush" => 7,
            "water" => continue,
            _ => 5,
        };
        commands.spawn((art.sprite(index), at(project(r.x as f32, r.y as f32))));
    }
    for site in v.map.sites {
        commands.spawn((art.sprite(0), at(project(site.x as f32, site.y as f32))));
    }
    for (id, p) in v.players.iter().enumerate() {
        commands.spawn((
            Founder(id),
            art.sprite(8),
            at(project(p.x as f32, p.y as f32)),
            Visibility::Hidden,
        ));
    }
    commands.spawn((Preview, art.sprite(1), Visibility::Hidden));
    commands.insert_resource(art);
}

pub fn buildings(mut commands: Commands, art: Res<Art>, v: Res<Valley>, mut drawn: Local<usize>) {
    for b in &v.buildings[*drawn..] {
        commands.spawn((
            art.sprite(frame(b.kind)),
            at(project(b.x as f32, b.y as f32)),
        ));
    }
    *drawn = v.buildings.len();
}

pub fn animate(
    time: Res<Time>,
    v: Res<Valley>,
    s: Res<Session>,
    mut camera: Single<&mut Transform, With<Camera2d>>,
    mut actors: Query<(&Founder, &mut Transform, &mut Sprite, &mut Visibility), Without<Camera2d>>,
) {
    for (id, mut transform, mut sprite, mut visibility) in &mut actors {
        let p = v.players[id.0];
        if !p.online {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Visible;
        let target = project(p.x as f32, p.y as f32);
        let old = transform.translation.truncate() - Vec2::Y * 32.;
        let pos = old.move_towards(target, 100. * time.delta_secs());
        *transform = at(pos);
        sprite.flip_x = p.facing < 0;
        sprite.texture_atlas.as_mut().unwrap().index = if pos.distance(target) < 0.1 {
            8
        } else {
            9 + (time.elapsed_secs() * 8.) as usize % 2
        };
        if id.0 == s.slot {
            camera.translation = pos.extend(0.)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_picking_round_trip() {
        for x in 0..120 {
            for y in 0..120 {
                assert_eq!(unproject(project(x as f32, y as f32)), ivec2(x, y))
            }
        }
    }
}
