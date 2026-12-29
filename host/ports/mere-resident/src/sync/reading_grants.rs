//! The main key vouches for exactly one listed reader service (D19, D23).
//! The permit dates control renewal. A request is never made by a timer (D38).
use super::{personal_sync_host::PersonalSyncHost, shared_data::now_ms};
use dramatis_resident::custody_host::{ProofBytes, ReadingProof};
use incipit_session::personal_sync::{PersonalGraphEvent, ReadingMail as Mail, ReadingMessage};
use insigne::delegation::SignedDelegationCertificate as Signed;
use insigne::document::{Role, device::DeviceDocument};
use notochord::permits::{Key, ListedMachines, Rules, admit_reader};
use std::sync::Arc;

fn latest<'a>(
    mail: &'a [ReadingMessage],
    root: &Key,
    signer: &Key,
    endpoint: &Key,
    device: Option<&Key>,
) -> Option<&'a Signed> {
    mail.iter()
        .filter_map(|message| {
            let Mail::Grant { signed } = &message.mail else {
                return None;
            };
            friend_reads::check_machine(signed, root, signer, endpoint).ok()?;
            let grant = &signed.certificate;
            let end = grant.expires_at_ms?;
            if let Some(key) = device
                && grant
                    != &ReadingProof::certificate(
                        *root,
                        *key,
                        *signer,
                        *endpoint,
                        grant.issued_at_ms,
                        end,
                    )
            {
                return None;
            }
            Some(signed.as_ref())
        })
        .max_by_key(|signed| signed.certificate.expires_at_ms)
}

fn requested(mail: &[ReadingMessage], peer: Key, signer: Key, endpoint: Key) -> Option<Key> {
    mail.iter().rev().find_map(|message| match &message.mail {
        Mail::Request {
            nonce,
            signer: from,
            endpoint: to,
        } if message.writer == peer && *from == signer && *to == endpoint => Some(*nonce),
        _ => None,
    })
}

fn handled(mail: &[ReadingMessage], me: Key, writer: Key, nonce: Key) -> bool {
    mail.iter()
        .any(|message| message.writer == me && message.mail == Mail::Seen { writer, nonce })
}

impl PersonalSyncHost {
    async fn send_reading(&self, mail: Mail) -> Result<(), String> {
        self.author(vec![PersonalGraphEvent::FriendReading { mail }])
            .await
            .map_err(|e| e.to_string())
    }

    pub(crate) async fn ask_reading(
        &self,
        documents: (String, String),
        signer: Key,
        endpoint: Key,
    ) -> Result<(), String> {
        if self.listed().is_none() || !self.is_keyed().await {
            return Err(
                "Connect to your other machine before asking it for friend reading.".into(),
            );
        }
        self.present_reader(documents.0, documents.1).await?;
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).map_err(|error| error.to_string())?;
        self.send_reading(Mail::Request {
            nonce,
            signer,
            endpoint,
        })
        .await
    }

    pub(crate) async fn reading_grant(
        &self,
        root: Key,
        signer: Key,
        endpoint: Key,
    ) -> Result<Signed, String> {
        let mail = self.reading_mail().await?;
        let here = self.listed().ok_or("This machine is not listed.")?;
        let writers = self.writers();
        let me = here.author().map_err(|e| e.to_string())?;
        let device = writers
            .documents()
            .author(&me)
            .map_err(|_| "This machine is no longer listed.")?;
        let key = device.device().signing_key();
        latest(&mail, &root, &signer, &endpoint, Some(key))
            .filter(|held| held.certificate.covers(friend_reads::PATH, friend_reads::ACTION, now_ms()))
            .cloned()
            .ok_or_else(|| "The main machine has not granted reading here. To ask again, turn reading off and back on.".into())
    }

    pub(super) async fn give_reading_grants(&self) -> Result<(), String> {
        let Some(here) = self.listed() else {
            return Ok(());
        };
        if !self.is_keyed().await {
            return Ok(());
        }
        let me = here.author().map_err(|e| e.to_string())?;
        let writers = self.writers();
        // Only the main machine holds a direct read from this space.
        if !writers
            .permits()
            .held_by(&me)
            .iter()
            .any(|p| p.holders().len() == 1)
        {
            return Ok(());
        }
        let master = here.master();
        let persona = insigne::persona_uuid(&master);
        let directory = writers.documents();
        let Some(held) = directory.persona(&persona) else {
            return Ok(());
        };
        let list = held.document();
        let root = *list.signing_key();
        let machines = ListedMachines::new(directory, persona);
        let mut messages = None;
        for writer in writers.authors_of(&master).filter(|key| *key != me) {
            let Ok(listed) = directory.author_of(&persona, &writer) else {
                continue;
            };
            let device = listed.device();
            let Some(&signer) = device.keys(Role::Author).get("friend-reading-signing") else {
                continue;
            };
            let Some(&endpoint) = device.keys(Role::Carrier).get("friend-reading") else {
                continue;
            };
            let now = now_ms();
            let Some((end, permit)) = writers
                .permits()
                .held_by(&writer)
                .iter()
                .filter_map(|p| {
                    if !p.holders().eq([me, writer]) {
                        return None;
                    }
                    let reach =
                        admit_reader(writer, p, &machines, Rules::OWN_MACHINES, now).ok()?;
                    Some((reach.until_ms?, p))
                })
                .max_by_key(|(end, _)| *end)
            else {
                continue;
            };
            if messages.is_none() {
                messages = Some(self.reading_mail().await?);
            }
            let mail = messages.as_deref().unwrap_or_default();
            let previous = latest(mail, &root, &signer, &endpoint, Some(device.signing_key()));
            if previous.is_some_and(|p| p.certificate.expires_at_ms >= Some(end)) {
                continue;
            }
            let Some(text) = directory.device_texts(&persona).find(|text| {
                DeviceDocument::parse_signed(list, text).is_ok_and(|doc| doc.document() == device)
            }) else {
                continue;
            };
            if previous.is_none() {
                let Some(nonce) = requested(mail, writer, signer, endpoint) else {
                    continue;
                };
                if handled(mail, me, writer, nonce) {
                    continue;
                }
                // Durable before petitioning. A crash or a refused petition cannot cause
                // another prompt on restart. A new request has a new nonce.
                self.send_reading(Mail::Seen { writer, nonce }).await?;
            }
            let proof = ReadingProof {
                device: text.into(),
                permit: ProofBytes(permit.to_bytes()),
                previous: previous.cloned(),
            };
            let grant =
                ReadingProof::certificate(root, *device.signing_key(), signer, endpoint, now, end);
            let host = Arc::clone(here.custody());
            let signed = tokio::task::spawn_blocking(move || host.sign_reading_grant(proof, grant))
                .await
                .map_err(|e| e.to_string())?;
            match signed {
                Ok(signed) => {
                    friend_reads::check_machine(&signed, &root, &signer, &endpoint)?;
                    self.send_reading(Mail::Grant {
                        signed: Box::new(signed),
                    })
                    .await?;
                },
                Err(reason) => tracing::debug!(%reason, "friend reading not granted"),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_survives_replay_and_only_a_new_request_from_that_machine_reopens_it() {
        let (me, peer, other, signer, endpoint, nonce) =
            ([1; 32], [2; 32], [3; 32], [4; 32], [5; 32], [6; 32]);
        let ask = |writer, nonce| ReadingMessage {
            writer,
            mail: Mail::Request {
                nonce,
                signer,
                endpoint,
            },
        };
        let mut mail = vec![
            ask(peer, nonce),
            ReadingMessage {
                writer: other,
                mail: Mail::Seen {
                    writer: peer,
                    nonce,
                },
            },
        ];
        assert!(!handled(&mail, me, peer, nonce));
        mail.push(ReadingMessage {
            writer: me,
            mail: Mail::Seen {
                writer: peer,
                nonce,
            },
        });
        mail.extend([ask(peer, nonce), ask(other, [7; 32])]);
        let current = requested(&mail, peer, signer, endpoint).unwrap();
        assert!(handled(&mail, me, peer, current));
        assert_eq!(requested(&mail, peer, other, endpoint), None);
        mail.push(ask(peer, [8; 32]));
        let current = requested(&mail, peer, signer, endpoint).unwrap();
        assert!(!handled(&mail, me, peer, current));
    }
}
