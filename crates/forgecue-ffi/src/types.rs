//! Zero-duplication UniFFI remote bindings for all shared `forgecue-bridge` DTOs.
//!
//! Every record and [`FfiStateEvent`] is declared once in [`forgecue_bridge::for_each_bridge_dto!`]
//! and bound directly into the `forgecue_ffi` UniFFI component via `#[uniffi::remote]`, keeping
//! exact Swift type names (`FfiNotification`, `FfiAccount`, `FfiStateEvent`, etc.) with zero
//! mirror structs or `From` conversion allocations.

use std::sync::Arc;

use forgecue_bridge::{
    BridgeAccount, BridgeAccountNotifications, BridgeAccountWebUrls, BridgeActionEligibility,
    BridgeActionFailure, BridgeActionReport, BridgeBatchDoneItem, BridgeBatchDoneSummary,
    BridgeCapabilities, BridgeCoalescedBatch, BridgeConfigStatus, BridgeContainerSummary,
    BridgeDateGroup, BridgeDeliveryPlan, BridgeDeviceFlowPollResult, BridgeDeviceFlowSession,
    BridgeDiscoveredGhCliAccount, BridgeEngineConfig, BridgeErrorInfo, BridgeFacetCounts,
    BridgeFacetEntry, BridgeIssueField, BridgeLabel, BridgeLanguageDescriptor, BridgeNotification,
    BridgeNotificationGroup, BridgeOAuthScopeStatus, BridgeProviderDescriptor, BridgeQueryParams,
    BridgeReactionGroup, BridgeRelativeTime, BridgeRepositoryGroup, BridgeReviewer, BridgeRgb,
    BridgeShortcut, BridgeStateEvent, BridgeStateSnapshot, BridgeSyncProgress, NotificationKey,
};

macro_rules! bind_remote_uniffi_dtos {
    (
        records {
            $(
                $(#[doc = $sdoc:literal])*
                serde($($sserde:tt)*)
                struct $name:ident => $ffi_alias:ident ($ffi_name:literal) {
                    $(
                        $(#[doc = $fdoc:literal])*
                        $(@serde($($fserde:tt)*))?
                        $(@uniffi($($funiffi:tt)*))?
                        $field:ident : $fty:ty
                    ),* $(,)?
                }
            )*
        }
        enums {
            $(
                $(#[doc = $edoc:literal])*
                serde($($eserde:tt)*)
                enum $ename:ident => $effi_alias:ident ($effi_name:literal) {
                    $(
                        serde($($vserde:tt)*)
                        $variant:ident {
                            $(
                                $vfield:ident : $vfty:ty
                            ),* $(,)?
                        }
                    ),* $(,)?
                }
            )*
        }
    ) => {
        $(
            #[uniffi::remote(Record)]
            $(#[doc = $sdoc])*
            #[uniffi(name = $ffi_name)]
            pub struct $name {
                $(
                    $(#[doc = $fdoc])*
                    $(#[uniffi($($funiffi)*)])?
                    pub $field: $fty,
                )*
            }

            pub type $ffi_alias = $name;
        )*
        $(
            #[uniffi::remote(Enum)]
            $(#[doc = $edoc])*
            #[uniffi(name = $effi_name)]
            pub enum $ename {
                $(
                    $variant {
                        $(
                            $vfield: $vfty,
                        )*
                    },
                )*
            }

            pub type $effi_alias = $ename;
        )*
    };
}

forgecue_bridge::for_each_bridge_dto!(bind_remote_uniffi_dtos);

/// Opaque UniFFI handle wrapping [`BridgeDeviceFlowSession`].
///
/// The confidential `device_code` stays strictly inside Rust memory and is never exposed
/// across FFI or formatted in `Debug`.
#[derive(Debug, uniffi::Object)]
pub struct FfiDeviceFlowSession {
    pub(crate) inner: BridgeDeviceFlowSession,
}

impl FfiDeviceFlowSession {
    pub(crate) fn from_bridge(session: BridgeDeviceFlowSession) -> Arc<Self> {
        Arc::new(Self { inner: session })
    }
}

#[uniffi::export]
impl FfiDeviceFlowSession {
    pub fn hostname(&self) -> String {
        self.inner.hostname()
    }

    pub fn client_id(&self) -> String {
        self.inner.client_id()
    }

    pub fn user_code(&self) -> String {
        self.inner.user_code()
    }

    pub fn verification_uri(&self) -> String {
        self.inner.verification_uri()
    }

    pub fn interval_secs(&self) -> u64 {
        self.inner.interval_secs()
    }

    pub fn expires_at_iso(&self) -> String {
        self.inner.expires_at_iso()
    }
}
