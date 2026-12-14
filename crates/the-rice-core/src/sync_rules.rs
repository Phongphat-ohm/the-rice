use serde::{Deserialize, Serialize};

use crate::custom_milling::CustomMillingOrderStatus;
use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TicketStatus {
    PendingOut,
    Completed,
    Voided,
}

impl TicketStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PendingOut => "pending_out",
            Self::Completed => "completed",
            Self::Voided => "voided",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "pending_out" => Ok(Self::PendingOut),
            "completed" => Ok(Self::Completed),
            "voided" => Ok(Self::Voided),
            _ => Err(CoreError::Validation(format!(
                "สถานะใบชั่งไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    Unpaid,
    Paid,
    Voided,
}

impl PaymentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unpaid => "unpaid",
            Self::Paid => "paid",
            Self::Voided => "voided",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "unpaid" => Ok(Self::Unpaid),
            "paid" => Ok(Self::Paid),
            "voided" => Ok(Self::Voided),
            _ => Err(CoreError::Validation(format!(
                "สถานะการชำระเงินไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

/// Enforce the weigh ticket lifecycle state machine:
/// - `pending_out` -> `completed` | `voided`
/// - `completed` -> `voided`
/// - `voided` -> terminal (no transitions allowed)
pub fn validate_ticket_transition(current: TicketStatus, next: TicketStatus) -> CoreResult<()> {
    match (current, next) {
        (TicketStatus::PendingOut, TicketStatus::Completed)
        | (TicketStatus::PendingOut, TicketStatus::Voided)
        | (TicketStatus::Completed, TicketStatus::Voided) => Ok(()),
        (TicketStatus::Voided, _) => Err(CoreError::Validation(
            "เอกสารนี้ถูกยกเลิกไปแล้ว ไม่สามารถเปลี่ยนสถานะได้".into(),
        )),
        (TicketStatus::Completed, TicketStatus::PendingOut) => Err(CoreError::Validation(
            "ไม่สามารถย้อนสถานะบิลที่ชั่งสำเร็จแล้วกลับเป็นรอชั่งออกได้".into(),
        )),
        (TicketStatus::Completed, TicketStatus::Completed) => Err(CoreError::Validation(
            "รายการนี้ไม่ได้อยู่ในสถานะรอชั่งออก".into(),
        )),
        (TicketStatus::PendingOut, TicketStatus::PendingOut) => Ok(()),
    }
}

/// Enforce payment status transitions aligned with ticket lifecycle.
pub fn validate_payment_transition(
    ticket_status: TicketStatus,
    current_payment: PaymentStatus,
    next_payment: PaymentStatus,
    confirm_paid_void: bool,
) -> CoreResult<()> {
    match (current_payment, next_payment) {
        (PaymentStatus::Unpaid, PaymentStatus::Paid) => {
            if ticket_status != TicketStatus::Completed {
                return Err(CoreError::Validation(
                    "สามารถทำรายการจ่าย/รับเงินได้เฉพาะบิลที่ชั่งออกสำเร็จแล้วเท่านั้น".into(),
                ));
            }
            Ok(())
        }
        (PaymentStatus::Paid, PaymentStatus::Paid) => Err(CoreError::Validation(
            "บิลนี้ทำรายการจ่าย/รับเงินไปแล้ว".into(),
        )),
        (PaymentStatus::Paid, PaymentStatus::Voided) => {
            if !confirm_paid_void {
                return Err(CoreError::Validation(
                    "บิลนี้บันทึกการชำระเงินแล้ว กรุณายืนยันการยกเลิกและระบุเหตุผลการคืนเงินก่อนดำเนินการ"
                        .into(),
                ));
            }
            Ok(())
        }
        (PaymentStatus::Unpaid, PaymentStatus::Voided) => Ok(()),
        (PaymentStatus::Voided, _) => Err(CoreError::Validation(
            "บิลที่ยกเลิกแล้วไม่สามารถเปลี่ยนแปลงสถานะการเงินได้".into(),
        )),
        (PaymentStatus::Paid, PaymentStatus::Unpaid) => Err(CoreError::Validation(
            "ไม่สามารถย้อนสถานะบิลที่ชำระเงินแล้วกลับเป็นยังไม่ชำระได้".into(),
        )),
        (PaymentStatus::Unpaid, PaymentStatus::Unpaid) => Ok(()),
    }
}

/// Hybrid Conflict Policy categories per entity table (Q7-Q8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncEntityClass {
    /// `stock_movements`, `audit_logs`, `milling_revisions`,
    /// `custom_milling_run_orders`, `custom_milling_byproducts`, `custom_milling_pickups`
    AppendOnly,
    /// `weigh_tickets`, `milling_batches`,
    /// `custom_milling_orders`, `custom_milling_bags`, `custom_milling_runs`
    StateMachine,
    /// `companies`, `products`, `warehouses`, `users`, `roles`, `app_settings`,
    /// `custom_milling_customers`
    LastWriteWins,
}

/// Classify a syncable table into its Hybrid Conflict Policy category.
pub fn sync_entity_class_for_table(table: &str) -> Option<SyncEntityClass> {
    match table {
        "stock_movements"
        | "audit_logs"
        | "milling_revisions"
        | "custom_milling_run_orders"
        | "custom_milling_byproducts"
        | "custom_milling_pickups" => Some(SyncEntityClass::AppendOnly),
        "weigh_tickets"
        | "milling_batches"
        | "custom_milling_orders"
        | "custom_milling_bags"
        | "custom_milling_runs" => Some(SyncEntityClass::StateMachine),
        "companies"
        | "products"
        | "warehouses"
        | "users"
        | "roles"
        | "app_settings"
        | "custom_milling_customers" => Some(SyncEntityClass::LastWriteWins),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum ConflictDecision {
    Apply,
    IgnoreDuplicate,
    Conflict { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TicketSyncSnapshot {
    pub status: TicketStatus,
    pub payment_status: PaymentStatus,
    pub version: i64,
    pub net_weight: f64,
    pub net_amount: f64,
    pub origin_device_id: String,
}

/// Append-only ledger rule (`stock_movements`, `audit_logs`, `milling_revisions`):
/// Deduplicate by UUID/event_id; never overwrite historical rows.
pub fn evaluate_append_only(already_exists: bool) -> ConflictDecision {
    if already_exists {
        ConflictDecision::IgnoreDuplicate
    } else {
        ConflictDecision::Apply
    }
}

/// Master-data Last-Write-Wins (LWW) rule (`companies`, `products`, `warehouses`, etc.):
/// Newer RFC3339 `updated_at` wins; deterministic tie-breaker on `device_id` when equal.
pub fn evaluate_lww_conflict(
    local_updated_at: &str,
    local_device_id: &str,
    incoming_updated_at: &str,
    incoming_device_id: &str,
) -> ConflictDecision {
    match incoming_updated_at.cmp(local_updated_at) {
        std::cmp::Ordering::Greater => ConflictDecision::Apply,
        std::cmp::Ordering::Less => ConflictDecision::IgnoreDuplicate,
        std::cmp::Ordering::Equal => {
            if incoming_device_id > local_device_id {
                ConflictDecision::Apply
            } else {
                ConflictDecision::IgnoreDuplicate
            }
        }
    }
}

/// Weigh-ticket State Machine + Conflict Queue evaluation for multi-device Cloud Sync:
/// - Identical replay -> `IgnoreDuplicate`
/// - `paid` vs `voided` concurrent divergence -> `Conflict`
/// - Two devices independently completing the same `pending_out` ticket with different weight/amount -> `Conflict`
/// - Monotonic forward progression -> `Apply`
/// - Stale/regressive state -> `IgnoreDuplicate` or `Conflict`
pub fn evaluate_ticket_sync_conflict(
    local: &TicketSyncSnapshot,
    incoming: &TicketSyncSnapshot,
) -> ConflictDecision {
    // 1. Exact idempotent replay
    if local.status == incoming.status
        && local.payment_status == incoming.payment_status
        && (local.net_weight - incoming.net_weight).abs() < 1e-6
        && (local.net_amount - incoming.net_amount).abs() < 1e-6
        && incoming.version <= local.version
    {
        return ConflictDecision::IgnoreDuplicate;
    }

    // 2. Paid vs Voided concurrent conflict (either direction)
    let local_paid_incoming_void = local.status == TicketStatus::Completed
        && local.payment_status == PaymentStatus::Paid
        && incoming.status == TicketStatus::Voided
        && incoming.version <= local.version;
    let local_void_incoming_paid = local.status == TicketStatus::Voided
        && incoming.status == TicketStatus::Completed
        && incoming.payment_status == PaymentStatus::Paid;

    if local_paid_incoming_void || local_void_incoming_paid {
        return ConflictDecision::Conflict {
            reason: "ความขัดแย้งระหว่างการชำระเงินและการยกเลิกบิลจากคนละเครื่อง (paid vs voided)"
                .into(),
        };
    }

    // 3. Concurrent double-completion with divergent weight or financial totals
    if local.status == TicketStatus::Completed
        && incoming.status == TicketStatus::Completed
        && ((local.net_weight - incoming.net_weight).abs() >= 1e-6
            || (local.net_amount - incoming.net_amount).abs() >= 1e-6)
    {
        return ConflictDecision::Conflict {
            reason: "บิลเดียวกันถูกปิดชั่งออกพร้อมกันจาก 2 เครื่องด้วยน้ำหนักหรือยอดเงินที่ต่างกัน".into(),
        };
    }

    // 4. Terminal voided state rejects older non-voided updates
    if local.status == TicketStatus::Voided && incoming.status != TicketStatus::Voided {
        return ConflictDecision::IgnoreDuplicate;
    }

    // 5. Monotonic forward transitions
    match (local.status, incoming.status) {
        (TicketStatus::PendingOut, TicketStatus::Completed)
        | (TicketStatus::PendingOut, TicketStatus::Voided)
        | (TicketStatus::Completed, TicketStatus::Voided) => ConflictDecision::Apply,
        (TicketStatus::Completed, TicketStatus::Completed) => {
            if local.payment_status == PaymentStatus::Unpaid
                && incoming.payment_status == PaymentStatus::Paid
            {
                ConflictDecision::Apply
            } else if incoming.version > local.version {
                ConflictDecision::Apply
            } else {
                ConflictDecision::IgnoreDuplicate
            }
        }
        (TicketStatus::PendingOut, TicketStatus::PendingOut) => {
            if incoming.version > local.version {
                ConflictDecision::Apply
            } else {
                ConflictDecision::IgnoreDuplicate
            }
        }
        (TicketStatus::Completed, TicketStatus::PendingOut) => ConflictDecision::IgnoreDuplicate,
        (TicketStatus::Voided, _) => ConflictDecision::IgnoreDuplicate,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMillingOrderSyncSnapshot {
    pub status: CustomMillingOrderStatus,
    pub version: i64,
    pub milled_rice_kg: f64,
    pub picked_up_kg: f64,
    pub origin_device_id: String,
}

/// Custom-milling order State Machine + Conflict Queue evaluation for multi-device Cloud Sync:
/// - Exact replay at same/lower version -> `IgnoreDuplicate`
/// - Concurrent `picked_up` vs `voided` divergence -> `Conflict`
/// - Concurrent milled rice weight divergence once `ready`/`partial_pickup`/`picked_up` -> `Conflict`
/// - Monotonic forward progression -> `Apply`
/// - Stale/regressive state -> `IgnoreDuplicate`
pub fn evaluate_cm_order_sync_conflict(
    local: &CustomMillingOrderSyncSnapshot,
    incoming: &CustomMillingOrderSyncSnapshot,
) -> ConflictDecision {
    use CustomMillingOrderStatus::*;

    // 1. Exact idempotent replay
    if local.status == incoming.status
        && (local.milled_rice_kg - incoming.milled_rice_kg).abs() < 1e-6
        && (local.picked_up_kg - incoming.picked_up_kg).abs() < 1e-6
        && incoming.version <= local.version
    {
        return ConflictDecision::IgnoreDuplicate;
    }

    // 2. Concurrent picked_up vs voided conflict
    let local_picked_incoming_void = local.status == PickedUp
        && incoming.status == Voided
        && incoming.version <= local.version;
    let local_void_incoming_picked = local.status == Voided && incoming.status == PickedUp;
    if local_picked_incoming_void || local_void_incoming_picked {
        return ConflictDecision::Conflict {
            reason: "ความขัดแย้งระหว่างการรับข้าวสารคืนและการยกเลิกใบฝากสีจากคนละเครื่อง (picked_up vs voided)"
                .into(),
        };
    }

    // 3. Concurrent divergent milled rice output once milled
    let local_has_output = matches!(local.status, Ready | PartialPickup | PickedUp);
    let incoming_has_output = matches!(incoming.status, Ready | PartialPickup | PickedUp);
    if local_has_output
        && incoming_has_output
        && (local.milled_rice_kg - incoming.milled_rice_kg).abs() >= 1e-6
        && incoming.version <= local.version
    {
        return ConflictDecision::Conflict {
            reason: "ใบฝากสีเดียวกันถูกบันทึกน้ำหนักข้าวสารต่างกันพร้อมกันจากคนละเครื่อง".into(),
        };
    }

    // 4. Terminal voided rejects older non-voided updates
    if local.status == Voided && incoming.status != Voided {
        return ConflictDecision::IgnoreDuplicate;
    }

    // 5. Monotonic forward progression or newer version
    if incoming.status.rank() > local.status.rank() {
        return ConflictDecision::Apply;
    }
    if incoming.status == local.status
        && (incoming.version > local.version || incoming.picked_up_kg > local.picked_up_kg + 1e-6)
    {
        return ConflictDecision::Apply;
    }

    ConflictDecision::IgnoreDuplicate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ticket_state_machine_transitions() {
        // Valid forward transitions
        assert!(validate_ticket_transition(TicketStatus::PendingOut, TicketStatus::Completed).is_ok());
        assert!(validate_ticket_transition(TicketStatus::PendingOut, TicketStatus::Voided).is_ok());
        assert!(validate_ticket_transition(TicketStatus::Completed, TicketStatus::Voided).is_ok());

        // Invalid transitions
        assert!(validate_ticket_transition(TicketStatus::Completed, TicketStatus::PendingOut).is_err());
        assert!(validate_ticket_transition(TicketStatus::Completed, TicketStatus::Completed).is_err());
        assert!(validate_ticket_transition(TicketStatus::Voided, TicketStatus::PendingOut).is_err());
        assert!(validate_ticket_transition(TicketStatus::Voided, TicketStatus::Completed).is_err());
        assert!(validate_ticket_transition(TicketStatus::Voided, TicketStatus::Voided).is_err());
    }

    #[test]
    fn test_payment_transitions() {
        // Pay completed unpaid ticket -> ok
        assert!(validate_payment_transition(
            TicketStatus::Completed,
            PaymentStatus::Unpaid,
            PaymentStatus::Paid,
            false
        )
        .is_ok());

        // Pay pending_out ticket -> rejected
        assert!(validate_payment_transition(
            TicketStatus::PendingOut,
            PaymentStatus::Unpaid,
            PaymentStatus::Paid,
            false
        )
        .is_err());

        // Double pay -> rejected
        assert!(validate_payment_transition(
            TicketStatus::Completed,
            PaymentStatus::Paid,
            PaymentStatus::Paid,
            false
        )
        .is_err());

        // Void paid ticket requires explicit confirmation
        assert!(validate_payment_transition(
            TicketStatus::Completed,
            PaymentStatus::Paid,
            PaymentStatus::Voided,
            false
        )
        .is_err());
        assert!(validate_payment_transition(
            TicketStatus::Completed,
            PaymentStatus::Paid,
            PaymentStatus::Voided,
            true
        )
        .is_ok());

        // Voided payment is terminal
        assert!(validate_payment_transition(
            TicketStatus::Voided,
            PaymentStatus::Voided,
            PaymentStatus::Paid,
            false
        )
        .is_err());
    }

    #[test]
    fn test_append_only_idempotency() {
        assert_eq!(evaluate_append_only(false), ConflictDecision::Apply);
        assert_eq!(evaluate_append_only(true), ConflictDecision::IgnoreDuplicate);
    }

    #[test]
    fn test_lww_master_data_conflict_resolution() {
        assert_eq!(
            evaluate_lww_conflict(
                "2026-12-01T10:00:00+07:00",
                "dev-a",
                "2026-12-01T10:05:00+07:00",
                "dev-b"
            ),
            ConflictDecision::Apply
        );
        assert_eq!(
            evaluate_lww_conflict(
                "2026-12-01T10:05:00+07:00",
                "dev-a",
                "2026-12-01T10:00:00+07:00",
                "dev-b"
            ),
            ConflictDecision::IgnoreDuplicate
        );
        // Deterministic tie-breaker when timestamps are identical
        assert_eq!(
            evaluate_lww_conflict(
                "2026-12-01T10:00:00+07:00",
                "dev-a",
                "2026-12-01T10:00:00+07:00",
                "dev-b"
            ),
            ConflictDecision::Apply
        );
        assert_eq!(
            evaluate_lww_conflict(
                "2026-12-01T10:00:00+07:00",
                "dev-b",
                "2026-12-01T10:00:00+07:00",
                "dev-a"
            ),
            ConflictDecision::IgnoreDuplicate
        );
    }

    #[test]
    fn test_ticket_sync_conflict_detection() {
        let base_completed = TicketSyncSnapshot {
            status: TicketStatus::Completed,
            payment_status: PaymentStatus::Unpaid,
            version: 2,
            net_weight: 10000.0,
            net_amount: 120000.0,
            origin_device_id: "S1".into(),
        };

        // 1. Idempotent replay
        assert_eq!(
            evaluate_ticket_sync_conflict(&base_completed, &base_completed),
            ConflictDecision::IgnoreDuplicate
        );

        // 2. Forward payment update
        let paid = TicketSyncSnapshot {
            payment_status: PaymentStatus::Paid,
            version: 3,
            origin_device_id: "S2".into(),
            ..base_completed.clone()
        };
        assert_eq!(
            evaluate_ticket_sync_conflict(&base_completed, &paid),
            ConflictDecision::Apply
        );

        // 3. Concurrent paid (v3) vs voided (v3) -> Conflict
        let concurrent_void = TicketSyncSnapshot {
            status: TicketStatus::Voided,
            payment_status: PaymentStatus::Voided,
            version: 3,
            origin_device_id: "S1".into(),
            ..base_completed.clone()
        };
        assert!(matches!(
            evaluate_ticket_sync_conflict(&paid, &concurrent_void),
            ConflictDecision::Conflict { .. }
        ));
        assert!(matches!(
            evaluate_ticket_sync_conflict(&concurrent_void, &paid),
            ConflictDecision::Conflict { .. }
        ));

        // 4. Subsequent intentional void (v4 > v3) of a paid ticket -> Apply
        let intentional_void = TicketSyncSnapshot {
            version: 4,
            ..concurrent_void
        };
        assert_eq!(
            evaluate_ticket_sync_conflict(&paid, &intentional_void),
            ConflictDecision::Apply
        );

        // 5. Concurrent double-completion with different totals -> Conflict
        let divergent_completion = TicketSyncSnapshot {
            net_weight: 10500.0,
            net_amount: 126000.0,
            origin_device_id: "S2".into(),
            ..base_completed.clone()
        };
        assert!(matches!(
            evaluate_ticket_sync_conflict(&base_completed, &divergent_completion),
            ConflictDecision::Conflict { .. }
        ));
    }

    #[test]
    fn test_custom_milling_table_classification_and_sync_conflicts() {
        assert_eq!(
            sync_entity_class_for_table("custom_milling_customers"),
            Some(SyncEntityClass::LastWriteWins)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_orders"),
            Some(SyncEntityClass::StateMachine)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_bags"),
            Some(SyncEntityClass::StateMachine)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_runs"),
            Some(SyncEntityClass::StateMachine)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_run_orders"),
            Some(SyncEntityClass::AppendOnly)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_byproducts"),
            Some(SyncEntityClass::AppendOnly)
        );
        assert_eq!(
            sync_entity_class_for_table("custom_milling_pickups"),
            Some(SyncEntityClass::AppendOnly)
        );
        assert_eq!(sync_entity_class_for_table("unknown_table"), None);

        let ready = CustomMillingOrderSyncSnapshot {
            status: CustomMillingOrderStatus::Ready,
            version: 3,
            milled_rice_kg: 160.0,
            picked_up_kg: 0.0,
            origin_device_id: "S1".into(),
        };

        // 1. Idempotent replay
        assert_eq!(
            evaluate_cm_order_sync_conflict(&ready, &ready),
            ConflictDecision::IgnoreDuplicate
        );

        // 2. Forward transition to picked_up
        let picked = CustomMillingOrderSyncSnapshot {
            status: CustomMillingOrderStatus::PickedUp,
            version: 4,
            picked_up_kg: 160.0,
            origin_device_id: "S2".into(),
            ..ready.clone()
        };
        assert_eq!(
            evaluate_cm_order_sync_conflict(&ready, &picked),
            ConflictDecision::Apply
        );

        // 3. Concurrent picked_up (v4) vs voided (v4) -> Conflict
        let concurrent_void = CustomMillingOrderSyncSnapshot {
            status: CustomMillingOrderStatus::Voided,
            version: 4,
            origin_device_id: "S1".into(),
            ..ready.clone()
        };
        assert!(matches!(
            evaluate_cm_order_sync_conflict(&picked, &concurrent_void),
            ConflictDecision::Conflict { .. }
        ));
        assert!(matches!(
            evaluate_cm_order_sync_conflict(&concurrent_void, &picked),
            ConflictDecision::Conflict { .. }
        ));

        // 4. Subsequent intentional void (v5 > v4) -> Apply
        let intentional_void = CustomMillingOrderSyncSnapshot {
            version: 5,
            ..concurrent_void
        };
        assert_eq!(
            evaluate_cm_order_sync_conflict(&picked, &intentional_void),
            ConflictDecision::Apply
        );

        // 5. Concurrent divergent milled_rice_kg at same version -> Conflict
        let divergent_milled = CustomMillingOrderSyncSnapshot {
            milled_rice_kg: 175.0,
            origin_device_id: "S2".into(),
            ..ready.clone()
        };
        assert!(matches!(
            evaluate_cm_order_sync_conflict(&ready, &divergent_milled),
            ConflictDecision::Conflict { .. }
        ));
    }
}
