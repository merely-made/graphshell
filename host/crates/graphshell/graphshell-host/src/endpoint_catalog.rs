use std::collections::BTreeMap;
use std::fmt::Display;

use chirograph::{
    CarrierFailure, CarrierNotice, EndpointDescriptor, IntentInvocation, IntentResult,
    ProjectionRequest, ProjectionSnapshot, ProtocolVersion, QueryRequest, QueryResponse,
    ResourceChunkRequest, ResourceChunkResponse, ResourceRequest, ResourceResponse, ResumeReply,
    ResumeRequest, RetainedPagesRequest, RetainedPagesResponse,
};
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

use crate::lifecycle::AdmittedEndpointContext;

pub trait ResidentEndpoint: Send {
    fn prepare(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn requires_blocking(&self) -> bool {
        false
    }
    fn cancellation(&self) -> Option<tokio::sync::watch::Receiver<bool>> {
        None
    }
    fn is_live(&self) -> bool {
        true
    }
    fn describe(&self) -> EndpointDescriptor;
    fn snapshot(
        &mut self,
        request: ProjectionRequest,
    ) -> Result<ProjectionSnapshot, CarrierFailure>;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, CarrierFailure>;

    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, CarrierFailure> {
        let whole = self.resource(ResourceRequest {
            session: request.session,
            resource: request.resource,
        })?;
        Ok(ResourceChunkResponse::slice(
            &whole,
            request.offset,
            request.length,
        ))
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, CarrierFailure>;

    fn retained_pages(
        &mut self,
        _request: RetainedPagesRequest,
    ) -> Result<RetainedPagesResponse, CarrierFailure> {
        Err(CarrierFailure::refused(
            "this endpoint retains no page text",
        ))
    }

    fn query_delivery(
        &mut self,
        request: QueryRequest,
    ) -> Result<chirograph::QueryDelivery, CarrierFailure> {
        if request.fragment_byte().unwrap_or(0) != 0 {
            return Err("this endpoint cannot continue fragments".into());
        }
        self.query(request).map(chirograph::QueryDelivery::Page)
    }
    fn query(&mut self, _request: QueryRequest) -> Result<QueryResponse, CarrierFailure> {
        Err(CarrierFailure::refused("this endpoint holds no dataset"))
    }

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, CarrierFailure> {
        Ok(None)
    }

    fn resume(&mut self, _request: ResumeRequest) -> Result<ResumeReply, CarrierFailure> {
        Err(CarrierFailure::refused(
            "endpoint does not support projection resume",
        ))
    }

    fn resume_at(
        &mut self,
        request: ResumeRequest,
        _version: ProtocolVersion,
    ) -> Result<ResumeReply, CarrierFailure> {
        self.resume(request)
    }
}

type Factory =
    dyn FnMut(&AdmittedEndpointContext) -> Result<Box<dyn ResidentEndpoint>, String> + Send;

struct Registration {
    owner: Option<u64>,
    label: String,
    factory: Box<Factory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResidentEndpointOffer {
    pub id: String,
    pub label: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ResidentEndpointCatalogError {
    #[error("resident endpoint id is empty or contains whitespace: {id:?}")]
    InvalidId { id: String },
    #[error("resident endpoint {id:?} is already registered")]
    Duplicate { id: String },
    #[error("resident endpoint {id:?} is not registered")]
    Unknown { id: String },
    #[error("resident endpoint {id:?} could not open: {reason}")]
    Open { id: String, reason: String },
}

#[derive(Default)]
pub struct ResidentEndpointCatalog {
    registrations: BTreeMap<String, Registration>,
}

impl ResidentEndpointCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn offers(&self) -> Vec<ResidentEndpointOffer> {
        self.registrations
            .iter()
            .map(|(id, registration)| ResidentEndpointOffer {
                id: id.clone(),
                label: registration.label.clone(),
            })
            .collect()
    }

    pub fn register_erased(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        factory: impl FnMut(&AdmittedEndpointContext) -> Result<Box<dyn ResidentEndpoint>, String>
        + Send
        + 'static,
    ) -> Result<(), ResidentEndpointCatalogError> {
        self.insert(id.into(), label.into(), None, factory)
    }

    pub fn register_owned(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        owner: u64,
        factory: impl FnMut(&AdmittedEndpointContext) -> Result<Box<dyn ResidentEndpoint>, String>
        + Send
        + 'static,
    ) -> Result<(), ResidentEndpointCatalogError> {
        self.insert(id.into(), label.into(), Some(owner), factory)
    }

    pub fn remove_owned(&mut self, id: &str, owner: u64) -> bool {
        if self
            .registrations
            .get(id)
            .is_some_and(|r| r.owner == Some(owner))
        {
            self.registrations.remove(id);
            true
        } else {
            false
        }
    }

    pub fn register<E, F>(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        mut factory: F,
    ) -> Result<(), ResidentEndpointCatalogError>
    where
        E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink + Send + 'static,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        F: FnMut(&AdmittedEndpointContext) -> Result<E, String> + Send + 'static,
    {
        self.register_erased(id, label, move |context| {
            let endpoint = factory(context)?;
            Ok(Box::new(TypedResidentEndpoint::silent(endpoint)))
        })
    }

    pub fn register_resumable_notifying<E, F>(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        mut factory: F,
    ) -> Result<(), ResidentEndpointCatalogError>
    where
        E: ProjectionCatalog
            + ProjectionSource
            + PresentationSource
            + IntentSink
            + ProjectionNoticeSource
            + ResumableProjectionSource
            + Send
            + 'static,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        <E as ProjectionNoticeSource>::Error: Display,
        <E as ResumableProjectionSource>::Error: Display,
        F: FnMut(&AdmittedEndpointContext) -> Result<E, String> + Send + 'static,
    {
        self.register_erased(id, label, move |context| {
            let endpoint = factory(context)?;
            Ok(Box::new(TypedResidentEndpoint::resumable_notifying(
                endpoint,
            )))
        })
    }

    pub fn register_notifying<E, F>(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        mut factory: F,
    ) -> Result<(), ResidentEndpointCatalogError>
    where
        E: ProjectionCatalog
            + ProjectionSource
            + PresentationSource
            + IntentSink
            + ProjectionNoticeSource
            + Send
            + 'static,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        <E as ProjectionNoticeSource>::Error: Display,
        F: FnMut(&AdmittedEndpointContext) -> Result<E, String> + Send + 'static,
    {
        self.register_erased(id, label, move |context| {
            let endpoint = factory(context)?;
            Ok(Box::new(TypedResidentEndpoint::notifying(endpoint)))
        })
    }

    pub fn open(
        &mut self,
        id: &str,
        context: &AdmittedEndpointContext,
    ) -> Result<ResidentEndpointSession, ResidentEndpointCatalogError> {
        let registration = self
            .registrations
            .get_mut(id)
            .ok_or_else(|| ResidentEndpointCatalogError::Unknown { id: id.to_string() })?;
        let endpoint = (registration.factory)(context).map_err(|reason| {
            ResidentEndpointCatalogError::Open {
                id: id.to_string(),
                reason,
            }
        })?;
        Ok(ResidentEndpointSession { endpoint })
    }

    fn insert(
        &mut self,
        id: String,
        label: String,
        owner: Option<u64>,
        factory: impl FnMut(&AdmittedEndpointContext) -> Result<Box<dyn ResidentEndpoint>, String>
        + Send
        + 'static,
    ) -> Result<(), ResidentEndpointCatalogError> {
        if id.is_empty() || id.chars().any(char::is_whitespace) {
            return Err(ResidentEndpointCatalogError::InvalidId { id });
        }
        if self.registrations.contains_key(&id) {
            return Err(ResidentEndpointCatalogError::Duplicate { id });
        }
        self.registrations.insert(
            id,
            Registration {
                owner,
                label,
                factory: Box::new(factory),
            },
        );
        Ok(())
    }
}

pub struct ResidentEndpointSession {
    endpoint: Box<dyn ResidentEndpoint>,
}

impl ResidentEndpointSession {
    pub fn prepare(&mut self) -> Result<(), String> {
        self.endpoint.prepare()
    }
    pub fn requires_blocking(&self) -> bool {
        self.endpoint.requires_blocking()
    }
    pub fn is_live(&self) -> bool {
        self.endpoint.is_live()
    }
    pub fn cancellation(&self) -> Option<tokio::sync::watch::Receiver<bool>> {
        self.endpoint.cancellation()
    }
    pub fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, CarrierFailure> {
        self.endpoint.resume(request)
    }
    pub(crate) fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, CarrierFailure> {
        self.endpoint.resume_at(request, version)
    }
}

impl ProjectionCatalog for ResidentEndpointSession {
    fn describe(&self) -> EndpointDescriptor {
        self.endpoint.describe()
    }
}

impl ProjectionSource for ResidentEndpointSession {
    type Error = CarrierFailure;

    fn failure(error: &CarrierFailure) -> CarrierFailure {
        error.clone()
    }

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        self.endpoint.snapshot(request)
    }
}

impl PresentationSource for ResidentEndpointSession {
    type Error = CarrierFailure;

    fn failure(error: &CarrierFailure) -> CarrierFailure {
        error.clone()
    }

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        self.endpoint.resource(request)
    }

    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, Self::Error> {
        self.endpoint.resource_chunk(request)
    }

    fn retained_pages(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<Option<RetainedPagesResponse>, Self::Error> {
        self.endpoint.retained_pages(request).map(Some)
    }

    fn query(&mut self, request: QueryRequest) -> Result<Option<QueryResponse>, Self::Error> {
        self.endpoint.query(request).map(Some)
    }
    fn query_delivery(
        &mut self,
        request: QueryRequest,
    ) -> Result<Option<chirograph::QueryDelivery>, Self::Error> {
        self.endpoint.query_delivery(request).map(Some)
    }
}

impl IntentSink for ResidentEndpointSession {
    type Error = CarrierFailure;

    fn failure(error: &CarrierFailure) -> CarrierFailure {
        error.clone()
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        self.endpoint.invoke(intent)
    }
}

impl ProjectionNoticeSource for ResidentEndpointSession {
    type Error = CarrierFailure;

    fn failure(error: &CarrierFailure) -> CarrierFailure {
        error.clone()
    }

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error> {
        self.endpoint.poll_notice()
    }
}

enum NoticeMode<E> {
    Silent,
    Poll(fn(&mut E) -> Result<Option<CarrierNotice>, CarrierFailure>),
}

struct TypedResidentEndpoint<E> {
    endpoint: E,
    notices: NoticeMode<E>,
    resume: ResumeMode<E>,
}

enum ResumeMode<E> {
    Unsupported,
    Delegate(fn(&mut E, ResumeRequest, ProtocolVersion) -> Result<ResumeReply, CarrierFailure>),
}

impl<E> TypedResidentEndpoint<E> {
    fn silent(endpoint: E) -> Self {
        Self {
            endpoint,
            notices: NoticeMode::Silent,
            resume: ResumeMode::Unsupported,
        }
    }
}

impl<E> TypedResidentEndpoint<E>
where
    E: ProjectionNoticeSource + ResumableProjectionSource,
    <E as ProjectionNoticeSource>::Error: Display,
    <E as ResumableProjectionSource>::Error: Display,
{
    fn resumable_notifying(endpoint: E) -> Self {
        Self {
            endpoint,
            notices: NoticeMode::Poll(poll_notice::<E>),
            resume: ResumeMode::Delegate(resume_projection::<E>),
        }
    }
}

fn resume_projection<E>(
    endpoint: &mut E,
    request: ResumeRequest,
    version: ProtocolVersion,
) -> Result<ResumeReply, CarrierFailure>
where
    E: ResumableProjectionSource,
    <E as ResumableProjectionSource>::Error: Display,
{
    endpoint
        .resume_at(request, version)
        .map_err(|error| <E as ResumableProjectionSource>::failure(&error))
}

impl<E> TypedResidentEndpoint<E>
where
    E: ProjectionNoticeSource,
    E::Error: Display,
{
    fn notifying(endpoint: E) -> Self {
        Self {
            endpoint,
            notices: NoticeMode::Poll(poll_notice::<E>),
            resume: ResumeMode::Unsupported,
        }
    }
}

fn poll_notice<E>(endpoint: &mut E) -> Result<Option<CarrierNotice>, CarrierFailure>
where
    E: ProjectionNoticeSource,
    E::Error: Display,
{
    endpoint.poll_notice().map_err(|error| E::failure(&error))
}

impl<E> ResidentEndpoint for TypedResidentEndpoint<E>
where
    E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink + Send,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
{
    fn describe(&self) -> EndpointDescriptor {
        self.endpoint.describe()
    }

    fn snapshot(
        &mut self,
        request: ProjectionRequest,
    ) -> Result<ProjectionSnapshot, CarrierFailure> {
        self.endpoint
            .snapshot(request)
            .map_err(|error| <E as ProjectionSource>::failure(&error))
    }

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, CarrierFailure> {
        self.endpoint
            .resource(request)
            .map_err(|error| <E as PresentationSource>::failure(&error))
    }

    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, CarrierFailure> {
        self.endpoint
            .resource_chunk(request)
            .map_err(|error| <E as PresentationSource>::failure(&error))
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, CarrierFailure> {
        self.endpoint
            .invoke(intent)
            .map_err(|error| <E as IntentSink>::failure(&error))
    }

    fn retained_pages(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<RetainedPagesResponse, CarrierFailure> {
        self.endpoint
            .retained_pages(request)
            .map_err(|error| <E as PresentationSource>::failure(&error))?
            .ok_or_else(|| CarrierFailure::refused("this endpoint retains no page text"))
    }

    fn query_delivery(
        &mut self,
        request: QueryRequest,
    ) -> Result<chirograph::QueryDelivery, CarrierFailure> {
        self.endpoint
            .query_delivery(request)
            .map_err(|e| <E as PresentationSource>::failure(&e))?
            .ok_or_else(|| CarrierFailure::refused("this endpoint holds no dataset"))
    }
    fn query(&mut self, request: QueryRequest) -> Result<QueryResponse, CarrierFailure> {
        self.endpoint
            .query(request)
            .map_err(|error| <E as PresentationSource>::failure(&error))?
            .ok_or_else(|| CarrierFailure::refused("this endpoint holds no dataset"))
    }

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, CarrierFailure> {
        match &self.notices {
            NoticeMode::Silent => Ok(None),
            NoticeMode::Poll(poll) => poll(&mut self.endpoint),
        }
    }

    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, CarrierFailure> {
        self.resume_at(request, ProtocolVersion::V1)
    }

    fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, CarrierFailure> {
        match &self.resume {
            ResumeMode::Unsupported => Err(CarrierFailure::refused(
                "endpoint does not support projection resume",
            )),
            ResumeMode::Delegate(resume) => resume(&mut self.endpoint, request, version),
        }
    }
}

#[cfg(test)]
mod tests;
