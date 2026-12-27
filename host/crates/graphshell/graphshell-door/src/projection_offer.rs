use chirograph::{CarrierNotice, CarrierRequest, CarrierResponse, EndpointDescriptor};
use ostiary::app_admission::{AppId, AppRouteId};
use serde::{Deserialize, Serialize};

pub const PROJECTION_PROVIDER_ROUTE: &str = "mere.projection-provider";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderCall {
    Offer { route: AppRouteId, label: String },
    Next { completed: Option<WorkResult> },
    Withdraw,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderAnswer {
    Registered { max_sessions: usize },
    Work { work: Work },
    Idle,
    Withdrawn,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewerContext {
    pub session: String,
    pub subject: [u8; 32],
    pub application: Option<AppId>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub id: u64,
    pub session: String,
    pub operation: WorkOperation,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkOperation {
    Open { context: ViewerContext },
    Request { request: CarrierRequest },
    PollNotice,
    Close,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkResult {
    pub id: u64,
    pub session: String,
    pub result: WorkOutcome,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkOutcome {
    Opened { descriptor: EndpointDescriptor },
    Response { response: CarrierResponse },
    Notice { notice: Option<CarrierNotice> },
    Closed,
    Failed { message: String },
}

mod read {
    use serde::Deserialize;
    use serde::de::{Deserializer, Error};

    use super::*;

    fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> Result<Option<T>, D::Error> {
        T::deserialize(d).map(Some)
    }

    fn required<T, E: Error>(field: Option<T>, name: &'static str) -> Result<T, E> {
        field.ok_or_else(|| E::missing_field(name))
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum CallKind {
        Offer,
        Next,
        Withdraw,
    }

    #[derive(Deserialize)]
    struct CallFields {
        #[serde(rename = "type")]
        kind: CallKind,
        route: Option<AppRouteId>,
        label: Option<String>,
        #[serde(default, deserialize_with = "present")]
        completed: Option<Option<WorkResult>>,
    }

    impl<'de> Deserialize<'de> for ProviderCall {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let f = CallFields::deserialize(deserializer)?;
            Ok(match f.kind {
                CallKind::Offer => Self::Offer {
                    route: required(f.route, "route")?,
                    label: required(f.label, "label")?,
                },
                CallKind::Next => Self::Next {
                    completed: required(f.completed, "completed")?,
                },
                CallKind::Withdraw => Self::Withdraw,
            })
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum OutcomeKind {
        Opened,
        Response,
        Notice,
        Closed,
        Failed,
    }

    #[derive(Deserialize)]
    struct OutcomeFields {
        #[serde(rename = "type")]
        kind: OutcomeKind,
        descriptor: Option<EndpointDescriptor>,
        response: Option<CarrierResponse>,
        #[serde(default, deserialize_with = "present")]
        notice: Option<Option<CarrierNotice>>,
        message: Option<String>,
    }

    impl<'de> Deserialize<'de> for WorkOutcome {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let f = OutcomeFields::deserialize(deserializer)?;
            Ok(match f.kind {
                OutcomeKind::Opened => Self::Opened {
                    descriptor: required(f.descriptor, "descriptor")?,
                },
                OutcomeKind::Response => Self::Response {
                    response: required(f.response, "response")?,
                },
                OutcomeKind::Notice => Self::Notice {
                    notice: required(f.notice, "notice")?,
                },
                OutcomeKind::Closed => Self::Closed,
                OutcomeKind::Failed => Self::Failed {
                    message: required(f.message, "message")?,
                },
            })
        }
    }
}
