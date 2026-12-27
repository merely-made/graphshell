use comms::{CommsPane, Conversation, ConversationId, Draft, Inbox, Message, MessageId};

use crate::coop::LifecycleReport;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageContext {
    pub id: MessageId,
    pub reply_to: Option<MessageId>,
    pub latest_edit: Option<MessageId>,
    pub edited_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub channel: String,
    pub conversation: Conversation,
    pub messages: Vec<Message>,
    pub context: Vec<MessageContext>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Withheld {
    pub causal: usize,
    pub authority: usize,
    pub revoked: usize,
    pub retracted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub space: [u8; 32],
    pub lifecycle: LifecycleReport,
    pub threads: Vec<Thread>,
    pub withheld: Withheld,
}

impl Snapshot {
    fn check(&self) -> Result<(), String> {
        if self.lifecycle.version != crate::coop::VERSION {
            return Err(format!(
                "unsupported coop report version {}",
                self.lifecycle.version
            ));
        }
        self.lifecycle.check_invariants()?;
        let mut ids = std::collections::HashSet::new();
        for thread in &self.threads {
            if thread.conversation.id != conversation_id(self.space, &thread.channel) {
                return Err(
                    "conversation does not belong to this Commons space and channel".into(),
                );
            }
            if !ids.insert(&thread.conversation.id) {
                return Err("duplicate channel in conversation snapshot".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    pub comms: CommsPane,
    snapshot: Snapshot,
}

impl Pane {
    pub fn new(snapshot: Snapshot) -> Result<Self, String> {
        snapshot.check()?;
        let mut pane = Self {
            comms: CommsPane::new(),
            snapshot,
        };
        pane.reload();
        Ok(pane)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn refresh(&mut self, snapshot: Snapshot) -> Result<(), String> {
        snapshot.check()?;
        if snapshot.space != self.snapshot.space {
            return Err("conversation refresh belongs to another Commons space".into());
        }
        self.snapshot = snapshot;
        self.reload();
        Ok(())
    }

    pub fn select(&mut self, id: &ConversationId) -> Result<(), String> {
        if !self
            .snapshot
            .threads
            .iter()
            .any(|t| &t.conversation.id == id)
        {
            return Err("conversation is absent from this Moot read".into());
        }
        self.comms.select(id.clone());
        self.load_selected();
        Ok(())
    }

    fn reload(&mut self) {
        self.comms.set_inbox(Inbox {
            conversations: self
                .snapshot
                .threads
                .iter()
                .map(|t| t.conversation.clone())
                .collect(),
            failures: Vec::new(),
        });
        self.load_selected();
    }

    fn load_selected(&mut self) {
        let Some(request) = self.comms.begin_thread_load() else {
            return;
        };
        if let Some(thread) = self
            .snapshot
            .threads
            .iter()
            .find(|t| &t.conversation.id == request.conversation())
        {
            self.comms.set_thread(&request, thread.messages.clone());
        }
    }

    pub fn prepare_send(&self) -> Result<SendIntent, String> {
        let draft = &self.comms.draft;
        let id = draft
            .conversation
            .as_ref()
            .ok_or("no conversation selected")?;
        if self.comms.selected() != Some(id) {
            return Err("draft target is not selected".into());
        }
        let thread = self
            .snapshot
            .threads
            .iter()
            .find(|t| &t.conversation.id == id)
            .ok_or("draft target is absent from this Moot read")?;
        if draft.is_empty() {
            return Err("message body is empty".into());
        }
        if draft.subject.is_some() {
            return Err("Commons chat carries no subject line".into());
        }
        Ok(SendIntent {
            space: self.snapshot.space,
            channel: thread.channel.clone(),
            submitted: draft.clone(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendIntent {
    pub space: [u8; 32],
    pub channel: String,
    pub submitted: Draft,
}

pub fn conversation_id(space: [u8; 32], channel: &str) -> ConversationId {
    ConversationId::new(
        comms::ProtocolKind::CommonsChat,
        format!("{}/{channel}", hex_id(space)),
    )
}

fn hex_id(id: [u8; 32]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(feature = "commons-chat")]
pub async fn snapshot<B: muniment::Backend + Clone, A: commons_spine::CommonsAuthority>(
    replica: &commons_spine::chat::ChatReplica<B>,
    authority: &A,
    lifecycle: LifecycleReport,
) -> Result<Snapshot, String> {
    use comms::{Direction, Identity, MessageBody, ProtocolKind};
    use std::collections::BTreeMap;
    if lifecycle.version != crate::coop::VERSION {
        return Err(format!(
            "unsupported coop report version {}",
            lifecycle.version
        ));
    }
    lifecycle.check_invariants()?;
    let projection = replica
        .projection_with_authority(authority)
        .await
        .map_err(|error| error.to_string())?;
    let space = replica.space_id();
    let mut threads = BTreeMap::<String, Thread>::new();
    let make_thread = |channel: String, title: String| Thread {
        conversation: Conversation {
            id: conversation_id(space, &channel),
            title,
            participants: Vec::new(),
            last_activity_ms: None,
            unread: 0,
        },
        channel,
        messages: Vec::new(),
        context: Vec::new(),
    };
    for channel in projection.channels {
        threads.insert(channel.id.clone(), make_thread(channel.id, channel.title));
    }
    for authored in projection.messages {
        let channel = &authored.message.channel;
        let thread = threads
            .entry(channel.clone())
            .or_insert_with(|| make_thread(channel.clone(), channel.clone()));
        let id = MessageId(hex_id(authored.operation));
        thread.context.push(MessageContext {
            id: id.clone(),
            reply_to: authored.message.reply_to.map(|id| MessageId(hex_id(id))),
            latest_edit: authored.latest_edit.map(|id| MessageId(hex_id(id))),
            edited_at_ms: authored.edited_at_ms,
        });
        thread.conversation.last_activity_ms = Some(
            thread
                .conversation
                .last_activity_ms
                .unwrap_or(0)
                .max(authored.message.sent_at_ms),
        );
        thread.messages.push(Message {
            id,
            author: Identity::new(ProtocolKind::CommonsChat, hex_id(authored.author)),
            body: MessageBody::PlainText(authored.message.body),
            subject: None,
            timestamp_ms: Some(authored.message.sent_at_ms),
            direction: if authored.author == replica.stable_author() {
                Direction::Outgoing
            } else {
                Direction::Incoming
            },
        });
    }
    Ok(Snapshot {
        space,
        lifecycle,
        threads: threads.into_values().collect(),
        withheld: Withheld {
            causal: projection.pending.len(),
            authority: projection.pending_authority.len(),
            revoked: projection.revoked.len(),
            retracted: projection.deleted_messages.len(),
        },
    })
}
