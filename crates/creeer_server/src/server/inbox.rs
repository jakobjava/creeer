//! Taking in connections and client messages for [`super::Server`].

use super::*;

impl Server {
    pub(super) fn connections(&mut self) {
        while let Some(event) = self.renet.get_event() {
            match event {
                ServerEvent::ClientConnected { client_id } => {
                    let mut session = Session::new(client_id);
                    if self.local.contains(&client_id) {
                        session.is_local();
                    }
                    self.sessions.insert(client_id, session);
                }
                ServerEvent::ClientDisconnected { client_id, .. } => {
                    self.profiling.watch(client_id, false);
                    // Its avatar stays where it is, for when the player comes again —
                    // but hands that left the client turn no crank (mech #7).
                    let session = self.sessions.remove(&client_id);
                    if let Some(avatar) = session.as_ref().and_then(|s| s.avatar) {
                        self.world.release_crank(avatar);
                    }
                    if let Some(player) = session.and_then(|s| s.player) {
                        self.events.push(Event::Left(player));
                    }
                }
            }
        }
    }

    pub(super) fn receive(&mut self) {
        let ids: Vec<ClientId> = self.sessions.keys().copied().collect();
        for id in ids {
            while let Some(bytes) = self.renet.receive_message(id, RELIABLE) {
                match from_bytes::<ClientMessage>(&bytes) {
                    Ok(ClientMessage::Hello {
                        protocol,
                        name,
                        content,
                    }) => self.hello(id, protocol, &name, content),
                    Ok(ClientMessage::Command(command)) => {
                        let Some(session) = self.sessions.get_mut(&id) else {
                            continue;
                        };
                        let (Some(player), Some(avatar)) = (session.player.clone(), session.avatar)
                        else {
                            continue;
                        };
                        let result = if session.may_command(&command) {
                            self.command(&command, avatar)
                        } else {
                            Err("too many commands".into())
                        };
                        if let Err(why) = result {
                            self.refuse(id, player, why, &command, avatar);
                        }
                    }
                    Ok(ClientMessage::Profile(on)) => {
                        if self.sessions.get(&id).is_some_and(|s| s.player.is_some()) {
                            self.profiling.watch(id, on);
                        }
                    }
                    Ok(ClientMessage::Inputs { .. }) | Err(_) => {}
                }
            }
            while let Some(bytes) = self.renet.receive_message(id, UNRELIABLE) {
                if let (Ok(ClientMessage::Inputs { ack, inputs }), Some(session)) = (
                    from_bytes::<ClientMessage>(&bytes),
                    self.sessions.get_mut(&id),
                ) {
                    session.acknowledged(ack);
                    if session.avatar.is_some() {
                        session.inputs.receive(&inputs);
                    }
                }
            }
        }
    }

    pub(super) fn hello(&mut self, id: ClientId, protocol: u32, name: &str, content: u64) {
        let name = name.trim();
        let playing = self
            .sessions
            .values()
            .any(|s| s.player.as_deref() == Some(name));
        let refusal = if protocol != PROTOCOL_VERSION {
            Some(format!(
                "this server speaks protocol {PROTOCOL_VERSION}, the client {protocol}"
            ))
        } else if content != self.world.data.hash() {
            Some(different_data(&self.world.data, content))
        } else if name.is_empty() || name.chars().count() > LONGEST_NAME {
            Some(format!("a name of 1 to {LONGEST_NAME} characters, please"))
        } else if playing {
            Some(format!("{name} is playing already"))
        } else {
            None
        };
        let Some(session) = self.sessions.get_mut(&id) else {
            return;
        };
        if session.player.is_some() {
            return;
        }
        if let Some(why) = refusal {
            self.renet
                .send_message(id, RELIABLE, to_bytes(&ServerMessage::Refused(why.clone())));
            self.closing.push((id, self.world.tick));
            self.events.push(Event::Refused(id, why));
            return;
        }
        let avatar = self.world.avatar_of(name);
        session.player = Some(name.to_owned());
        session.avatar = Some(avatar);
        let tick = self.net_tick;
        session.queue(&ServerMessage::Welcome {
            client: id,
            avatar,
            tick,
            rate: TICK_RATE,
            planet: self.world.planet.clone(),
        });
        self.events.push(Event::Joined(name.to_owned()));
    }
}
