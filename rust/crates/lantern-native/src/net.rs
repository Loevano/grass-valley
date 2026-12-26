//! One local founder plus three optional trusted-LAN guests. Only the host
//! advances the simulation. The fixed starter is shared by this protocol version.
use crate::valley::{Build, Player, Valley};
use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

#[derive(Default, Resource, Serialize, Deserialize)]
pub struct InputFrame {
    pub dx: i8,
    pub dy: i8,
    pub build: Option<Build>,
}

#[derive(Serialize, Deserialize)]
struct Welcome {
    version: u8,
    slot: usize,
    players: [Player; 4],
    buildings: Vec<Build>,
}

#[derive(Serialize, Deserialize)]
struct Delta {
    players: Vec<(usize, Player)>,
    buildings: Vec<Build>,
    notice: Option<String>,
}

const LIMIT: usize = 8192;
struct Link {
    socket: TcpStream,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
}
impl Link {
    fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nodelay(true)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            incoming: vec![],
            outgoing: vec![],
        })
    }
    fn send(&mut self, frame: &impl Serialize) -> io::Result<()> {
        serde_json::to_writer(&mut self.outgoing, frame)?;
        self.outgoing.push(b'\n');
        if self.outgoing.len() > LIMIT {
            return Err(io::Error::other("Slow peer"));
        }
        self.flush()
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.outgoing.is_empty() {
            match self.socket.write(&self.outgoing) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    self.outgoing.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        let mut bytes = [0; LIMIT];
        match self.socket.read(&mut bytes) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => self.incoming.extend_from_slice(&bytes[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
        if self.incoming.len() > LIMIT {
            return Err(io::Error::other("Frame limit"));
        }
        let Some(end) = self.incoming.iter().position(|&b| b == b'\n') else {
            return Ok(None);
        };
        let frame = serde_json::from_slice(&self.incoming[..end])?;
        self.incoming.drain(..=end);
        Ok(Some(frame))
    }
}

#[derive(Resource)]
pub struct Session {
    pub slot: usize,
    pub notice: String,
    pub mode: &'static str,
    listener: Option<TcpListener>,
    guests: [Option<Link>; 3],
    server: Option<Link>,
}
impl Session {
    pub fn start(args: &[String], v: &mut Valley) -> io::Result<Self> {
        let mut s = Self {
            slot: 0,
            notice: String::new(),
            mode: "Solo",
            listener: None,
            guests: Default::default(),
            server: None,
        };
        match args {
            [] => {}
            [flag] if flag == "--host" => {
                let listener = TcpListener::bind("0.0.0.0:47821")?;
                listener.set_nonblocking(true)?;
                s.listener = Some(listener);
                s.mode = "LAN host";
            }
            [flag, ip] if flag == "--join" => {
                let addr = SocketAddr::new(
                    ip.parse()
                        .map_err(|_| io::Error::other("Expected host IP"))?,
                    47821,
                );
                let socket = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
                s.join(socket, v)?;
                return Ok(s);
            }
            _ => {
                return Err(io::Error::other(
                    "Usage: lantern-native [--host | --join IP]",
                ));
            }
        }
        v.players[0].online = true;
        Ok(s)
    }
    fn join(&mut self, socket: TcpStream, v: &mut Valley) -> io::Result<()> {
        let mut link = Link::new(socket)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let hello = loop {
            if let Some(frame) = link.receive::<Welcome>()? {
                break frame;
            }
            if std::time::Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        if hello.version != 1 || !(1..4).contains(&hello.slot) {
            return Err(io::Error::other("Incompatible host"));
        }
        self.slot = hello.slot;
        v.players = hello.players;
        v.buildings = hello.buildings;
        v.reindex();
        self.server = Some(link);
        self.mode = "LAN guest";
        Ok(())
    }
    fn host_tick(&mut self, v: &mut Valley, local: InputFrame) {
        let previous = v.players;
        let count = v.buildings.len();
        for (i, peer) in self.guests.iter().enumerate() {
            v.players[i + 1].online = peer.is_some()
        }
        if let Some(listener) = &self.listener
            && let Ok((socket, _)) = listener.accept()
            && let Some(i) = self.guests.iter().position(Option::is_none)
            && let Ok(mut link) = Link::new(socket)
        {
            v.players[i + 1].online = true;
            let welcome = Welcome {
                version: 1,
                slot: i + 1,
                players: v.players,
                buildings: v.buildings.clone(),
            };
            if link.send(&welcome).is_ok() {
                self.guests[i] = Some(link)
            } else {
                v.players[i + 1].online = false
            }
        }
        let mut inputs = [Some(local), None, None, None];
        for (i, peer) in self.guests.iter_mut().enumerate() {
            if let Some(link) = peer {
                match link.receive() {
                    Ok(frame) => inputs[i + 1] = frame,
                    Err(_) => {
                        *peer = None;
                        v.players[i + 1].online = false
                    }
                }
            }
        }
        let mut feedback: [Option<String>; 4] = Default::default();
        for (id, input) in inputs.into_iter().enumerate() {
            let Some(frame) = input else { continue };
            if (frame.dx, frame.dy) != (0, 0) {
                v.walk(id, frame.dx, frame.dy)
            }
            if let Some(b) = frame.build {
                feedback[id] = Some(match v.place(id, b) {
                    Ok(()) => format!("{} built", b.kind.name()),
                    Err(e) => e.to_string(),
                });
            }
        }
        if let Some(note) = feedback[0].take() {
            self.notice = note
        }
        let mut delta = Delta {
            players: v
                .players
                .iter()
                .copied()
                .enumerate()
                .filter(|(i, p)| previous[*i] != *p)
                .collect(),
            buildings: v.buildings[count..].to_vec(),
            notice: None,
        };
        for (i, peer) in self.guests.iter_mut().enumerate() {
            if let Some(link) = peer {
                delta.notice = feedback[i + 1].take();
                let result = if delta.players.is_empty()
                    && delta.buildings.is_empty()
                    && delta.notice.is_none()
                {
                    link.flush()
                } else {
                    link.send(&delta)
                };
                if result.is_err() {
                    *peer = None
                }
            }
        }
    }
    fn guest_tick(&mut self, v: &mut Valley, frame: InputFrame) -> io::Result<()> {
        let link = self.server.as_mut().unwrap();
        if frame.build.is_some() || (frame.dx, frame.dy) != (0, 0) {
            link.send(&frame)?
        } else {
            link.flush()?
        }
        for _ in 0..8 {
            let Some(delta) = link.receive::<Delta>()? else {
                break;
            };
            for (id, p) in delta.players {
                *v.players.get_mut(id).ok_or(io::ErrorKind::InvalidData)? = p;
            }
            if !delta.buildings.is_empty() {
                v.buildings.extend(delta.buildings);
                v.reindex();
            }
            if let Some(note) = delta.notice {
                self.notice = note
            }
        }
        Ok(())
    }
}

pub fn tick(mut s: ResMut<Session>, mut v: ResMut<Valley>, mut input: ResMut<InputFrame>) {
    let frame = InputFrame {
        dx: input.dx,
        dy: input.dy,
        build: input.build.take(),
    };
    if s.slot == 0 {
        s.host_tick(&mut v, frame)
    } else if s.server.is_some() && s.guest_tick(&mut v, frame).is_err() {
        s.server = None;
        s.mode = "Disconnected";
        s.notice = "Host disconnected. Restart to join again.".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::valley::Kind;
    #[test]
    fn loopback_join_move_build_and_disconnect() -> io::Result<()> {
        let mut world = Valley::new();
        let mut copy = Valley::new();
        let mut host = Session::start(&[], &mut world)?;
        let mut guest = Session::start(&[], &mut copy)?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let socket = TcpStream::connect(listener.local_addr()?)?;
        host.listener = Some(listener);
        host.host_tick(&mut world, InputFrame::default());
        guest.join(socket, &mut copy)?;
        assert_eq!(guest.slot, 1);
        assert_eq!(world.players, copy.players);
        let site = world.map.sites[1];
        let building = Build {
            x: site.x as i32 - 2,
            y: site.y as i32 + 1,
            kind: Kind::Well,
        };
        let start = copy.players[1].x;
        guest.guest_tick(
            &mut copy,
            InputFrame {
                dx: 1,
                dy: 0,
                build: Some(building),
            },
        )?;
        assert!(copy.buildings.is_empty());
        for _ in 0..100 {
            host.host_tick(&mut world, InputFrame::default());
            guest.guest_tick(&mut copy, InputFrame::default())?;
            if !copy.buildings.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(copy.buildings, vec![building]);
        assert_eq!(world.buildings, copy.buildings);
        assert_eq!(world.players, copy.players);
        assert_eq!(world.players[1].wood, 50);
        assert!(copy.players[1].x > start);
        drop(guest);
        for _ in 0..100 {
            host.host_tick(&mut world, InputFrame::default());
            if !world.players[1].online {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!world.players[1].online);
        Ok(())
    }
}
