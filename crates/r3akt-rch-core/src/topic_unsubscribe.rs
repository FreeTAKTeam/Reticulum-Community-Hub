//! Topic subscription removal: a member leaving a topic and operator deletes by `TopicID`.
use super::{
    EventEnvelope, MissionCommandEnvelope, RchCore, RchCoreError, SubscriberRecord, Value, json,
    normalize_subscriber_node_id, normalize_topic_id, optional_text, required_text,
};

impl RchCore {
    pub(super) fn unsubscribe_sender(
        &mut self,
        command: &MissionCommandEnvelope,
    ) -> Result<EventEnvelope, RchCoreError> {
        let topic_id = Self::topic_id_arg(&command.args)?;
        let subscriber_id = normalize_subscriber_node_id(Some(&command.source.rns_identity))
            .ok_or_else(|| {
                RchCoreError::InvalidPayload("sender identity is required".to_string())
            })?;
        let subscriber = self
            .subscribers
            .remove(&(subscriber_id, topic_id))
            .ok_or(RchCoreError::TopicNotFound)?;
        Ok(Self::event(
            "mission.topic.unsubscribed",
            command,
            json!({
                "topic_id": subscriber.topic_id,
                "TopicID": subscriber.topic_id,
                "subscriber_id": subscriber.node_id,
                "Destination": subscriber.node_id,
            }),
        ))
    }

    pub(super) fn topic_id_arg(args: &Value) -> Result<String, RchCoreError> {
        let topic_id = required_text(args, &["topic_id", "TopicID", "topic_path", "TopicPath"])?;
        normalize_topic_id(Some(&topic_id))
            .ok_or_else(|| RchCoreError::InvalidPayload("TopicID is required".to_string()))
    }

    pub(super) fn delete_subscriber_from_args(
        &mut self,
        args: &Value,
    ) -> Result<SubscriberRecord, RchCoreError> {
        let subscriber_id = required_text(args, &["subscriber_id", "SubscriberID", "id", "ID"])?;
        let subscriber_id = normalize_subscriber_node_id(Some(&subscriber_id))
            .ok_or_else(|| RchCoreError::InvalidPayload("SubscriberID is required".to_string()))?;
        // Without TopicID only an unambiguous single subscription may be removed.
        let topic_id =
            match optional_text(args, &["topic_id", "TopicID", "topic_path", "TopicPath"]) {
                Some(topic) => Some(normalize_topic_id(Some(&topic)).ok_or_else(|| {
                    RchCoreError::InvalidPayload("TopicID is required".to_string())
                })?),
                None => None,
            };
        let mut keys = self
            .subscribers
            .keys()
            .filter(|(node_id, topic)| {
                node_id == &subscriber_id && topic_id.as_ref().is_none_or(|t| t == topic)
            })
            .cloned();
        let key = keys.next().ok_or(RchCoreError::TopicNotFound)?;
        if keys.next().is_some() {
            return Err(RchCoreError::InvalidPayload(
                "TopicID is required: subscriber has several subscriptions".to_string(),
            ));
        }
        self.subscribers
            .remove(&key)
            .ok_or(RchCoreError::TopicNotFound)
    }
}
