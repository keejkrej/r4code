use std::collections::HashMap;

use crate::orchestration::command::*;
use crate::orchestration::errors::*;
use crate::orchestration::event::*;
use crate::orchestration::ids::*;
use crate::orchestration::orchestrator::*;
use crate::orchestration::queue::*;
use crate::orchestration::types::*;

impl Orchestrator {
    pub(crate) fn plan_thread_triage(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let mut thread = plan.projection.thread.clone();
        let event_type = match plan.command.command_type.as_str() {
            COMMAND_THREAD_SETTLE => {
                thread.settled_at = Some(plan.now);
                thread.settled_override = Some("manual".to_string());
                thread.snoozed_until = None;
                thread.snoozed_indefinitely = false;
                EVENT_THREAD_SETTLED
            }
            COMMAND_THREAD_AUTO_SETTLE => {
                if thread.auto_settle_disabled_at.is_some() {
                    return Err(Error::with_detail(
                        ErrorKind::CommandRejected,
                        "auto-settle is disabled for this thread",
                    ));
                }
                thread.settled_at = Some(plan.now);
                thread.settled_override = Some("auto".to_string());
                EVENT_THREAD_SETTLED
            }
            COMMAND_THREAD_UNSETTLE => {
                thread.settled_at = None;
                thread.settled_override = None;
                EVENT_THREAD_UNSETTLED
            }
            COMMAND_THREAD_AUTO_SETTLE_SET => {
                let payload = plan
                    .command
                    .payload
                    .as_auto_settle_setting()
                    .cloned()
                    .unwrap_or_default();
                thread.auto_settle_disabled_at = if payload.enabled {
                    None
                } else {
                    Some(plan.now)
                };
                EVENT_THREAD_AUTO_SETTLE_UPDATED
            }
            COMMAND_THREAD_SNOOZE => {
                let payload = plan
                    .command
                    .payload
                    .as_snooze_thread()
                    .cloned()
                    .unwrap_or_default();
                if payload.indefinite {
                    thread.snoozed_indefinitely = true;
                    thread.snoozed_until = None;
                } else {
                    thread.snoozed_indefinitely = false;
                    thread.snoozed_until = payload.until;
                }
                EVENT_THREAD_SNOOZED
            }
            COMMAND_THREAD_UNSNOOZE => {
                thread.snoozed_until = None;
                thread.snoozed_indefinitely = false;
                EVENT_THREAD_UNSNOOZED
            }
            COMMAND_THREAD_PIN => {
                thread.pinned_at = Some(plan.now);
                EVENT_THREAD_PINNED
            }
            COMMAND_THREAD_UNPIN => {
                thread.pinned_at = None;
                thread.pin_order_key = None;
                EVENT_THREAD_UNPINNED
            }
            COMMAND_THREAD_PIN_REORDER => {
                let payload = plan
                    .command
                    .payload
                    .as_reorder_thread()
                    .cloned()
                    .unwrap_or_default();
                if thread.pinned_at.is_none() {
                    thread.pinned_at = Some(plan.now);
                }
                thread.pin_order_key = Some(payload.order_key);
                EVENT_THREAD_REORDERED
            }
            COMMAND_THREAD_ACTIVE_REORDER => {
                let payload = plan
                    .command
                    .payload
                    .as_reorder_thread()
                    .cloned()
                    .unwrap_or_default();
                thread.active_order_key = Some(payload.order_key);
                EVENT_THREAD_REORDERED
            }
            COMMAND_THREAD_TAG_SET => {
                let payload = plan
                    .command
                    .payload
                    .as_set_thread_tags()
                    .cloned()
                    .unwrap_or_default();
                let mut deduped = Vec::new();
                for tag in payload.tags {
                    let trimmed = tag.trim().to_string();
                    if !trimmed.is_empty() && !deduped.contains(&trimmed) {
                        deduped.push(trimmed);
                    }
                }
                thread.tags = deduped;
                EVENT_THREAD_TAGS_UPDATED
            }
            COMMAND_THREAD_VISIT => {
                thread.last_visited_at = Some(plan.now);
                thread.unread = false;
                let thread_id = thread.id.clone();
                let instance_id = thread.provider_instance_id.clone();
                plan.emit(EventSpec {
                    event_type: EVENT_THREAD_VISITED.to_string(),
                    thread_id,
                    instance_id,
                    payload: EventPayload::Thread(thread),
                    ..Default::default()
                })?;
                return Ok(());
            }
            COMMAND_THREAD_MARK_UNREAD => {
                thread.unread = true;
                let thread_id = thread.id.clone();
                let instance_id = thread.provider_instance_id.clone();
                plan.emit(EventSpec {
                    event_type: EVENT_THREAD_MARKED_UNREAD.to_string(),
                    thread_id,
                    instance_id,
                    payload: EventPayload::Thread(thread),
                    ..Default::default()
                })?;
                return Ok(());
            }
            COMMAND_THREAD_METADATA_UPDATE => {
                let payload = plan
                    .command
                    .payload
                    .as_update_thread_metadata()
                    .cloned()
                    .unwrap_or_default();
                if let Some(title) = payload.title {
                    let trimmed = title.trim();
                    if trimmed.is_empty() {
                        return Err(Error::with_detail(
                            ErrorKind::InvalidCommand,
                            "title cannot be empty",
                        ));
                    }
                    thread.title = trimmed.to_string();
                }
                if let Some(branch) = payload.branch {
                    thread.branch = branch;
                }
                if let Some(worktree_path) = payload.worktree_path {
                    thread.worktree_path = worktree_path;
                }
                EVENT_THREAD_METADATA_UPDATED
            }
            _ => return Err(Error::from(ErrorKind::InvalidCommand)),
        };

        thread.updated_at = plan.now;
        let thread_id = thread.id.clone();
        let instance_id = thread.provider_instance_id.clone();
        plan.emit(EventSpec {
            event_type: event_type.to_string(),
            thread_id,
            instance_id,
            payload: EventPayload::Thread(thread),
            ..Default::default()
        })?;
        Ok(())
    }

    pub(crate) fn plan_interaction_mode_change(
        &self,
        plan: &mut CommandPlan<'_>,
    ) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_interaction_mode_change()
            .cloned()
            .unwrap_or_default();
        let mut thread = plan.projection.thread.clone();
        if thread.interaction_mode == payload.interaction_mode {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "interaction mode is unchanged",
            ));
        }
        thread.interaction_mode = payload.interaction_mode;
        thread.updated_at = plan.now;
        let thread_id = thread.id.clone();
        let instance_id = thread.provider_instance_id.clone();
        plan.emit(EventSpec {
            event_type: EVENT_THREAD_INTERACTION_MODE_UPDATED.to_string(),
            thread_id,
            instance_id,
            payload: EventPayload::Thread(thread),
            ..Default::default()
        })?;
        Ok(())
    }

    pub(crate) fn plan_model_selection_change(
        &self,
        plan: &mut CommandPlan<'_>,
    ) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_model_selection_change()
            .cloned()
            .unwrap_or_default();
        let mut thread = plan.projection.thread.clone();
        if thread.model_selection.equal(&payload.model_selection) {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "model selection is unchanged",
            ));
        }
        thread.provider_instance_id = payload.model_selection.instance_id.clone();
        thread.model_selection = payload.model_selection;
        thread.updated_at = plan.now;
        let thread_id = thread.id.clone();
        let instance_id = thread.provider_instance_id.clone();
        plan.emit(EventSpec {
            event_type: EVENT_THREAD_MODEL_SELECTION_UPDATED.to_string(),
            thread_id,
            instance_id,
            payload: EventPayload::Thread(thread),
            ..Default::default()
        })?;
        Ok(())
    }

    pub(crate) fn plan_provider_session_detach(
        &self,
        plan: &mut CommandPlan<'_>,
    ) -> Result<(), Error> {
        if plan.projection.active_run().is_some() {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "cannot detach provider session while a run is active",
            ));
        }
        let payload = plan
            .command
            .payload
            .as_detach_provider_session()
            .cloned()
            .unwrap_or_default();

        let reason = if payload.reason.is_empty() {
            "user_clear".to_string()
        } else {
            payload.reason
        };

        let sessions = plan.projection.provider_sessions.clone();
        for session in sessions {
            plan.emit_and_apply(EventSpec {
                event_type: EVENT_PROVIDER_SESSION_DETACHED.to_string(),
                thread_id: plan.command.thread_id.clone(),
                driver: session.driver,
                instance_id: session.provider_instance_id,
                payload: EventPayload::ProviderSessionDetached(ProviderSessionDetached {
                    provider_session_id: session.id,
                    detached_at: plan.now,
                    reason: reason.clone(),
                }),
                ..Default::default()
            })?;
        }

        if let Some(ref ptid) = plan.projection.thread.active_provider_thread_id.clone() {
            if let Some(mut pt) = plan.projection.provider_thread(ptid) {
                pt.status = PROVIDER_THREAD_CLOSED.to_string();
                pt.provider_session_id = None;
                pt.updated_at = plan.now;
                plan.emit_and_apply(EventSpec {
                    event_type: EVENT_PROVIDER_THREAD_UPDATED.to_string(),
                    thread_id: plan.command.thread_id.clone(),
                    driver: pt.driver.clone(),
                    instance_id: pt.provider_instance_id.clone(),
                    payload: EventPayload::ProviderThread(pt),
                    ..Default::default()
                })?;
            }
        }

        let mut thread = plan.projection.thread.clone();
        thread.active_provider_thread_id = None;
        thread.updated_at = plan.now;
        let thread_id = thread.id.clone();
        let instance_id = thread.provider_instance_id.clone();
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_THREAD_METADATA_UPDATED.to_string(),
            thread_id,
            instance_id,
            payload: EventPayload::Thread(thread),
            ..Default::default()
        })?;
        Ok(())
    }

    pub(crate) fn plan_queued_run_edit(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_edit_queued_run()
            .cloned()
            .unwrap_or_default();
        let Some(run) = plan.projection.run(&payload.run_id) else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("run {} not found", payload.run_id),
            ));
        };
        if run.status != RUN_QUEUED {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("run {} is not queued", payload.run_id),
            ));
        }

        let Some(mut msg) = plan
            .projection
            .messages
            .iter()
            .find(|m| m.id == run.user_message_id)
            .cloned()
        else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("queued run {} user message missing", run.id),
            ));
        };
        msg.text = payload.text.clone();
        msg.attachments = payload.attachments.clone();
        msg.updated_at = plan.now;

        plan.emit_and_apply(EventSpec {
            event_type: EVENT_MESSAGE_UPDATED.to_string(),
            thread_id: run.thread_id.clone(),
            run_id: Some(run.id.clone()),
            node_id: run.root_node_id.clone(),
            instance_id: run.provider_instance_id.clone(),
            payload: EventPayload::ConversationMessage(msg),
            ..Default::default()
        })?;

        let items = plan.projection.turn_items.clone();
        for mut item in items {
            if item.run_id.as_deref() == Some(run.id.as_str()) && item.item_type == "user_message" {
                item.text = payload.text.clone();
                item.updated_at = plan.now;
                plan.emit_and_apply(EventSpec {
                    event_type: EVENT_TURN_ITEM_UPDATED.to_string(),
                    thread_id: run.thread_id.clone(),
                    run_id: Some(run.id.clone()),
                    node_id: item.node_id.clone(),
                    instance_id: run.provider_instance_id.clone(),
                    payload: EventPayload::TurnItem(item),
                    ..Default::default()
                })?;
            }
        }
        Ok(())
    }

    pub(crate) fn plan_queued_run_reorder(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_reorder_queued_runs()
            .cloned()
            .unwrap_or_default();
        let queued: HashMap<RunID, Run> = plan
            .projection
            .runs
            .iter()
            .filter(|r| r.status == RUN_QUEUED)
            .map(|r| (r.id.clone(), r.clone()))
            .collect();
        if queued.is_empty() {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "no queued runs to reorder",
            ));
        }

        let mut next_pos = 1i64;
        let mut seen = HashMap::new();
        for run_id in &payload.run_ids {
            if seen.contains_key(run_id) {
                continue;
            }
            let Some(mut run) = queued.get(run_id).cloned() else {
                return Err(Error::with_detail(
                    ErrorKind::CommandRejected,
                    format!("run {run_id} is not queued"),
                ));
            };
            seen.insert(run_id.clone(), true);
            run.queue_position = Some(next_pos);
            next_pos += 1;
            plan.emit_and_apply(EventSpec {
                event_type: EVENT_RUN_UPDATED.to_string(),
                thread_id: run.thread_id.clone(),
                run_id: Some(run.id.clone()),
                node_id: run.root_node_id.clone(),
                instance_id: run.provider_instance_id.clone(),
                payload: EventPayload::Run(run),
                ..Default::default()
            })?;
        }
        // Keep any unspecified queued runs after the explicitly ordered ones.
        for mut run in queued_runs_in_delivery_order(&plan.projection) {
            if seen.contains_key(&run.id) {
                continue;
            }
            run.queue_position = Some(next_pos);
            next_pos += 1;
            plan.emit_and_apply(EventSpec {
                event_type: EVENT_RUN_UPDATED.to_string(),
                thread_id: run.thread_id.clone(),
                run_id: Some(run.id.clone()),
                node_id: run.root_node_id.clone(),
                instance_id: run.provider_instance_id.clone(),
                payload: EventPayload::Run(run),
                ..Default::default()
            })?;
        }
        Ok(())
    }

    pub(crate) fn plan_queued_run_start(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_start_queued_run()
            .cloned()
            .unwrap_or_default();
        if plan.projection.active_run().is_some() {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "cannot start queued run while another run is active",
            ));
        }
        let Some(mut run) = plan.projection.run(&payload.run_id) else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("run {} not found", payload.run_id),
            ));
        };
        if run.status != RUN_QUEUED {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("run {} is not queued", payload.run_id),
            ));
        }
        run.queue_held = false;
        run.queue_position = Some(0);
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_RUN_UPDATED.to_string(),
            thread_id: run.thread_id.clone(),
            run_id: Some(run.id.clone()),
            node_id: run.root_node_id.clone(),
            instance_id: run.provider_instance_id.clone(),
            payload: EventPayload::Run(run),
            ..Default::default()
        })?;
        self.start_next_queued_run(plan)
    }

    pub(crate) fn plan_queued_message_promote_to_steer(
        &self,
        plan: &mut CommandPlan<'_>,
    ) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_promote_queued_to_steer()
            .cloned()
            .unwrap_or_default();
        let Some(mut queued) = plan.projection.run(&payload.run_id) else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("queued run {} not found", payload.run_id),
            ));
        };
        if queued.status != RUN_QUEUED {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("run {} is not queued", payload.run_id),
            ));
        }
        let Some(target) = plan.projection.run(&payload.target_run_id) else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("target run {} not found", payload.target_run_id),
            ));
        };
        if !run_status_is_active(&target.status) {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("target run {} is not active", payload.target_run_id),
            ));
        }

        // Cancel the queued placeholder and re-attach its message to steer the active run.
        queued.status = RUN_CANCELLED.to_string();
        queued.completed_at = Some(plan.now);
        queued.queue_held = false;
        queued.queue_position = None;
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_RUN_UPDATED.to_string(),
            thread_id: queued.thread_id.clone(),
            run_id: Some(queued.id.clone()),
            node_id: queued.root_node_id.clone(),
            instance_id: queued.provider_instance_id.clone(),
            payload: EventPayload::Run(queued.clone()),
            ..Default::default()
        })?;

        if let Some(mut msg) = plan
            .projection
            .messages
            .iter()
            .find(|m| m.id == queued.user_message_id)
            .cloned()
        {
            msg.run_id = Some(target.id.clone());
            msg.updated_at = plan.now;
            plan.emit_and_apply(EventSpec {
                event_type: EVENT_MESSAGE_UPDATED.to_string(),
                thread_id: target.thread_id.clone(),
                run_id: Some(target.id.clone()),
                node_id: target.root_node_id.clone(),
                instance_id: target.provider_instance_id.clone(),
                payload: EventPayload::ConversationMessage(msg),
                ..Default::default()
            })?;
        }

        let items = plan.projection.turn_items.clone();
        for mut item in items {
            if item.run_id.as_deref() == Some(queued.id.as_str()) && item.item_type == "user_message"
            {
                item.run_id = Some(target.id.clone());
                item.node_id = target.root_node_id.clone();
                item.status = TURN_ITEM_COMPLETED.to_string();
                item.completed_at = Some(plan.now);
                item.updated_at = plan.now;
                plan.emit_and_apply(EventSpec {
                    event_type: EVENT_TURN_ITEM_UPDATED.to_string(),
                    thread_id: target.thread_id.clone(),
                    run_id: Some(target.id.clone()),
                    node_id: target.root_node_id.clone(),
                    instance_id: target.provider_instance_id.clone(),
                    payload: EventPayload::TurnItem(item),
                    ..Default::default()
                })?;
            }
        }
        Ok(())
    }

    pub(crate) fn plan_checkpoint_rollback(
        &self,
        plan: &mut CommandPlan<'_>,
    ) -> Result<(), Error> {
        if plan.projection.active_run().is_some() {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "cannot rollback checkpoint while a run is active",
            ));
        }
        let payload = plan
            .command
            .payload
            .as_rollback_checkpoint()
            .cloned()
            .unwrap_or_default();
        let req = CheckpointRollbackRequest {
            request_id: plan.command.command_id.clone(),
            thread_id: plan.command.thread_id.clone(),
            scope_id: payload.scope_id.clone(),
            checkpoint_id: payload.checkpoint_id.clone(),
            restore_files: payload.restore_files,
            requested_at: plan.now,
        };
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_CHECKPOINT_ROLLBACK_REQUESTED.to_string(),
            thread_id: plan.command.thread_id.clone(),
            instance_id: plan.projection.thread.provider_instance_id.clone(),
            payload: EventPayload::CheckpointRollbackRequest(req.clone()),
            ..Default::default()
        })?;

        // Mark runs strictly after the target checkpoint as rolled_back if found.
        if let Some(target_run_ordinal) = plan
            .projection
            .runs
            .iter()
            .find(|r| r.checkpoint_id.as_deref() == Some(payload.checkpoint_id.as_str()))
            .map(|r| r.ordinal)
        {
            let runs = plan.projection.runs.clone();
            for mut run in runs {
                if run.ordinal > target_run_ordinal && run.status != RUN_ROLLED_BACK {
                    run.status = RUN_ROLLED_BACK.to_string();
                    run.completed_at = Some(plan.now);
                    plan.emit_and_apply(EventSpec {
                        event_type: EVENT_RUN_UPDATED.to_string(),
                        thread_id: run.thread_id.clone(),
                        run_id: Some(run.id.clone()),
                        node_id: run.root_node_id.clone(),
                        instance_id: run.provider_instance_id.clone(),
                        payload: EventPayload::Run(run),
                        ..Default::default()
                    })?;
                }
            }
        }

        plan.effect(
            EFFECT_CHECKPOINT_ROLLBACK,
            format!(
                "effect:{}:checkpoint.rollback:{}",
                plan.command.command_id, payload.checkpoint_id
            ),
            EffectPayload::CheckpointRollback(req),
        );
        Ok(())
    }

    pub(crate) fn plan_thread_merge_back(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_merge_back_thread()
            .cloned()
            .unwrap_or_default();
        let target_snapshot = self
            .store
            .snapshot(&payload.target_thread_id)
            .map_err(|err| {
                Error::with_detail(
                    err.kind,
                    format!("load merge target {}: {}", payload.target_thread_id, err),
                )
            })?;
        plan.expected_sequences.insert(
            payload.target_thread_id.clone(),
            target_snapshot.snapshot_sequence,
        );

        let transfer_id = format!(
            "context-transfer:merge-back:{}",
            encode_id_part(&plan.command.command_id)
        );
        let transfer = ContextTransfer {
            id: transfer_id,
            transfer_type: "merge_back".to_string(),
            source_thread_id: plan.command.thread_id.clone(),
            target_thread_id: payload.target_thread_id.clone(),
            source_point: ContextSourcePoint {
                thread_id: plan.command.thread_id.clone(),
                ..Default::default()
            },
            base_point: None,
            source_provider_instance_id: Some(plan.projection.thread.provider_instance_id.clone()),
            target_provider_instance_id: Some(
                target_snapshot.projection.thread.provider_instance_id.clone(),
            ),
            target_run_id: None,
            status: "completed".to_string(),
            resolution: None,
            created_by: ACTOR_USER.to_string(),
            error: if payload.summary.is_empty() {
                None
            } else {
                Some(payload.summary.clone())
            },
            created_at: plan.now,
            updated_at: plan.now,
            consumed_at: Some(plan.now),
        };

        plan.emit(EventSpec {
            event_type: EVENT_CONTEXT_TRANSFER_CREATED.to_string(),
            thread_id: payload.target_thread_id.clone(),
            instance_id: target_snapshot.projection.thread.provider_instance_id.clone(),
            payload: EventPayload::ContextTransfer(transfer.clone()),
            ..Default::default()
        })?;
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_CONTEXT_TRANSFER_CREATED.to_string(),
            thread_id: plan.command.thread_id.clone(),
            instance_id: plan.projection.thread.provider_instance_id.clone(),
            payload: EventPayload::ContextTransfer(transfer),
            ..Default::default()
        })?;
        Ok(())
    }

    pub(crate) fn plan_subagent_stop(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_stop_subagent()
            .cloned()
            .unwrap_or_default();
        let Some(mut subagent) = plan
            .projection
            .subagents
            .iter()
            .find(|s| s.id == payload.subagent_id)
            .cloned()
        else {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("subagent {} not found", payload.subagent_id),
            ));
        };
        if subagent.status == NODE_COMPLETED
            || subagent.status == NODE_CANCELLED
            || subagent.status == NODE_INTERRUPTED
            || subagent.status == NODE_FAILED
        {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                format!("subagent {} is already terminal", subagent.id),
            ));
        }

        subagent.status = NODE_INTERRUPTED.to_string();
        subagent.completed_at = Some(plan.now);
        subagent.updated_at = plan.now;
        let subagent_id = subagent.id.clone();
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_SUBAGENT_UPDATED.to_string(),
            thread_id: plan.command.thread_id.clone(),
            node_id: Some(subagent_id.clone()),
            instance_id: plan.projection.thread.provider_instance_id.clone(),
            payload: EventPayload::Subagent(subagent),
            ..Default::default()
        })?;

        if let Some(mut node) = plan.projection.node(&subagent_id) {
            node.status = NODE_INTERRUPTED.to_string();
            node.completed_at = Some(plan.now);
            plan.emit_and_apply(EventSpec {
                event_type: EVENT_NODE_UPDATED.to_string(),
                thread_id: node.thread_id.clone(),
                run_id: node.run_id.clone(),
                node_id: Some(node.id.clone()),
                instance_id: plan.projection.thread.provider_instance_id.clone(),
                payload: EventPayload::ExecutionNode(node),
                ..Default::default()
            })?;
        }

        plan.effect(
            EFFECT_SUBAGENT_STOP,
            format!(
                "effect:{}:subagent.stop:{}",
                plan.command.command_id, subagent_id
            ),
            EffectPayload::SubagentStop(payload),
        );
        Ok(())
    }

    pub(crate) fn plan_thread_stop(&self, plan: &mut CommandPlan<'_>) -> Result<(), Error> {
        let payload = plan
            .command
            .payload
            .as_stop_thread()
            .cloned()
            .unwrap_or_default();
        let active_runs: Vec<Run> = plan
            .projection
            .runs
            .iter()
            .filter(|r| run_status_is_active(&r.status) || r.status == RUN_QUEUED)
            .cloned()
            .collect();
        if active_runs.is_empty() {
            return Err(Error::with_detail(
                ErrorKind::CommandRejected,
                "no active or queued runs to stop",
            ));
        }

        for mut run in active_runs {
            if run.status == RUN_QUEUED {
                run.status = RUN_CANCELLED.to_string();
                run.completed_at = Some(plan.now);
                run.queue_held = false;
                plan.emit_and_apply(EventSpec {
                    event_type: EVENT_RUN_UPDATED.to_string(),
                    thread_id: run.thread_id.clone(),
                    run_id: Some(run.id.clone()),
                    node_id: run.root_node_id.clone(),
                    instance_id: run.provider_instance_id.clone(),
                    payload: EventPayload::Run(run),
                    ..Default::default()
                })?;
                continue;
            }

            // Emit interrupt effect for active run if provider turn/session is attached.
            if let Some(ref ptid) = run.provider_thread_id {
                if let Some(pt) = plan.projection.provider_thread(ptid) {
                    if let Some(ref session_id) = pt.provider_session_id {
                        let turn_id = run
                            .active_attempt_id
                            .as_ref()
                            .and_then(|aid| {
                                latest_provider_turn_for_attempt(
                                    &plan.projection.provider_turns,
                                    aid,
                                )
                            })
                            .map(|t| t.id)
                            .unwrap_or_default();
                        if !turn_id.is_empty() {
                            plan.effect(
                                EFFECT_PROVIDER_TURN_INTERRUPT,
                                format!(
                                    "effect:{}:provider-turn.interrupt:{}",
                                    plan.command.command_id, turn_id
                                ),
                                EffectPayload::TurnInterrupt(TurnInterruptEffect {
                                    provider_session_id: session_id.clone(),
                                    provider_thread_id: pt.id,
                                    provider_turn_id: turn_id,
                                    reason: payload.reason.clone(),
                                }),
                            );
                        }
                    }
                }
            }

            if payload.force {
                run.status = RUN_INTERRUPTED.to_string();
                run.completed_at = Some(plan.now);
                plan.emit_and_apply(EventSpec {
                    event_type: EVENT_RUN_UPDATED.to_string(),
                    thread_id: run.thread_id.clone(),
                    run_id: Some(run.id.clone()),
                    node_id: run.root_node_id.clone(),
                    instance_id: run.provider_instance_id.clone(),
                    payload: EventPayload::Run(run.clone()),
                    ..Default::default()
                })?;
                if let Some(ref root_id) = run.root_node_id {
                    if let Some(mut node) = plan.projection.node(root_id) {
                        node.status = NODE_INTERRUPTED.to_string();
                        node.completed_at = Some(plan.now);
                        plan.emit_and_apply(EventSpec {
                            event_type: EVENT_NODE_UPDATED.to_string(),
                            thread_id: node.thread_id.clone(),
                            run_id: node.run_id.clone(),
                            node_id: Some(node.id.clone()),
                            instance_id: run.provider_instance_id.clone(),
                            payload: EventPayload::ExecutionNode(node),
                            ..Default::default()
                        })?;
                    }
                }
            }
        }

        let mut thread = plan.projection.thread.clone();
        thread.updated_at = plan.now;
        let thread_id = thread.id.clone();
        let instance_id = thread.provider_instance_id.clone();
        plan.emit_and_apply(EventSpec {
            event_type: EVENT_THREAD_STOPPED.to_string(),
            thread_id,
            instance_id,
            payload: EventPayload::Thread(thread),
            ..Default::default()
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{Duration, Utc};

    use crate::orchestration::command::*;
    use crate::orchestration::orchestrator::Orchestrator;
    use crate::orchestration::output_hub::{CommandOutputHub, CommandOutputMode};
    use crate::orchestration::pubsub::{EventBus, OrchestrationNotification};
    use crate::orchestration::search::{SearchStore, ThreadSearchQuery};
    use crate::orchestration::sqlite::SqliteStore;
    use crate::orchestration::store::Store;
    use crate::orchestration::types::*;

    fn create_test_thread(orch: &Orchestrator, id: &str, project_id: &str, title: &str) {
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_CREATE.to_string(),
            command_id: format!("cmd-create-{id}"),
            thread_id: id.to_string(),
            payload: CommandPayload::CreateThread(CreateThread {
                project_id: project_id.to_string(),
                title: title.to_string(),
                model_selection: ModelSelection {
                    instance_id: "codex".to_string(),
                    model: "gpt-5.3-codex".to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .expect("create thread");
    }

    #[test]
    fn thread_triage_commands_update_projection_and_roundtrip_sqlite() {
        let store = Arc::new(SqliteStore::open(":memory:").unwrap());
        let bus = Arc::new(EventBus::new());
        let sub = bus.subscribe();
        let orch = Orchestrator::new(Arc::clone(&store) as Arc<dyn Store>).with_event_bus(bus);

        create_test_thread(&orch, "t-1", "proj-a", "Initial title");

        // Pin & reorder
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_PIN.to_string(),
            command_id: "c-pin".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_PIN_REORDER.to_string(),
            command_id: "c-pin-order".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::ReorderThread(ReorderThread {
                order_key: "a0".to_string(),
            }),
        })
        .unwrap();
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_ACTIVE_REORDER.to_string(),
            command_id: "c-act-order".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::ReorderThread(ReorderThread {
                order_key: "b1".to_string(),
            }),
        })
        .unwrap();

        // Tags & metadata
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_TAG_SET.to_string(),
            command_id: "c-tags".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::SetThreadTags(SetThreadTags {
                tags: vec!["bug".into(), "urgent".into(), "bug".into()],
            }),
        })
        .unwrap();
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_METADATA_UPDATE.to_string(),
            command_id: "c-meta".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::UpdateThreadMetadata(UpdateThreadMetadata {
                title: Some("Renamed thread".into()),
                branch: Some(Some("feat/v2".into())),
                worktree_path: None,
            }),
        })
        .unwrap();

        // Mark unread -> visit
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_MARK_UNREAD.to_string(),
            command_id: "c-unread".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();
        assert!(orch.snapshot("t-1").unwrap().projection.thread.unread);
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_VISIT.to_string(),
            command_id: "c-visit".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();
        assert!(!orch.snapshot("t-1").unwrap().projection.thread.unread);

        // Snooze timed & indefinite -> unsnooze
        let until = Utc::now() + Duration::hours(2);
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_SNOOZE.to_string(),
            command_id: "c-snz1".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::SnoozeThread(SnoozeThread {
                until: Some(until),
                indefinite: false,
            }),
        })
        .unwrap();
        assert!(orch.snapshot("t-1").unwrap().projection.thread.snoozed_until.is_some());
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_SNOOZE.to_string(),
            command_id: "c-snz2".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::SnoozeThread(SnoozeThread {
                until: None,
                indefinite: true,
            }),
        })
        .unwrap();
        assert!(orch.snapshot("t-1").unwrap().projection.thread.snoozed_indefinitely);
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_UNSNOOZE.to_string(),
            command_id: "c-unsnz".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();

        // Auto-settle disable -> auto-settle rejected -> manual settle -> unsettle
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_AUTO_SETTLE_SET.to_string(),
            command_id: "c-as-off".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::AutoSettleSetting(AutoSettleSetting { enabled: false }),
        })
        .unwrap();
        assert!(orch
            .dispatch(Command {
                command_type: COMMAND_THREAD_AUTO_SETTLE.to_string(),
                command_id: "c-as-try".to_string(),
                thread_id: "t-1".to_string(),
                payload: CommandPayload::None,
            })
            .is_err());
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_SETTLE.to_string(),
            command_id: "c-settle".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();
        assert!(orch.snapshot("t-1").unwrap().projection.thread.settled_at.is_some());
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_UNSETTLE.to_string(),
            command_id: "c-unsettle".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::None,
        })
        .unwrap();

        // Interaction mode & model selection
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_INTERACTION_MODE_SET.to_string(),
            command_id: "c-imode".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::InteractionModeChange(InteractionModeChange {
                interaction_mode: INTERACTION_PLAN.to_string(),
            }),
        })
        .unwrap();
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_MODEL_SELECTION_SET.to_string(),
            command_id: "c-model".to_string(),
            thread_id: "t-1".to_string(),
            payload: CommandPayload::ModelSelectionChange(ModelSelectionChange {
                model_selection: ModelSelection {
                    instance_id: "claude".to_string(),
                    model: "claude-sonnet-4-6".to_string(),
                    ..Default::default()
                },
            }),
        })
        .unwrap();

        let snap = orch.snapshot("t-1").unwrap();
        let t = &snap.projection.thread;
        assert_eq!(t.title, "Renamed thread");
        assert_eq!(t.branch.as_deref(), Some("feat/v2"));
        assert_eq!(t.tags, vec!["bug", "urgent"]);
        assert_eq!(t.pin_order_key.as_deref(), Some("a0"));
        assert_eq!(t.active_order_key.as_deref(), Some("b1"));
        assert_eq!(t.interaction_mode, INTERACTION_PLAN);
        assert_eq!(t.model_selection.model, "claude-sonnet-4-6");
        assert!(t.settled_at.is_none());

        // EventBus received live notifications
        let notifs = sub.drain();
        assert!(notifs.iter().any(|n| matches!(
            n,
            OrchestrationNotification::EventsCommitted { thread_id, .. } if thread_id == "t-1"
        )));
    }

    #[test]
    fn queued_run_edit_reorder_promote_and_force_stop_and_clear() {
        let orch = Orchestrator::new_in_memory();
        create_test_thread(&orch, "t-q", "proj-1", "Queue test");

        // Start active run 1
        orch.dispatch(Command {
            command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
            command_id: "c-m1".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::DispatchMessage(DispatchMessage {
                message_id: "m1".to_string(),
                text: "first".to_string(),
                dispatch_mode: DispatchMode {
                    mode_type: DISPATCH_START_IMMEDIATELY.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();

        // Queue run 2 and run 3
        orch.dispatch(Command {
            command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
            command_id: "c-m2".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::DispatchMessage(DispatchMessage {
                message_id: "m2".to_string(),
                text: "second".to_string(),
                dispatch_mode: DispatchMode {
                    mode_type: DISPATCH_QUEUE_AFTER_ACTIVE.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();
        orch.dispatch(Command {
            command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
            command_id: "c-m3".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::DispatchMessage(DispatchMessage {
                message_id: "m3".to_string(),
                text: "third".to_string(),
                dispatch_mode: DispatchMode {
                    mode_type: DISPATCH_QUEUE_AFTER_ACTIVE.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();

        let snap = orch.snapshot("t-q").unwrap();
        let r1 = snap.projection.runs[0].id.clone();
        let r2 = snap.projection.runs[1].id.clone();
        let r3 = snap.projection.runs[2].id.clone();

        // Edit queued run 2
        orch.dispatch(Command {
            command_type: COMMAND_QUEUED_RUN_EDIT.to_string(),
            command_id: "c-edit2".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::EditQueuedRun(EditQueuedRun {
                run_id: r2.clone(),
                text: "second-edited".to_string(),
                attachments: Vec::new(),
            }),
        })
        .unwrap();
        let msg2 = orch
            .snapshot("t-q")
            .unwrap()
            .projection
            .messages
            .into_iter()
            .find(|m| m.id == "m2")
            .unwrap();
        assert_eq!(msg2.text, "second-edited");

        // Reorder queued runs: r3 before r2
        orch.dispatch(Command {
            command_type: COMMAND_QUEUED_RUN_REORDER.to_string(),
            command_id: "c-reord".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::ReorderQueuedRuns(ReorderQueuedRuns {
                run_ids: vec![r3.clone(), r2.clone()],
            }),
        })
        .unwrap();
        let snap = orch.snapshot("t-q").unwrap();
        assert_eq!(snap.projection.run(&r3).unwrap().queue_position, Some(1));
        assert_eq!(snap.projection.run(&r2).unwrap().queue_position, Some(2));

        // Promote r2 to steer r1
        orch.dispatch(Command {
            command_type: COMMAND_QUEUED_MESSAGE_PROMOTE_TO_STEER.to_string(),
            command_id: "c-steer".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::PromoteQueuedToSteer(PromoteQueuedToSteer {
                run_id: r2.clone(),
                target_run_id: r1.clone(),
            }),
        })
        .unwrap();
        assert_eq!(
            orch.snapshot("t-q").unwrap().projection.run(&r2).unwrap().status,
            RUN_CANCELLED
        );

        // Force stop active thread (stops r1 + cancels r3)
        orch.dispatch(Command {
            command_type: COMMAND_THREAD_STOP.to_string(),
            command_id: "c-stop".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::StopThread(StopThread {
                reason: "user_abort".to_string(),
                force: true,
            }),
        })
        .unwrap();
        let snap = orch.snapshot("t-q").unwrap();
        assert!(snap.projection.active_run().is_none());
        assert_eq!(snap.projection.run(&r1).unwrap().status, RUN_INTERRUPTED);
        assert_eq!(snap.projection.run(&r3).unwrap().status, RUN_CANCELLED);

        // Detach provider session (/clear) now succeeds
        orch.dispatch(Command {
            command_type: COMMAND_PROVIDER_SESSION_DETACH.to_string(),
            command_id: "c-clear".to_string(),
            thread_id: "t-q".to_string(),
            payload: CommandPayload::DetachProviderSession(DetachProviderSession {
                reason: "user_clear".to_string(),
            }),
        })
        .unwrap();
        assert!(orch
            .snapshot("t-q")
            .unwrap()
            .projection
            .thread
            .active_provider_thread_id
            .is_none());
    }

    #[test]
    fn checkpoint_rollback_and_merge_back() {
        let orch = Orchestrator::new_in_memory();
        create_test_thread(&orch, "t-main", "proj-1", "Main thread");
        create_test_thread(&orch, "t-side", "proj-1", "Side chat");

        let rb = orch
            .dispatch(Command {
                command_type: COMMAND_CHECKPOINT_ROLLBACK.to_string(),
                command_id: "c-rb".to_string(),
                thread_id: "t-main".to_string(),
                payload: CommandPayload::RollbackCheckpoint(RollbackCheckpoint {
                    scope_id: "scope-1".to_string(),
                    checkpoint_id: "cp-1".to_string(),
                    restore_files: true,
                }),
            })
            .unwrap();
        assert_eq!(rb.effects.len(), 1);
        assert_eq!(rb.effects[0].kind, EFFECT_CHECKPOINT_ROLLBACK);

        orch.dispatch(Command {
            command_type: COMMAND_THREAD_MERGE_BACK.to_string(),
            command_id: "c-merge".to_string(),
            thread_id: "t-side".to_string(),
            payload: CommandPayload::MergeBackThread(MergeBackThread {
                target_thread_id: "t-main".to_string(),
                summary: "Side investigation result".to_string(),
            }),
        })
        .unwrap();
        let main_snap = orch.snapshot("t-main").unwrap();
        assert_eq!(main_snap.projection.context_transfers.len(), 1);
        assert_eq!(main_snap.projection.context_transfers[0].transfer_type, "merge_back");
    }

    #[test]
    fn sqlite_fts5_search_and_phrase_matching() {
        let store = Arc::new(SqliteStore::open(":memory:").unwrap());
        let orch = Orchestrator::new(Arc::clone(&store) as Arc<dyn Store>);

        create_test_thread(&orch, "t-a", "proj-1", "Fix authentication redirect loop");
        create_test_thread(&orch, "t-b", "proj-2", "Database migration");
        orch.dispatch(Command {
            command_type: COMMAND_MESSAGE_DISPATCH.to_string(),
            command_id: "c-msg-b".to_string(),
            thread_id: "t-b".to_string(),
            payload: CommandPayload::DispatchMessage(DispatchMessage {
                message_id: "m-b1".to_string(),
                text: "Please check the exact phrase alpha beta gamma in logs".to_string(),
                dispatch_mode: DispatchMode {
                    mode_type: DISPATCH_DEFER_START.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        })
        .unwrap();

        // Title search
        let hits = store
            .search_threads(&ThreadSearchQuery {
                query: "authentication".to_string(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].thread_id, "t-a");

        // Quoted exact phrase search in message body
        let phrase_hits = store
            .search_threads(&ThreadSearchQuery {
                query: "\"alpha beta\"".to_string(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(phrase_hits.len(), 1);
        assert_eq!(phrase_hits[0].thread_id, "t-b");
        assert_eq!(phrase_hits[0].message_id.as_deref(), Some("m-b1"));

        // Reversed phrase should not match exact phrase
        let no_hits = store
            .search_threads(&ThreadSearchQuery {
                query: "\"beta alpha\"".to_string(),
                ..Default::default()
            })
            .unwrap();
        assert!(no_hits.is_empty());

        // Project scoping
        let scoped = store
            .search_threads(&ThreadSearchQuery {
                query: "\"alpha beta\"".to_string(),
                project_id: Some("proj-1".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert!(scoped.is_empty());

        // In-thread search
        let in_thread = store.search_in_thread("t-b", "gamma").unwrap();
        assert_eq!(in_thread.len(), 1);
        assert!(in_thread[0].snippet.contains("gamma"));
    }

    #[test]
    fn command_output_hub_streams_and_caps_buffer() {
        let hub = CommandOutputHub::new(16);
        let sub = hub.subscribe("t-1", "item-1");

        hub.append("t-1", "item-1", "0123456789");
        hub.append("t-1", "item-1", "abcdefghij");
        hub.finish("t-1", "item-1");

        let frames = sub.drain();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].mode, CommandOutputMode::Append);
        assert_eq!(frames[1].mode, CommandOutputMode::Replace);
        assert!(frames[1].truncated);
        assert_eq!(frames[1].data.len(), 16);
        assert!(!frames[2].running);

        let snap = hub.snapshot("t-1", "item-1").unwrap();
        assert_eq!(snap.data, "456789abcdefghij");
        assert!(!snap.running);
        assert!(snap.truncated);

        hub.clear_thread("t-1");
        assert!(hub.snapshot("t-1", "item-1").is_none());
    }
}
